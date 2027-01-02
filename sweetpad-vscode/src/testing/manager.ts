import { existsSync } from "node:fs";
import path from "node:path";

import type * as sweetpadLib from "@sweetpad/native";
import * as vscode from "vscode";

import type { BuildManager } from "../build/manager.js";
import { isInBuildOutput } from "../build/scheme-watcher.js";
import {
  askXcodeWorkspacePath,
  detectWorkspaceType,
  detectXcodeWorkspacesPaths,
  getCurrentXcodeWorkspacePath,
  getSwiftPMDirectory,
  getWorkspaceRoot,
  getXcodeBuildDestinationString,
  xcodeContainerArgs,
} from "../build/utils.js";
import { getSupportedPlatforms, getXcodeBuildCommand, getXcodeVersionInstalled } from "../common/cli/scripts.js";
import { onDidChangeConfiguration } from "../common/config.js";
import { errorReporting } from "../common/error-reporting.js";
import { ExtensionError, TaskError } from "../common/errors.js";
import type { ExecutionScopeService } from "../common/execution-scope.js";
import { commonLogger } from "../common/logger.js";
import { QuickPickCancelledError } from "../common/quick-pick.js";
import { runTask } from "../common/tasks/run.js";
import { ExecuteTaskError } from "../common/tasks/types.js";
import { assertUnreachable } from "../common/types.js";
import type { WorkspaceContextService } from "../common/workspace-context.js";
import type { WorkspaceStateService } from "../common/workspace-state.js";
import type { DestinationsManager } from "../destination/manager.js";
import type { Destination } from "../destination/types.js";
import type { ProgressStatusBar } from "../system/status-bar.js";
import { type ReportedFile, RunCoverage, isCoverageSupported, loadCoverageDetails } from "./coverage.js";
import { TestDebugSession, assertDebuggableDestination, getTestExecutable } from "./debug.js";
import { type BundleArgument, ResultBundlePath, readResultBundle } from "./result-bundle.js";
import { type SwiftTestItem, SwiftTestReporter } from "./swift-test-run.js";
import { type SwiftSuite, TestIndex, type Tests, findTestsInFile } from "./test-index.js";
import { TestOutput, readProcessOutputs } from "./test-output.js";
import { type TestRunClass, TestRunReporter, getRuntimeClassName } from "./test-run.js";
import { askConfigurationForTesting, askDestinationToTestOn, askSchemeForTesting, askTestingTarget } from "./utils.js";

/** How long to wait for more changes before reading the tests again, in milliseconds. */
const REFRESH_DELAY = 300;

const BUILD_LOCK = "sweetpad.build";

/** What makes `xcodebuild` build for code coverage, and measure it. */
const COVERAGE_ARGS = ["-enableCodeCoverage", "YES"];

/** What to do about a target that the scheme leaves out. */
const SCHEME_HINT = "Run “SweetPad.Testing: Set scheme for testing” to pick a scheme that includes it.";

/*
 * Custom data for test items
 */
type TestItemContext = {
  /**
   * A class and its methods are XCTest's. A suite, its tests and their arguments are Swift Testing's, and only a
   * run tells which arguments there are.
   */
  type: "target" | "class" | "method" | "suite" | "test" | "argument";
  /** The target's name. Undefined for a test in a file that isn't part of a known test target. */
  target: string | undefined;
  /** The types a class is nested in, outermost first. */
  enclosingTypes?: sweetpadLib.SwiftEnclosingType[];
  /** The name of a suite or its test, after the suites it is in, outermost first. An argument has its test's. */
  path?: string[];
  /** What `-only-testing:` takes to run a test with this argument. Empty when Xcode doesn't say. */
  urls?: string[];
};

type TestingConfiguration = {
  xcworkspace: string;
  workspaceRoot: string;
  scheme: string;
  configuration: string;
  destination: Destination;
};

/** What changed since the tests were read last. */
type PendingChanges = {
  /** Files that have different contents. */
  files: Set<string>;
  /** Whether the project may have other targets, or other files in them. */
  project: boolean;
  /** Whether to read everything again, changed or not. */
  force: boolean;
};

function noChanges(): PendingChanges {
  return { files: new Set(), project: false, force: false };
}

function isSwiftFile(document: vscode.TextDocument): boolean {
  // A diff shows the old version of a file under another scheme
  return document.uri.scheme === "file" && document.fileName.endsWith(".swift");
}

/** A suite or a test of Swift Testing goes by its display name, next to which is the one in the code. */
function getSwiftLabel({ name, displayName }: { name: string; displayName: string | undefined }) {
  return displayName === undefined
    ? { label: name, description: undefined }
    : { label: displayName, description: name };
}

function getRootItem(item: vscode.TestItem): vscode.TestItem {
  return item.parent ? getRootItem(item.parent) : item;
}

export class TestingManager {
  controller: vscode.TestController;
  private workspaceContext: WorkspaceContextService;
  private workspaceState: WorkspaceStateService;
  private progress: ProgressStatusBar;
  private execution: ExecutionScopeService;
  private buildManager: BuildManager;
  private destinations: DestinationsManager;

  private readonly index = new TestIndex();
  private pendingChanges = noChanges();
  private refreshTimer: NodeJS.Timeout | undefined;
  private refreshing: Promise<void> = Promise.resolve();
  /** Whether the project was read at least once, so a file that isn't in the index is in no test target. */
  private isProjectRead = false;
  private readonly subscriptions: vscode.Disposable[] = [];

  // Here we are storign additional data for test items. Weak map garanties that we
  // don't keep the items in memory if they are not used anymore
  private readonly testItems = new WeakMap<vscode.TestItem, TestItemContext>();

  constructor(options: {
    workspaceContext: WorkspaceContextService;
    workspaceState: WorkspaceStateService;
    progress: ProgressStatusBar;
    execution: ExecutionScopeService;
    buildManager: BuildManager;
    destinations: DestinationsManager;
  }) {
    this.workspaceContext = options.workspaceContext;
    this.workspaceState = options.workspaceState;
    this.progress = options.progress;
    this.execution = options.execution;
    this.buildManager = options.buildManager;
    this.destinations = options.destinations;
    this.controller = vscode.tests.createTestController("sweetpad", "SweetPad");
  }

  async start(): Promise<void> {
    this.watchForChanges();

    // Default for profile that is slow due to build step, but should work in most cases
    this.createRunProfile({
      name: "Build and Run Tests",
      kind: vscode.TestRunProfileKind.Run,
      isDefault: true,
      run: (request, token) => this.buildAndRunTests(request, token),
    });

    // Profile for running tests without building, should be faster but you may need to build manually
    this.createRunProfile({
      name: "Run Tests Without Building",
      kind: vscode.TestRunProfileKind.Run,
      isDefault: false,
      run: (request, token) => this.runTestsWithoutBuilding(request, token),
    });

    // Each target runs on its own here, as the tests of a target have a process to attach to
    this.createRunProfile({
      name: "Build and Debug Tests",
      kind: vscode.TestRunProfileKind.Debug,
      isDefault: true,
      run: (request, token) => this.debugTests(request, token),
    });

    if (isCoverageSupported()) {
      const profile = this.createRunProfile({
        name: "Build and Run Tests with Coverage",
        kind: vscode.TestRunProfileKind.Coverage,
        isDefault: true,
        run: (request, token) => this.runTestsWithCoverage(request, token),
      });
      profile.loadDetailedCoverage = (_run, coverage) => loadCoverageDetails(coverage);
    }

    // Puts a refresh button in the Testing panel
    this.controller.refreshHandler = async () => {
      this.pendingChanges.force = true;
      await this.refresh();
    };

    this.pendingChanges.project = true;
    await this.refresh();
  }

  /**
   * Create run profile for the test controller with proper error handling
   */
  createRunProfile(options: {
    name: string;
    kind: vscode.TestRunProfileKind;
    isDefault?: boolean;
    run: (request: vscode.TestRunRequest, token: vscode.CancellationToken) => Promise<void>;
  }): vscode.TestRunProfile {
    return this.controller.createRunProfile(
      options.name,
      options.kind,
      async (request, token) => {
        try {
          return await options.run(request, token);
        } catch (error) {
          // Dismissing one of the pickers (workspace, scheme, configuration, destination) ends
          // the run without a result, the same way it silently cancels a command.
          if (error instanceof QuickPickCancelledError) {
            return;
          }
          const errorMessage: string =
            error instanceof Error ? error.message : (error?.toString() ?? "[unknown error]");
          commonLogger.error(errorMessage, {
            error: error,
          });
          errorReporting.captureException(error);
          throw error;
        }
      },
      options.isDefault,
    );
  }

  dispose() {
    clearTimeout(this.refreshTimer);
    for (const subscription of this.subscriptions) {
      subscription.dispose();
    }
    this.controller.dispose();
  }

  setDefaultTestingTarget(target: string | undefined) {
    this.workspaceState.update("testing.xcodeTarget", target);
  }

  getDefaultTestingTarget(): string | undefined {
    return this.workspaceState.get("testing.xcodeTarget");
  }

  /**
   * Keep the list of tests current with the project and its files
   */
  private watchForChanges(): void {
    // Another project was selected, or the files that describe this one changed
    this.buildManager.on("refreshSchemesCompleted", () => this.scheduleRefresh({ project: true }));

    const watcher = vscode.workspace.createFileSystemWatcher("**/*.swift");
    const onFileChange = (uri: vscode.Uri, options: { project: boolean }) => {
      // Only below the workspace folder, which can itself be in a directory of such a name
      if (!isInBuildOutput(`/${vscode.workspace.asRelativePath(uri, false)}`)) {
        this.scheduleRefresh({ file: uri.fsPath, project: options.project });
      }
    };
    this.subscriptions.push(
      watcher,
      watcher.onDidCreate((uri) => onFileChange(uri, { project: true })),
      watcher.onDidDelete((uri) => onFileChange(uri, { project: true })),
      watcher.onDidChange((uri) => onFileChange(uri, { project: false })),
      vscode.workspace.onDidOpenTextDocument((document) => {
        if (this.index.getTargetsOfFile(document.uri.fsPath).length === 0) {
          this.updateDocument(document);
        }
      }),
      vscode.workspace.onDidChangeTextDocument((event) => this.updateDocument(event.document)),
      vscode.workspace.onDidCloseTextDocument((document) => {
        // Changes that weren't saved are gone
        if (isSwiftFile(document)) {
          this.scheduleRefresh({ file: document.uri.fsPath, project: false });
        }
      }),
      onDidChangeConfiguration((event) => {
        if (event.affectsConfiguration("sweetpad.testing.baseClasses")) {
          this.updateAllTestItems();
        }
      }),
    );
  }

  private scheduleRefresh(change: { file?: string; project: boolean }): void {
    if (change.file !== undefined) {
      this.pendingChanges.files.add(change.file);
    }
    this.pendingChanges.project ||= change.project;

    clearTimeout(this.refreshTimer);
    this.refreshTimer = setTimeout(() => void this.refresh(), REFRESH_DELAY);
  }

  /**
   * Bring the tests up to date with the changes so far, once any refresh already running is done
   */
  private refresh(): Promise<void> {
    clearTimeout(this.refreshTimer);
    this.refreshing = this.refreshing.then(async () => {
      const changes = this.pendingChanges;
      this.pendingChanges = noChanges();
      try {
        await this.readChanges(changes);
      } catch (error) {
        commonLogger.error("Failed to read the tests", { error: error, xcworkspace: this.index.xcworkspace });
      }
    });
    return this.refreshing;
  }

  private async readChanges(changes: PendingChanges): Promise<void> {
    const { force, project } = changes;
    const files = [...changes.files].filter((file) => this.index.getTargetsOfFile(file).length > 0);
    try {
      await this.index.reloadFiles(files);
      if (project || force) {
        await this.index.load({ xcworkspace: await this.findXcodeWorkspacePath(), force });
      }
    } finally {
      // The editor can be ahead of the disk
      for (const document of vscode.workspace.textDocuments) {
        const file = document.uri.fsPath;
        if (isSwiftFile(document) && document.isDirty && this.index.getTargetsOfFile(file).length > 0) {
          this.index.updateFile(file, document.getText());
        }
      }

      if (project || force) {
        this.isProjectRead = true;
        this.updateAllTestItems();
      } else {
        const targets = new Set(files.flatMap((file) => this.index.getTargetsOfFile(file)));
        for (const target of targets) {
          this.updateTarget(target);
        }
      }
    }
  }

  /**
   * The project to list tests of: the selected one, or the only one there is. Running a test selects it.
   */
  private async findXcodeWorkspacePath(): Promise<string | undefined> {
    const selected = getCurrentXcodeWorkspacePath(this.workspaceState);
    if (selected) {
      return selected;
    }
    const found = await detectXcodeWorkspacesPaths();
    return found.length === 1 ? found[0] : undefined;
  }

  /**
   * Take the tests in an open file from the editor, as they are typed
   */
  private updateDocument(document: vscode.TextDocument): void {
    if (!isSwiftFile(document)) {
      return;
    }
    const file = document.uri.fsPath;
    const targets = this.index.getTargetsOfFile(file);
    if (targets.length > 0) {
      this.index.updateFile(file, document.getText());
      for (const target of targets) {
        this.updateTarget(target);
      }
    } else if (this.isProjectRead) {
      this.updateUnassignedTests(document);
    }
  }

  private updateAllTestItems(): void {
    const targets = this.index.getTargets();
    const targetIds = new Set(targets.map((target) => this.getTargetId(target)));
    for (const [id, item] of this.controller.items) {
      const isGone =
        this.testItems.get(item)?.type === "target"
          ? !targetIds.has(id)
          : item.uri !== undefined &&
            (this.index.getTargetsOfFile(item.uri.fsPath).length > 0 || !existsSync(item.uri.fsPath));
      if (isGone) {
        this.controller.items.delete(id);
      }
    }

    for (const target of targets) {
      this.updateTarget(target);
    }
    for (const document of vscode.workspace.textDocuments) {
      if (isSwiftFile(document) && this.index.getTargetsOfFile(document.uri.fsPath).length === 0) {
        this.updateUnassignedTests(document);
      }
    }
  }

  private getTargetId(target: { container: string; name: string }): string {
    return `${target.container}:${target.name}`;
  }

  /**
   * List the tests of `target`, or drop it when it has none
   */
  private updateTarget(target: ReturnType<TestIndex["getTargets"]>[number]): void {
    const id = this.getTargetId(target);
    const tests = this.index.getTests(target);
    if (tests.classes.length === 0 && tests.suites.length === 0 && tests.tests.length === 0) {
      this.controller.items.delete(id);
      return;
    }

    let item = this.controller.items.get(id);
    if (!item) {
      item = this.controller.createTestItem(id, target.name);
      this.testItems.set(item, { type: "target", target: target.name });
      this.controller.items.add(item);
    }
    const isOnlyContainer = this.index.getTargets().every(({ container }) => container === target.container);
    item.description = isOnlyContainer ? undefined : path.basename(target.container, ".xcodeproj");
    this.replaceItems(
      item.children,
      this.updateItems({ collection: item.children, idPrefix: "", target: target.name, tests: tests }),
    );
  }

  /**
   * List the tests of a file that isn't part of any test target SweetPad knows. It may still be possible to
   * run them, in the target the user picks.
   */
  private updateUnassignedTests(document: vscode.TextDocument): void {
    const file = document.uri.fsPath;
    // The editor of a deleted file stays open
    const tests = existsSync(file) ? findTestsInFile(file, document.getText()) : { classes: [], suites: [], tests: [] };
    const items = this.updateItems({
      collection: this.controller.items,
      idPrefix: this.getUnassignedIdPrefix(file),
      target: undefined,
      tests: tests,
    });
    const ids = new Set(items.map((item) => item.id));
    for (const [id, item] of this.controller.items) {
      if (item.uri?.fsPath === file && !ids.has(id)) {
        this.controller.items.delete(id);
      }
    }
    for (const item of items) {
      this.controller.items.add(item);
    }
  }

  /** What is in front of the id an item would have under its target. */
  private getUnassignedIdPrefix(file: string): string {
    return `${file}:`;
  }

  /**
   * The items for `tests`, with everything in them. `collection` is where they are, or are to be added.
   */
  private updateItems(options: {
    collection: vscode.TestItemCollection;
    idPrefix: string;
    target: string | undefined;
    tests: Tests;
  }): vscode.TestItem[] {
    const { collection, idPrefix, target, tests } = options;
    const classItems = tests.classes.map((testClass) => {
      const classItem = this.updateItem({
        collection,
        id: `${idPrefix}${testClass.name}`,
        label: testClass.name,
        description: undefined,
        file: testClass.path,
        position: testClass,
        context: { type: "class", target, enclosingTypes: testClass.enclosingTypes },
      });
      const methodItems = testClass.methods.map((method) =>
        this.updateItem({
          collection: classItem.children,
          id: method.name,
          label: method.name,
          description: method.inheritedFrom,
          file: method.path,
          position: method,
          context: { type: "method", target },
        }),
      );
      this.replaceItems(classItem.children, methodItems);
      return classItem;
    });
    return [...classItems, ...this.updateSwiftItems({ collection, idPrefix, target, parent: tests, parentPath: [] })];
  }

  /**
   * The items for the suites and the tests of Swift Testing that are directly in `parent`
   */
  private updateSwiftItems(options: {
    collection: vscode.TestItemCollection;
    idPrefix: string;
    target: string | undefined;
    parent: Pick<SwiftSuite, "suites" | "tests">;
    parentPath: string[];
  }): vscode.TestItem[] {
    const { collection, idPrefix, target, parent, parentPath } = options;
    const suiteItems = parent.suites.map((suite) => {
      const suitePath = [...parentPath, suite.name];
      const suiteItem = this.updateItem({
        collection,
        // A test class can have the same name
        id: `${idPrefix}${suite.name}/`,
        ...getSwiftLabel(suite),
        file: suite.path,
        position: suite.position,
        context: { type: "suite", target, path: suitePath },
      });
      const children = this.updateSwiftItems({
        collection: suiteItem.children,
        idPrefix: "",
        target,
        parent: suite,
        parentPath: suitePath,
      });
      this.replaceItems(suiteItem.children, children);
      return suiteItem;
    });
    const testItems = parent.tests.map((test) => {
      const testItem = this.updateItem({
        collection,
        id: `${idPrefix}${test.name}`,
        ...getSwiftLabel(test),
        file: test.path,
        position: test,
        context: { type: "test", target, path: [...parentPath, test.name] },
      });
      for (const [, argumentItem] of testItem.children) {
        argumentItem.range = testItem.range;
      }
      return testItem;
    });
    return [...suiteItems, ...testItems];
  }

  /**
   * List the arguments that a test ran with. They take the place of those it had, unless the run was only for
   * some of these, or didn't get to all.
   */
  private listArguments(test: SwiftTestItem, testArguments: BundleArgument[], isComplete: boolean): vscode.TestItem[] {
    const { item: testItem, argumentItems } = test;
    const items = testArguments.map(({ id, name, urls }) => {
      const item = testItem.children.get(id) ?? this.controller.createTestItem(id, name, testItem.uri);
      this.testItems.set(item, { ...this.testItems.get(testItem), type: "argument", target: test.target, urls });
      item.label = name;
      item.range = testItem.range;
      return item;
    });
    const others = [...testItem.children].map(([, item]) => item).filter((item) => !items.includes(item));
    this.replaceItems(testItem.children, argumentItems || !isComplete ? [...others, ...items] : items);
    return items;
  }

  /**
   * The item with the given id: the one in `collection` if it has it, so its results stay, otherwise a new one
   * that is yet to be added
   */
  private updateItem(options: {
    collection: vscode.TestItemCollection;
    id: string;
    label: string;
    description: string | undefined;
    file: string;
    position: { line: number; character: number } | undefined;
    context: TestItemContext;
  }): vscode.TestItem {
    const { collection, id, label, description, file, position, context } = options;
    let item = collection.get(id);
    // An item can't move to another file
    if (item?.uri?.fsPath !== file) {
      item = this.controller.createTestItem(id, label, vscode.Uri.file(file));
    }
    this.testItems.set(item, context);
    item.label = label;
    item.description = description;
    const start = position && new vscode.Position(position.line, position.character);
    item.range = start && new vscode.Range(start, start);
    return item;
  }

  private replaceItems(collection: vscode.TestItemCollection, items: vscode.TestItem[]): void {
    // Most edits move tests around without adding any, and replacing them sends everything to the UI again
    if (collection.size !== items.length || items.some((item) => collection.get(item.id) !== item)) {
      collection.replace(items);
    }
  }

  /**
   * Ask common configuration options for running tests
   */
  async askTestingConfigurations(): Promise<TestingConfiguration> {
    // todo: consider to have separate configuration for testing and building. currently we use the
    // configuration for building the project

    const xcworkspace = await askXcodeWorkspacePath({
      workspaceState: this.workspaceState,
      workspaceContext: this.workspaceContext,
      buildManager: this.buildManager,
    });
    const workspaceRoot = getWorkspaceRoot({
      xcworkspace: xcworkspace,
      workspaceContext: this.workspaceContext,
    });
    const scheme = await askSchemeForTesting(this.progress, this.buildManager, {
      xcworkspace: xcworkspace,
      title: "Select a scheme to run tests",
    });
    const configuration = await askConfigurationForTesting(this.buildManager, {
      xcworkspace: xcworkspace,
      scheme: scheme,
    });
    const supportedPlatforms = getSupportedPlatforms({
      scheme: scheme,
      configuration: configuration,
      xcworkspace: xcworkspace,
    });
    const destination = await askDestinationToTestOn(this.destinations, supportedPlatforms);
    return {
      xcworkspace: xcworkspace,
      workspaceRoot: workspaceRoot,
      scheme: scheme,
      configuration: configuration,
      destination: destination,
    };
  }

  /**
   * Execute separate command to build the project before running tests
   */
  async buildForTestingCommand() {
    // before testing we need to build the project to avoid runnning tests on old code or
    // building every time we run selected tests
    await this.buildForTesting(await this.askTestingConfigurations(), { token: undefined, coverage: false });
  }

  /**
   * Build the project for testing. Resolves to false when the build was canceled.
   */
  private async buildForTesting(
    configuration: TestingConfiguration,
    options: { token: vscode.CancellationToken | undefined; coverage: boolean },
  ): Promise<boolean> {
    this.progress.updateText("Building for testing");

    // todo: add xcodebeautify command to format output
    return await this.runXcodebuild({
      ...configuration,
      taskName: "sweetpad.build.build",
      action: "build-for-testing",
      args: ["-allowProvisioningUpdates", ...(options.coverage ? COVERAGE_ARGS : [])],
      token: options.token,
      onOutputLine: undefined,
    });
  }

  /**
   * Run `xcodebuild` as a task, so that its output is there to see. Resolves to false when it was stopped,
   * through `token` or from the terminal.
   */
  private async runXcodebuild(
    options: TestingConfiguration & {
      taskName: string;
      action: "build-for-testing" | "test-without-building";
      args: string[];
      token: vscode.CancellationToken | undefined;
      onOutputLine: ((line: string) => void) | undefined;
    },
  ): Promise<boolean> {
    const { token, onOutputLine } = options;
    if (token?.isCancellationRequested) {
      return false;
    }

    const args = [
      options.action,
      "-destination",
      getXcodeBuildDestinationString({ destination: options.destination }),
      "-scheme",
      options.scheme,
      "-configuration",
      options.configuration,
      ...options.args,
    ];
    let cwd: string;
    const workspaceType = detectWorkspaceType(options.xcworkspace);
    if (workspaceType === "spm") {
      cwd = getSwiftPMDirectory(options.xcworkspace);
    } else if (workspaceType === "xcode") {
      cwd = options.workspaceRoot;
      args.push(...xcodeContainerArgs(options.xcworkspace));
    } else {
      assertUnreachable(workspaceType);
    }

    const cancellation = token?.onCancellationRequested(() => {
      for (const execution of vscode.tasks.taskExecutions) {
        // Only one task at a time holds the lock, and that is this one
        if (execution.task.definition.lockId === BUILD_LOCK) {
          execution.terminate();
        }
      }
    });
    let isInterrupted = false;
    let isCommandDone = false;
    try {
      await runTask(this.execution, {
        workspaceRoot: options.workspaceRoot,
        name: options.taskName,
        lock: BUILD_LOCK,
        terminateLocked: true,
        callback: async (terminal) => {
          // Canceled before there was a task to stop
          if (token?.isCancellationRequested) {
            return;
          }
          try {
            await terminal.execute({
              command: getXcodeBuildCommand(),
              args: args,
              cwd: cwd,
              closeStdin: true,
              onOutputLine: onOutputLine && (async (output) => onOutputLine(output.value)),
            });
          } catch (error) {
            // Ctrl+C in the terminal. The task itself ends as if nothing was wrong.
            isInterrupted = error instanceof ExecuteTaskError && error.errorCode === 130;
            throw error;
          } finally {
            isCommandDone = true;
          }
        },
      });
    } catch (error) {
      // The terminal was closed, or another build took its place
      isInterrupted ||= !isCommandDone && error instanceof TaskError;
      if (!isInterrupted && !token?.isCancellationRequested) {
        throw error;
      }
    } finally {
      cancellation?.dispose();
    }
    return !isInterrupted && !token?.isCancellationRequested;
  }

  /**
   * Run selected tests without building the project
   * This is faster but you may need to build manually before running tests
   */
  async runTestsWithoutBuilding(request: vscode.TestRunRequest, token: vscode.CancellationToken): Promise<void> {
    // todo: add check if project is already built
    await this.startTestRun({ request, token, build: false, debug: false, coverage: false });
  }

  /**
   * Build the project and run the selected tests
   */
  async buildAndRunTests(request: vscode.TestRunRequest, token: vscode.CancellationToken): Promise<void> {
    await this.startTestRun({ request, token, build: true, debug: false, coverage: false });
  }

  /**
   * Build the project and run the selected tests in a debugger
   */
  async debugTests(request: vscode.TestRunRequest, token: vscode.CancellationToken): Promise<void> {
    await this.startTestRun({ request, token, build: true, debug: true, coverage: false });
  }

  /**
   * Build the project and run the selected tests, and show which code they ran
   */
  async runTestsWithCoverage(request: vscode.TestRunRequest, token: vscode.CancellationToken): Promise<void> {
    await this.startTestRun({ request, token, build: true, debug: false, coverage: true });
  }

  private async startTestRun(options: {
    request: vscode.TestRunRequest;
    token: vscode.CancellationToken;
    build: boolean;
    debug: boolean;
    coverage: boolean;
  }): Promise<void> {
    const { token, debug } = options;
    const configuration = await this.askTestingConfigurations();
    if (debug) {
      assertDebuggableDestination(configuration.destination);
    }

    // The first run may have just selected the project
    this.pendingChanges.project ||= this.index.xcworkspace !== configuration.xcworkspace;
    await this.refresh();

    const request = this.resolveRequest(options.request);
    const run = this.controller.createTestRun(request);
    try {
      if (options.build) {
        // before testing we need to build the project to avoid runnning tests on old code or
        // building every time we run selected tests
        const isBuilt = await this.buildForTesting(configuration, { token, coverage: options.coverage });
        if (!isBuilt) {
          return;
        }
      }
      this.progress.updateText("Running tests");
      const coverage = options.coverage
        ? new RunCoverage({ isListed: (file) => this.isListedInCoverage(file) })
        : undefined;
      await this.runTests({ request, run, configuration, token, debug, coverage });
      if (coverage && !token.isCancellationRequested) {
        this.progress.updateText("Reading code coverage");
        await coverage.report(run);
        if (coverage.isEmpty) {
          void vscode.window.showWarningMessage("SweetPad: Xcode reported no code coverage for your files.");
        }
      }
    } finally {
      run.end();
    }
  }

  /**
   * Whether a file is the user's own code, and not that of a dependency, of the build or of a test
   */
  private isListedInCoverage({ path: file, isInTests }: ReportedFile): boolean {
    const relativePath = `/${vscode.workspace.asRelativePath(vscode.Uri.file(file), false)}`;
    return (
      !isInBuildOutput(relativePath) &&
      !relativePath.includes("/SourcePackages/") &&
      // The tests of a package have its code in them
      !(isInTests && this.index.getTargetsOfFile(file).length > 0) &&
      existsSync(file)
    );
  }

  /**
   * `request` for the tests as they are listed now. They can have been listed anew since it was made, and VS
   * Code ignores results of tests that the request doesn't include.
   */
  private resolveRequest(request: vscode.TestRunRequest): vscode.TestRunRequest {
    const resolve = (item: vscode.TestItem) => this.findListedItem(item) ?? item;
    const include = request.include?.map(resolve);
    const exclude = request.exclude?.map(resolve);
    const isCurrent =
      (include ?? []).every((item, i) => item === request.include?.[i]) &&
      (exclude ?? []).every((item, i) => item === request.exclude?.[i]);
    return isCurrent ? request : new vscode.TestRunRequest(include, exclude, request.profile);
  }

  /**
   * The item in the tree that stands for the same test as `item`
   */
  private findListedItem(item: vscode.TestItem): vscode.TestItem | undefined {
    const siblings = item.parent ? this.findListedItem(item.parent)?.children : this.controller.items;
    const listed = siblings?.get(item.id);
    if (listed || item.parent || !item.uri) {
      return listed;
    }
    // A test that was listed on its own is under its target once the project is read
    const file = item.uri.fsPath;
    const id = item.id.slice(this.getUnassignedIdPrefix(file).length);
    for (const [, target] of this.controller.items) {
      const assigned = target.children.get(id);
      if (assigned && assigned.uri?.fsPath === file) {
        return assigned;
      }
    }
    return undefined;
  }

  /**
   * The test classes among `items` and everything in them, less what is in `excluded`
   */
  private getRunClasses(items: Iterable<vscode.TestItem>, excluded: Set<vscode.TestItem>): TestRunClass[] {
    const classes = new Map<vscode.TestItem, TestRunClass>();
    const addClass = (item: vscode.TestItem): TestRunClass => {
      let testClass = classes.get(item);
      if (!testClass) {
        testClass = { item, name: item.label, target: this.testItems.get(item)?.target, methods: new Map() };
        classes.set(item, testClass);
      }
      return testClass;
    };
    const visit = (item: vscode.TestItem) => {
      if (excluded.has(item)) {
        return;
      }
      const type = this.testItems.get(item)?.type;
      if (type === "class") {
        addClass(item);
      } else if (type === "method" && item.parent) {
        addClass(item.parent).methods.set(item.label, item);
      }
      for (const [, child] of item.children) {
        visit(child);
      }
    };
    for (const item of items) {
      visit(item);
    }
    return [...classes.values()];
  }

  /**
   * What Swift Testing runs of `items`: its tests, and the suites and the targets they are in, less what is in
   * `excluded`
   */
  private getRunSwiftItems(options: {
    items: Iterable<vscode.TestItem>;
    excluded: Set<vscode.TestItem>;
    defaultTarget: string | undefined;
  }): SwiftTestItem[] {
    const { excluded, defaultTarget } = options;
    const found: SwiftTestItem[] = [];
    const findContext = (item: vscode.TestItem) => {
      const context = this.testItems.get(item);
      const target = context?.target ?? defaultTarget;
      return context && target ? { ...context, target } : undefined;
    };
    const visit = (item: vscode.TestItem) => {
      const context = findContext(item);
      if (excluded.has(item) || !context) {
        return;
      }
      const { type, path: testPath = [], target } = context;
      if (type === "argument" && item.parent) {
        // Only when it was selected on its own
        const test = found.find((other) => other.item === item.parent);
        if (test) {
          test.argumentItems?.push(item);
        } else {
          found.push({ item: item.parent, target, path: testPath, isTest: true, argumentItems: [item] });
        }
        return;
      }
      if (type === "target" || type === "suite" || type === "test") {
        found.push({ item, target, path: testPath, isTest: type === "test", argumentItems: undefined });
      }
      if (type === "test") {
        return;
      }
      for (const [, child] of item.children) {
        visit(child);
      }
    };
    for (const item of options.items) {
      visit(item);
    }
    return found.some(({ isTest }) => isTest) ? found : [];
  }

  /**
   * The arguments that have `xcodebuild` run `items` and nothing else
   */
  private getOnlyArgs(items: vscode.TestItem[], defaultTarget: string | undefined): string[] {
    const names = items.flatMap((item) => {
      const urls = this.testItems.get(item)?.urls ?? [];
      return urls.length > 0 ? urls : [this.getTestIdentifier(item, defaultTarget)];
    });
    return [...new Set(names)].map((name) => `-only-testing:${name}`);
  }

  /**
   * What `-only-testing:` and `-skip-testing:` call the test: `Target/Class/method`, `Target/Suite/function()`
   */
  private getTestIdentifier(item: vscode.TestItem, defaultTarget: string | undefined): string {
    const context = this.testItems.get(item);
    const target = context?.target ?? defaultTarget;
    if (!target) {
      throw new Error("Test target is not defined");
    }
    if (context?.type === "target") {
      return target;
    }
    if (context?.path) {
      return [target, ...context.path].join("/");
    }
    const classItem = context?.type === "method" && item.parent ? item.parent : item;
    const className = getRuntimeClassName({
      target: target,
      name: classItem.label,
      enclosingTypes: this.testItems.get(classItem)?.enclosingTypes ?? [],
    });
    return [target, className, ...(classItem === item ? [] : [item.label])].join("/");
  }

  /**
   * Run selected tests after prepraration and configuration
   */
  private async runTests(options: {
    request: vscode.TestRunRequest;
    run: vscode.TestRun;
    configuration: TestingConfiguration;
    token: vscode.CancellationToken;
    debug: boolean;
    coverage: RunCoverage | undefined;
  }): Promise<void> {
    const { request, configuration, debug } = options;
    const excluded = new Set(request.exclude);

    // Running a class or a target runs everything in it
    const included = new Set(request.include);
    const isIncludedByParent = (item: vscode.TestItem): boolean =>
      item.parent !== undefined && (included.has(item.parent) || isIncludedByParent(item.parent));
    const selected = request.include?.filter((item) => !isIncludedByParent(item) && !excluded.has(item));

    let defaultTarget: string | undefined;
    if (selected?.some((item) => this.testItems.get(item)?.target === undefined)) {
      defaultTarget =
        (await askTestingTarget(this, {
          xcworkspace: configuration.xcworkspace,
          title: "Select a target to run tests",
        })) ?? undefined;
    }

    if (debug) {
      await this.runInDebugger({
        ...options,
        items: selected ?? [...this.controller.items].map(([, item]) => item).filter((item) => !excluded.has(item)),
        excluded: excluded,
        defaultTarget: defaultTarget,
        isEverything: selected === undefined,
      });
      return;
    }

    const skipArgs = this.getSkipArgs([...excluded]);
    if (!selected) {
      // Everything is what the scheme tests. A target it leaves out is an error to ask for.
      const items = [...this.controller.items].map(([, item]) => item);
      const classes = this.getRunClasses(items, excluded);
      // A parallel run prints the class of a test, but not its target
      const isAmbiguous = new Set(classes.map(({ name }) => name)).size < classes.length;
      await this.runBatch({
        ...options,
        items: items,
        classes: classes,
        swiftItems: this.getRunSwiftItems({ items, excluded, defaultTarget }),
        args: isAmbiguous ? [...skipArgs, "-parallel-testing-enabled", "NO"] : skipArgs,
        isEverything: true,
      });
      return;
    }

    for (const batch of this.splitIntoBatches(selected, excluded)) {
      const outcome = await this.runBatch({
        ...options,
        ...batch,
        swiftItems: this.getRunSwiftItems({ items: batch.items, excluded, defaultTarget }),
        args: [...this.getOnlyArgs(batch.items, defaultTarget), ...skipArgs],
        isEverything: false,
      });
      if (outcome === "canceled") {
        break;
      }
    }
  }

  /**
   * Run `items` with a debugger attached, one target after the other
   */
  private async runInDebugger(options: {
    run: vscode.TestRun;
    configuration: TestingConfiguration;
    token: vscode.CancellationToken;
    items: vscode.TestItem[];
    excluded: Set<vscode.TestItem>;
    defaultTarget: string | undefined;
    isEverything: boolean;
    coverage: RunCoverage | undefined;
  }): Promise<void> {
    const { run, configuration, token, excluded, defaultTarget, isEverything } = options;
    // Several projects can have a target of the same name
    const groups = new Map<string, { target: string; container: string | undefined; items: vscode.TestItem[] }>();
    for (const item of options.items) {
      const target = this.testItems.get(item)?.target ?? defaultTarget;
      if (target) {
        const listed = this.index.getTargets().filter(({ name }) => name === target);
        const rootId = getRootItem(item).id;
        const container = (listed.find((other) => this.getTargetId(other) === rootId) ?? listed.at(0))?.container;
        const key = `${container}:${target}`;
        const group = groups.get(key) ?? { target, container, items: [] };
        group.items.push(item);
        groups.set(key, group);
      }
    }

    const fail = (items: vscode.TestItem[], error: unknown) => {
      commonLogger.error("Failed to debug tests", { error });
      for (const item of items) {
        run.errored(item, new vscode.TestMessage(error instanceof Error ? error.message : String(error)));
      }
    };

    let leftOutCount = 0;
    for (const { target, container, items } of groups.values()) {
      if (token.isCancellationRequested) {
        break;
      }
      let executable: string | undefined;
      try {
        executable = await getTestExecutable({ ...configuration, target, container });
        if (executable !== undefined && !existsSync(executable)) {
          if (isEverything) {
            // The scheme doesn't build it
            commonLogger.log("Nothing to debug the tests of a target in", { target, executable });
            leftOutCount += 1;
            continue;
          }
          throw new ExtensionError(`The app that runs the tests wasn't built at ${executable}.\n\n${SCHEME_HINT}`);
        }
      } catch (error) {
        fail(items, error);
        continue;
      }
      const session = new TestDebugSession();
      try {
        try {
          // Without one there is nothing to wait for, and `xcodebuild` says why the tests can't run
          if (executable !== undefined) {
            await session.start({
              executable: executable,
              destination: configuration.destination,
              name: `SweetPad: ${target}`,
              folder: vscode.workspace.getWorkspaceFolder(vscode.Uri.file(configuration.workspaceRoot)),
              // Stopping the session of one target must not keep the others from running
              run: groups.size === 1 ? run : undefined,
              token: token,
            });
          }
        } catch (error) {
          if (!token.isCancellationRequested) {
            fail(items, error);
          }
          continue;
        }
        const outcome = await this.runBatch({
          ...options,
          items: items,
          classes: this.getRunClasses(items, excluded),
          swiftItems: this.getRunSwiftItems({ items, excluded, defaultTarget }),
          args: [
            ...this.getOnlyArgs(items, defaultTarget),
            // `xcodebuild` refuses those of a target that the scheme leaves out
            ...this.getSkipArgs([...excluded].filter((item) => this.testItems.get(item)?.target === target)),
            // There is one process to attach to, and it can stop for as long as it takes
            "-parallel-testing-enabled",
            "NO",
            "-test-timeouts-enabled",
            "NO",
          ],
          canBeLeftOut: isEverything,
        });
        if (outcome === "canceled") {
          break;
        }
        if (outcome === "left out") {
          leftOutCount += 1;
        }
        if (outcome === "finished" && !session.hasAttached) {
          void vscode.window.showWarningMessage(
            `SweetPad: The tests of ${target} ran without the debugger, which didn't attach in time. Debug them again.`,
          );
        }
      } finally {
        await session.stop();
      }
    }
    if (leftOutCount > 0 && leftOutCount === groups.size) {
      throw new ExtensionError(
        `The scheme “${configuration.scheme}” tests none of the targets. Run “SweetPad.Testing: Set scheme for testing” to pick another one.`,
      );
    }
  }

  private getSkipArgs(excluded: vscode.TestItem[]): string[] {
    return excluded
      .filter((item) => {
        const context = this.testItems.get(item);
        // To `xcodebuild`, skipping one argument is skipping the whole test
        return context?.target !== undefined && context.type !== "argument";
      })
      .map((item) => `-skip-testing:${this.getTestIdentifier(item, undefined)}`);
  }

  /**
   * Split the selected tests into as few `xcodebuild` calls as possible, usually one. Classes of the same name
   * in different targets take a call each: a parallel run prints the class of a test, but not its target.
   */
  private splitIntoBatches(
    items: readonly vscode.TestItem[],
    excluded: Set<vscode.TestItem>,
  ): { items: vscode.TestItem[]; classes: TestRunClass[] }[] {
    const batches: { items: vscode.TestItem[]; targetByClass: Map<string, string | undefined> }[] = [];
    for (const item of items) {
      const classes = this.getRunClasses([item], excluded);
      let batch = batches.find(({ targetByClass }) =>
        classes.every(({ name, target }) => !targetByClass.has(name) || targetByClass.get(name) === target),
      );
      if (!batch) {
        batch = { items: [], targetByClass: new Map() };
        batches.push(batch);
      }
      batch.items.push(item);
      for (const { name, target } of classes) {
        batch.targetByClass.set(name, target);
      }
    }
    return batches.map((batch) => ({ items: batch.items, classes: this.getRunClasses(batch.items, excluded) }));
  }

  /**
   * From Xcode 26 on, `xcodebuild` collects a system-wide diagnosis after a failure before it exits, which can
   * take ten minutes. Older versions don't, and may not know the option.
   */
  private async getDiagnosticsArgs(workspaceRoot: string): Promise<string[]> {
    try {
      const { major } = await getXcodeVersionInstalled({ workspaceRoot });
      return major >= 26 ? ["-collect-test-diagnostics", "never"] : [];
    } catch (error) {
      commonLogger.debug("Failed to read the Xcode version", { error });
      return [];
    }
  }

  /**
   * Run one `xcodebuild` call and report the results of its tests.
   */
  private async runBatch(options: {
    run: vscode.TestRun;
    configuration: TestingConfiguration;
    token: vscode.CancellationToken;
    items: vscode.TestItem[];
    classes: TestRunClass[];
    swiftItems: SwiftTestItem[];
    args: string[];
    isEverything: boolean;
    coverage: RunCoverage | undefined;
    /** Whether the scheme may leave out the target, which is then no error. */
    canBeLeftOut?: boolean;
  }): Promise<"finished" | "failed" | "canceled" | "left out"> {
    const { run, configuration, token, items, swiftItems, args, isEverything, coverage, canBeLeftOut } = options;
    commonLogger.debug("Running tests", {
      scheme: configuration.scheme,
      xcworkspace: configuration.xcworkspace,
      args: args,
    });

    const reporter = new TestRunReporter({ run: run, classes: options.classes });
    const output = new TestOutput({ run: run, classes: options.classes, swiftItems: swiftItems });
    const swiftReporter = new SwiftTestReporter({
      run: run,
      items: swiftItems,
      listArguments: (...listed) => this.listArguments(...listed),
    });
    let isCancelled = false;
    let error: unknown;
    const bundlePath = new ResultBundlePath();
    try {
      isCancelled = !(await this.runXcodebuild({
        ...configuration,
        taskName: "sweetpad.build.test",
        action: "test-without-building",
        args: [
          ...args,
          ...(coverage ? COVERAGE_ARGS : []),
          ...(await this.getDiagnosticsArgs(configuration.workspaceRoot)),
        ],
        token: token,
        onOutputLine: (line) => {
          reporter.readLine(line);
          swiftReporter.readLine(line);
          output.readLine(line);
          bundlePath.readLine(line);
        },
      }));
    } catch (e) {
      error = e;
    }

    if (!isCancelled) {
      coverage?.addBundle(bundlePath.value);
      if (output.needsProcessOutputs()) {
        output.addProcessOutputs(await readProcessOutputs(bundlePath.value));
      }
    }

    // Swift Testing's output leaves out which suite a test is in, and that of a parallel run why an XCTest test
    // failed. The result bundle has both.
    const needsResults = !isCancelled && (swiftItems.length > 0 || reporter.needsResults());
    const results = needsResults ? await readResultBundle(bundlePath.value) : undefined;
    reporter.end({ results, isCancelled, isEverything });
    swiftReporter.end({ results, isCancelled, isEverything });

    // A failed test makes `xcodebuild` fail too. Without one, something else went wrong.
    if (error !== undefined && !reporter.hasFailures() && !swiftReporter.hasFailures()) {
      let message = reporter.getError() ?? (error instanceof Error ? error.message : String(error));
      if (/a member of the specified test plan or scheme/.test(message)) {
        if (canBeLeftOut) {
          return "left out";
        }
        message += `\n\n${SCHEME_HINT}`;
      }
      commonLogger.error("Failed to run tests", { error: error });
      for (const item of items) {
        run.errored(item, new vscode.TestMessage(message));
      }
      return "failed";
    }
    return isCancelled ? "canceled" : "finished";
  }
}
