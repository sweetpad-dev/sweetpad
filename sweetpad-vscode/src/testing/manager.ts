import path from "node:path";

import * as vscode from "vscode";

import type { BuildManager } from "../build/manager.js";
import {
  askXcodeWorkspacePath,
  detectWorkspaceType,
  getSwiftPMDirectory,
  getWorkspaceRoot,
  getXcodeBuildDestinationString,
  xcodeContainerArgs,
} from "../build/utils.js";
import { getSupportedPlatforms, getXcodeBuildCommand } from "../common/cli/scripts.js";
import { getWorkspaceConfig } from "../common/config.js";
import { errorReporting } from "../common/error-reporting.js";
import { exec } from "../common/exec.js";
import type { ExecutionScopeService } from "../common/execution-scope.js";
import { isFileExists } from "../common/files.js";
import { commonLogger } from "../common/logger.js";
import { QuickPickCancelledError } from "../common/quick-pick.js";
import { runTask } from "../common/tasks/run.js";
import { assertUnreachable } from "../common/types.js";
import type { WorkspaceContextService } from "../common/workspace-context.js";
import type { WorkspaceStateService } from "../common/workspace-state.js";
import type { DestinationsManager } from "../destination/manager.js";
import type { Destination } from "../destination/types.js";
import type { ProgressStatusBar } from "../system/status-bar.js";
import { askConfigurationForTesting, askDestinationToTestOn, askSchemeForTesting, askTestingTarget } from "./utils.js";

type TestingInlineError = {
  fileName: string;
  lineNumber: number;
  message: string;
};

/**
 * Track the result of each `xcodebuild` test run — which tests have been processed, failed and so on.
 *
 * - methodTestId: the test method ID in the format "ClassName.methodName"
 */
class XcodebuildTestRunContext {
  private processedMethodTests = new Set<string>();
  private failedMethodTests = new Set<string>();
  private inlineErrorMap = new Map<string, TestingInlineError>();
  private methodTests: Map<string, vscode.TestItem>;

  constructor(options: { methodTests: Iterable<[string, vscode.TestItem]> }) {
    this.methodTests = new Map(options.methodTests);
  }

  getMethodTest(methodTestId: string): vscode.TestItem | undefined {
    return this.methodTests.get(methodTestId);
  }

  addProcessedMethodTest(methodTestId: string): void {
    this.processedMethodTests.add(methodTestId);
  }

  addFailedMethodTest(methodTestId: string): void {
    this.failedMethodTests.add(methodTestId);
  }

  addInlineError(methodTestId: string, error: TestingInlineError): void {
    this.inlineErrorMap.set(methodTestId, error);
  }

  getInlineError(methodTestId: string): TestingInlineError | undefined {
    return this.inlineErrorMap.get(methodTestId);
  }

  isMethodTestProcessed(methodTestId: string): boolean {
    return this.processedMethodTests.has(methodTestId);
  }

  getUnprocessedMethodTests(): vscode.TestItem[] {
    return [...this.methodTests.values()].filter((test) => !this.processedMethodTests.has(test.id));
  }

  getOverallStatus(): "passed" | "failed" | "skipped" {
    // Some tests failed
    if (this.failedMethodTests.size > 0) {
      return "failed";
    }

    // All tests passed
    if (this.processedMethodTests.size === this.methodTests.size) {
      return "passed";
    }

    // Some tests are still unprocessed
    return "skipped";
  }
}

/**
 * Index just past the string literal that starts at `start`, or `start` itself when no literal starts there.
 * Covers multi-line (`"""`) and raw (`#"…"#`) strings, and code interpolated into either.
 */
function skipStringLiteral(text: string, start: number): number {
  const opening = /#*(?:"""|")/y;
  opening.lastIndex = start;
  const delimiter = opening.exec(text)?.[0];
  if (delimiter === undefined) {
    return start;
  }

  const quotes = delimiter.replaceAll("#", "");
  const hashes = delimiter.slice(0, delimiter.length - quotes.length);
  const closing = quotes + hashes;
  const escape = `\\${hashes}`;

  let i = start + delimiter.length;
  while (i < text.length) {
    if (text.startsWith(closing, i)) {
      return i + closing.length;
    }
    // A single-line literal can't span lines, so this one is still being typed
    if (quotes === '"' && text[i] === "\n") {
      return i;
    }
    if (!text.startsWith(escape, i)) {
      i++;
      continue;
    }
    i += escape.length;
    i = text[i] === "(" ? (findClosingBracket(text, i, "(", ")") ?? text.length) + 1 : i + 1;
  }
  return text.length;
}

/**
 * Index just past the comment that starts at `start`, or `start` itself when no comment starts there.
 * Swift block comments nest.
 */
function skipComment(text: string, start: number): number {
  if (text.startsWith("//", start)) {
    const end = text.indexOf("\n", start);
    return end === -1 ? text.length : end;
  }
  if (!text.startsWith("/*", start)) {
    return start;
  }

  let depth = 0;
  let i = start;
  while (i < text.length) {
    if (text.startsWith("/*", i)) {
      depth++;
      i += 2;
    } else if (text.startsWith("*/", i)) {
      depth--;
      i += 2;
      if (depth === 0) {
        return i;
      }
    } else {
      i++;
    }
  }
  return text.length;
}

/**
 * Index of the bracket closing the first `open` at or after `start`, ignoring brackets in comments and strings.
 */
function findClosingBracket(text: string, start: number, open: string, close: string): number | null {
  let depth = 0;
  let i = start;
  while (i < text.length) {
    const next = skipStringLiteral(text, skipComment(text, i));
    if (next > i) {
      i = next;
      continue;
    }
    if (text[i] === open) {
      depth++;
    } else if (text[i] === close) {
      depth--;
      if (depth === 0) {
        return i;
      }
    }
    i++;
  }
  return null;
}

/**
 * Extracts a code block from the given text starting from the given index.
 *
 * TODO: use a proper Swift parser to find code blocks
 */
export function extractCodeBlock(text: string, startIndex: number): string | null {
  const end = findClosingBracket(text, startIndex, "{", "}");
  return end === null ? null : text.substring(startIndex, end + 1);
}

/**
 * Class names whose subclasses hold XCTest test methods. `XCTestCase` is always
 * recognized; `sweetpad.testing.baseClasses` adds project-specific ones, which
 * is the only way to reach a base class that isn't Swift source in the open
 * workspace — one from a test-support package, a pod, an Objective-C harness or
 * a binary framework. Matching is textual, so each level of a longer chain
 * (`FooTests: UITestCase: BaseTestCase: XCTestCase`) needs its own entry.
 */
function getTestBaseClasses(): Set<string> {
  return new Set(["XCTestCase", ...(getWorkspaceConfig("testing.baseClasses") ?? [])]);
}

export type TestClassMatch = {
  className: string;
  /** Offset of the `class` keyword, used to place the class item's range. */
  declarationIndex: number;
  /** Offset of the `{` that opens the class body. */
  bodyIndex: number;
};

/**
 * Find every class in `text` that inherits from one of `baseClasses`.
 *
 * TODO: use a proper Swift parser to find test classes
 */
export function findTestClasses(text: string, baseClasses: Set<string>): TestClassMatch[] {
  // A class declaration followed by the first type in its inheritance clause.
  // Swift requires the superclass to come first, so that entry is the only one
  // that can name a test base class — anything after it is a protocol.
  const declarationRegexp = /\bclass\s+(\w+)\s*(?:<[^<>{]*>)?\s*:\s*([\w.]+)/g;
  const matches: TestClassMatch[] = [];

  while (true) {
    const match = declarationRegexp.exec(text);
    if (match === null) {
      break;
    }

    // `XCTest.XCTestCase` names the same class as `XCTestCase`.
    const superclass = match[2].split(".").at(-1) ?? "";
    if (!baseClasses.has(superclass)) {
      continue;
    }

    // Protocols and a `where` clause can sit between the superclass and the body.
    const bodyIndex = text.indexOf("{", match.index + match[0].length);
    if (bodyIndex === -1) {
      continue;
    }

    matches.push({
      className: match[1],
      declarationIndex: match.index,
      bodyIndex: bodyIndex,
    });
  }

  return matches;
}

/**
 * Get all ancestor paths of a childPath that are within the parentPath (including the parentPath).
 */
function* getAncestorsPaths(options: { parentPath: string; childPath: string }): Generator<string> {
  const { parentPath, childPath } = options;

  if (!childPath.startsWith(parentPath)) {
    return;
  }

  let currentPath = path.dirname(childPath);
  while (currentPath !== parentPath) {
    yield currentPath;
    currentPath = path.dirname(currentPath);
  }
  yield parentPath;
}

type SPMPackage =
  | { type: "none" } // the folder has no Package.swift
  | { type: "unreadable" } // `swift package dump-package` failed
  | { type: "package"; testTargets: { name: string; directory: string }[] };

/**
 * Read the test targets of the package in `directory`
 */
async function readSPMPackage(directory: string): Promise<SPMPackage> {
  if (!(await isFileExists(path.join(directory, "Package.swift")))) {
    return { type: "none" };
  }

  try {
    const stdout = await exec({
      command: "swift",
      args: ["package", "dump-package"],
      cwd: directory,
    });
    const manifest: { targets?: { name: string; type: string; path?: string | null }[] } = JSON.parse(stdout);
    return {
      type: "package",
      testTargets: (manifest.targets ?? [])
        .filter((target) => target.type === "test")
        .map((target) => ({
          name: target.name,
          directory: path.join(directory, target.path ?? path.join("Tests", target.name)),
        })),
    };
  } catch (error) {
    commonLogger.error("Failed to get test target name", {
      error: error,
    });
    return { type: "unreadable" };
  }
}

/**
 * Name of the package's test target that holds the file at `testPath`
 */
function findSPMTestTarget(options: {
  spmPackage: Exclude<SPMPackage, { type: "none" }>;
  packagePath: string;
  testPath: string;
}): string | undefined {
  const { spmPackage, packagePath, testPath } = options;

  if (spmPackage.type === "unreadable") {
    // Assume the default layout: Tests/{targetName}/{testFile}.swift
    return path.relative(packagePath, testPath).match(/^Tests\/([^/]+)\//)?.[1];
  }

  const matches = spmPackage.testTargets.filter(
    (target) => !path.relative(target.directory, testPath).startsWith(".."),
  );
  return matches.length === 1 ? matches[0].name : undefined;
}

/*
 * Custom data for test items
 */
type TestItemContext = {
  type: "class" | "method";
  spmTarget?: string;
};

export class TestingManager {
  controller: vscode.TestController;
  private workspaceContext: WorkspaceContextService;
  private workspaceState: WorkspaceStateService;
  private progress: ProgressStatusBar;
  private execution: ExecutionScopeService;
  private buildManager: BuildManager;
  private destinations: DestinationsManager;

  // Inline error messages, usually is between "passed" and "failed" lines. Seems like only macOS apps have this line.
  // Example output:
  // "/Users/username/Projects/ControlRoom/ControlRoomTests/SimCtlSubCommandsTests.swift:10: error: -[ControlRoomTests.SimCtlSubCommandsTests testDeleteUnavailable] : failed: caught "NSInternalInconsistencyException", "Failed to delete unavailable device with UDID '00000000-0000-0000-0000-000000000000'."
  // "/Users/hyzyla/Developer/sweetpad-examples/ControlRoom/ControlRoomTests/Controllers/SimCtl+SubCommandsTests.swift:76: error: -[ControlRoomTests.SimCtlSubCommandsTests testDefaultsForApp] : XCTAssertEqual failed: ("1") is not equal to ("2")"
  // {filePath}:{lineNumber}: error: -[{classAndTargetName} {methodName}] : {errorMessage}
  readonly INLINE_ERROR_REGEXP = /(.*):(\d+): error: -\[.* (.*)\] : (.*)/;

  // Find test method status lines
  // Example output:
  // "Test Case '-[ControlRoomTests.SimCtlSubCommandsTests testDeleteUnavailable]' started."
  // "Test Case '-[ControlRoomTests.SimCtlSubCommandsTests testDeleteUnavailable]' passed (0.001 seconds)."
  // "Test Case '-[ControlRoomTests.SimCtlSubCommandsTests testDeleteUnavailable]' failed (0.001 seconds).")
  readonly METHOD_STATUS_REGEXP_MACOS = /Test Case '-\[(.*) (.*)\]' (.*)/;

  // "Test case 'terminal23TesMakarenko1ts.testExample1()' failed on 'Clone 1 of iPhone 14 - terminal23 (27767)' (0.154 seconds)"
  // "Test case 'terminal23TesMakarenko1ts.testExample2()' passed on 'Clone 1 of iPhone 14 - terminal23 (27767)' (0.000 seconds)"
  // "Test case 'terminal23TesMakarenko1ts.testPerformanceExample()' passed on 'Clone 1 of iPhone 14 - terminal23 (27767)' (0.254 seconds)"
  readonly METHOD_STATUS_REGEXP_IOS = /Test case '(.*)\.(.*)\(\)' (.*)/;

  // Here we are storign additional data for test items. Weak map garanties that we
  // don't keep the items in memory if they are not used anymore
  readonly testItems = new WeakMap<vscode.TestItem, TestItemContext>();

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
    // Register event listeners for updating test items when documents change or open
    vscode.workspace.onDidOpenTextDocument((document) => this.updateTestItems(document));
    vscode.workspace.onDidChangeTextDocument((event) => this.updateTestItems(event.document));

    // Initialize test items for already open documents
    for (const document of vscode.workspace.textDocuments) {
      this.updateTestItems(document);
    }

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
  }

  /**
   * Create run profile for the test controller with proper error handling
   */
  createRunProfile(options: {
    name: string;
    kind: vscode.TestRunProfileKind;
    isDefault?: boolean;
    run: (request: vscode.TestRunRequest, token: vscode.CancellationToken) => Promise<void>;
  }) {
    this.controller.createRunProfile(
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
    this.controller.dispose();
  }

  setDefaultTestingTarget(target: string | undefined) {
    this.workspaceState.update("testing.xcodeTarget", target);
  }

  getDefaultTestingTarget(): string | undefined {
    return this.workspaceState.get("testing.xcodeTarget");
  }

  /**
   * Create a new test item for the given document with additional context data
   */
  createTestItem(options: {
    id: string;
    label: string;
    uri: vscode.Uri;
    type: TestItemContext["type"];
  }): vscode.TestItem {
    const testItem = this.controller.createTestItem(options.id, options.label, options.uri);
    this.testItems.set(testItem, {
      type: options.type,
    });
    return testItem;
  }

  /**
   * Find all test methods in the given document and update the test items in test controller
   *
   * TODO: use a proper Swift parser to find test methods
   */
  updateTestItems(document: vscode.TextDocument) {
    // Remove existing test items for this document
    for (const testItem of this.controller.items) {
      if (testItem[1].uri?.toString() === document.uri.toString()) {
        this.controller.items.delete(testItem[0]);
      }
    }

    // Check if this is a Swift file
    if (!document.fileName.endsWith(".swift")) {
      return;
    }

    const text = document.getText();
    const baseClasses = getTestBaseClasses();

    for (const { className, declarationIndex, bodyIndex } of findTestClasses(text, baseClasses)) {
      const classPosition = document.positionAt(declarationIndex);

      const classTestItem = this.createTestItem({
        id: className,
        label: className,
        uri: document.uri,
        type: "class",
      });
      classTestItem.range = new vscode.Range(classPosition, classPosition);
      this.controller.items.add(classTestItem);

      const classCode = extractCodeBlock(text, bodyIndex);

      if (classCode === null) {
        continue; // Could not find class code block
      }

      // Find all test methods within the class
      const funcRegex = /func\s+(test\w+)\s*\(/g;

      while (true) {
        const funcMatch = funcRegex.exec(classCode);
        if (funcMatch === null) {
          break;
        }
        const testName = funcMatch[1];
        const position = document.positionAt(bodyIndex + funcMatch.index);

        const testItem = this.createTestItem({
          id: `${className}.${testName}`,
          label: testName,
          uri: document.uri,
          type: "method",
        });

        testItem.range = new vscode.Range(position, position);
        classTestItem.children.add(testItem);
      }
    }
  }

  /**
   * Ask common configuration options for running tests
   */
  async askTestingConfigurations(): Promise<{
    xcworkspace: string;
    workspaceRoot: string;
    scheme: string;
    configuration: string;
    destination: Destination;
  }> {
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
    const { scheme, configuration, destination, xcworkspace, workspaceRoot } = await this.askTestingConfigurations();

    // before testing we need to build the project to avoid runnning tests on old code or
    // building every time we run selected tests
    await this.buildForTesting({
      workspaceRoot: workspaceRoot,
      destination: destination,
      scheme: scheme,
      configuration: configuration,
      xcworkspace: xcworkspace,
    });
  }

  /**
   * Build the project for testing
   */
  async buildForTesting(options: {
    scheme: string;
    configuration: string;
    destination: Destination;
    xcworkspace: string;
    workspaceRoot: string;
  }) {
    this.progress.updateText("Building for testing");
    const destinationRaw = getXcodeBuildDestinationString({ destination: options.destination });

    // todo: add xcodebeautify command to format output

    await runTask(this.execution, {
      workspaceRoot: options.workspaceRoot,
      name: "sweetpad.build.build",
      lock: "sweetpad.build",
      terminateLocked: true,
      callback: async (terminal) => {
        const workspaceType = detectWorkspaceType(options.xcworkspace);
        const args: string[] = [
          "build-for-testing",
          "-destination",
          destinationRaw,
          "-allowProvisioningUpdates",
          "-scheme",
          options.scheme,
          "-configuration",
          options.configuration,
        ];

        let cwd: string;
        if (workspaceType === "spm") {
          cwd = getSwiftPMDirectory(options.xcworkspace);
        } else if (workspaceType === "xcode") {
          cwd = options.workspaceRoot;
          args.push(...xcodeContainerArgs(options.xcworkspace));
        } else {
          assertUnreachable(workspaceType);
        }

        await terminal.execute({
          command: getXcodeBuildCommand(),
          args: args,
          cwd: cwd,
          closeStdin: true,
        });
      },
    });
  }

  /**
   * Extract error message from the test output and prepare vscode TestMessage object
   * to display it in the test results.
   */
  getMethodError(options: { methodTestId: string; runContext: XcodebuildTestRunContext }) {
    const { methodTestId, runContext } = options;

    // Inline error message are usually before the "failed" line
    const error = runContext.getInlineError(methodTestId);
    if (error) {
      // detailed error message with location
      const testMessage = new vscode.TestMessage(error.message);
      testMessage.location = new vscode.Location(
        vscode.Uri.file(error.fileName),
        new vscode.Position(error.lineNumber - 1, 0),
      );
      return testMessage;
    }

    // just geeric error message, no error location or details
    // todo: parse .xcresult file to get more detailed error message
    return new vscode.TestMessage("Test failed (error message is not extracted).");
  }

  /**
   * Parse each line of the `xcodebuild` output to update the test run
   * with the test status and any inline error messages.
   */
  async parseOutputLine(options: {
    line: string;
    className: string;
    testRun: vscode.TestRun;
    runContext: XcodebuildTestRunContext;
  }) {
    const { testRun, className, runContext } = options;
    const line = options.line.trim();

    const methodStatusMatchIOS = line.match(this.METHOD_STATUS_REGEXP_IOS);
    if (methodStatusMatchIOS) {
      const [, , methodName, status] = methodStatusMatchIOS;
      const methodTestId = `${className}.${methodName}`;

      const methodTest = runContext.getMethodTest(methodTestId);
      if (!methodTest) {
        return;
      }

      if (status.startsWith("started")) {
        testRun.started(methodTest);
      } else if (status.startsWith("passed")) {
        testRun.passed(methodTest);
        runContext.addProcessedMethodTest(methodTestId);
      } else if (status.startsWith("failed")) {
        const error = this.getMethodError({
          methodTestId: methodTestId,
          runContext: runContext,
        });
        testRun.failed(methodTest, error);
        runContext.addProcessedMethodTest(methodTestId);
        runContext.addFailedMethodTest(methodTestId);
      }
      return;
    }

    const methodStatusMatchMacOS = line.match(this.METHOD_STATUS_REGEXP_MACOS);
    if (methodStatusMatchMacOS) {
      const [, , methodName, status] = methodStatusMatchMacOS;
      const methodTestId = `${className}.${methodName}`;

      const methodTest = runContext.getMethodTest(methodTestId);
      if (!methodTest) {
        return;
      }

      if (status.startsWith("started")) {
        testRun.started(methodTest);
      } else if (status.startsWith("passed")) {
        testRun.passed(methodTest);
        runContext.addProcessedMethodTest(methodTestId);
      } else if (status.startsWith("failed")) {
        const error = this.getMethodError({
          methodTestId: methodTestId,
          runContext: runContext,
        });
        testRun.failed(methodTest, error);
        runContext.addProcessedMethodTest(methodTestId);
        runContext.addFailedMethodTest(methodTestId);
      }
      return;
    }

    const inlineErrorMatch = line.match(this.INLINE_ERROR_REGEXP);
    if (inlineErrorMatch) {
      const [, filePath, lineNumber, methodName, errorMessage] = inlineErrorMatch;
      const testId = `${className}.${methodName}`;
      runContext.addInlineError(testId, {
        fileName: filePath,
        lineNumber: Number.parseInt(lineNumber, 10),
        message: errorMessage,
      });
      return;
    }
  }

  /**
   * Get list of method tests that should be runned
   */
  prepareQueueForRun(request: vscode.TestRunRequest): vscode.TestItem[] {
    const queue: vscode.TestItem[] = [];

    if (request.include) {
      // all tests selected by the user
      queue.push(...request.include);
    } else {
      // all root test items
      queue.push(...[...this.controller.items].map(([, item]) => item));
    }

    // when class test is runned, all its method tests are runned too, so we need to filter out
    // methods that should be runned as part of class test
    return queue.filter((test) => {
      const [className, methodName] = test.id.split(".");
      if (!methodName) return true;
      return !queue.some((t) => t.id === className);
    });
  }

  /**
   * For SPM packages we need to resolve the target name for the test file
   * from the Package.swift file. For some reason it doesn't use the target name
   * from xcode project
   */
  async resolveSPMTestingTarget(options: { queue: vscode.TestItem[]; workspaceRoot: string }): Promise<void> {
    // Test targets of each folder looked at so far, so that every manifest is read once per run
    const packages = new Map<string, SPMPackage>();

    for (const test of options.queue) {
      const testPath = test.uri?.fsPath;
      if (!testPath) {
        continue;
      }

      // In general all should have context, but check just in case
      const testContext = this.testItems.get(test);
      if (!testContext) {
        continue;
      }

      // Iterate over all ancestors of the test file path to find SPM file
      // Example:
      // /folder1/folder2/folder3/Tests/MyAppTests/MyAppTests.swift
      // /folder1/folder2/folder3/Tests/MyAppTests/
      // /folder1/folder2/folder3/Tests
      // /folder1/folder2/folder3
      for (const ancestorPath of getAncestorsPaths({
        parentPath: options.workspaceRoot,
        childPath: testPath,
      })) {
        let spmPackage = packages.get(ancestorPath);
        if (!spmPackage) {
          spmPackage = await readSPMPackage(ancestorPath);
          packages.set(ancestorPath, spmPackage);
        }
        if (spmPackage.type === "none") {
          continue;
        }

        // The closest package owns the file, even when none of its targets match
        testContext.spmTarget = findSPMTestTarget({ spmPackage, packagePath: ancestorPath, testPath });
        break;
      }
    }
  }

  /**
   * Run selected tests after prepraration and configuration
   */
  async runTests(options: {
    request: vscode.TestRunRequest;
    run: vscode.TestRun;
    xcworkspace: string;
    workspaceRoot: string;
    destination: Destination;
    scheme: string;
    configuration: string;
    token: vscode.CancellationToken;
  }) {
    const { xcworkspace, workspaceRoot, scheme, configuration, token, run, request } = options;

    const queue = this.prepareQueueForRun(request);

    await this.resolveSPMTestingTarget({
      workspaceRoot: workspaceRoot,
      queue: queue,
    });

    commonLogger.debug("Running tests", {
      scheme: scheme,
      xcworkspace: xcworkspace,
      tests: queue.map((test) => test.id),
    });

    for (const test of queue) {
      commonLogger.debug("Running single test from queue", {
        testId: test.id,
        testLabel: test.label,
      });

      if (token.isCancellationRequested) {
        run.skipped(test);
        continue;
      }

      const defaultTarget = await askTestingTarget(this, {
        xcworkspace: xcworkspace,
        title: "Select a target to run tests",
      });

      if (test.id.includes(".")) {
        await this.runMethodTest({
          workspaceRoot: workspaceRoot,
          run: run,
          methodTest: test,
          xcworkspace: xcworkspace,
          destination: options.destination,
          scheme: scheme,
          configuration: configuration,
          defaultTarget: defaultTarget,
        });
      } else {
        await this.runClassTest({
          workspaceRoot: workspaceRoot,
          run: run,
          classTest: test,
          scheme: scheme,
          configuration: configuration,
          xcworkspace: xcworkspace,
          destination: options.destination,
          defaultTarget: defaultTarget,
        });
      }
    }
  }

  /**
   * Run selected tests without building the project
   * This is faster but you may need to build manually before running tests
   */
  async runTestsWithoutBuilding(request: vscode.TestRunRequest, token: vscode.CancellationToken) {
    const run = this.controller.createTestRun(request);
    try {
      const { scheme, configuration, destination, xcworkspace, workspaceRoot } = await this.askTestingConfigurations();

      // todo: add check if project is already built

      this.progress.updateText("Running tests");
      await this.runTests({
        run: run,
        request: request,
        xcworkspace: xcworkspace,
        workspaceRoot: workspaceRoot,
        destination: destination,
        scheme: scheme,
        configuration: configuration,
        token: token,
      });
    } finally {
      run.end();
    }
  }

  /**
   * Build the project and run the selected tests
   */
  async buildAndRunTests(request: vscode.TestRunRequest, token: vscode.CancellationToken) {
    const run = this.controller.createTestRun(request);
    try {
      const { scheme, configuration, destination, xcworkspace, workspaceRoot } = await this.askTestingConfigurations();

      // before testing we need to build the project to avoid runnning tests on old code or
      // building every time we run selected tests
      await this.buildForTesting({
        workspaceRoot: workspaceRoot,
        scheme: scheme,
        configuration: configuration,
        destination: destination,
        xcworkspace: xcworkspace,
      });

      await this.runTests({
        run: run,
        request: request,
        xcworkspace: xcworkspace,
        workspaceRoot: workspaceRoot,
        destination: destination,
        scheme: scheme,
        configuration: configuration,
        token: token,
      });
    } finally {
      run.end();
    }
  }

  async runClassTest(options: {
    run: vscode.TestRun;
    classTest: vscode.TestItem;
    scheme: string;
    configuration: string;
    xcworkspace: string;
    workspaceRoot: string;
    destination: Destination;
    defaultTarget: string | null;
  }): Promise<void> {
    const { run, classTest, scheme, configuration, defaultTarget } = options;
    const className = classTest.id;

    const runContext = new XcodebuildTestRunContext({
      methodTests: [...classTest.children],
    });

    const destinationRaw = getXcodeBuildDestinationString({ destination: options.destination });

    // Some test items like SPM packages have a separate target for tests, in other case we use
    // the same target for all selected tests
    const testTarget = this.testItems.get(classTest)?.spmTarget ?? defaultTarget;
    if (!testTarget) {
      throw new Error("Test target is not defined");
    }

    run.started(classTest);

    try {
      await runTask(this.execution, {
        workspaceRoot: options.workspaceRoot,
        name: "sweetpad.build.test",
        lock: "sweetpad.build",
        terminateLocked: true,
        callback: async (terminal) => {
          const workspaceType = detectWorkspaceType(options.xcworkspace);
          const args: string[] = [
            "test-without-building",
            "-destination",
            destinationRaw,
            "-scheme",
            scheme,
            "-configuration",
            configuration,
            `-only-testing:${testTarget}/${classTest.id}`,
          ];

          let cwd: string;
          if (workspaceType === "spm") {
            cwd = getSwiftPMDirectory(options.xcworkspace);
          } else if (workspaceType === "xcode") {
            cwd = options.workspaceRoot;
            args.push(...xcodeContainerArgs(options.xcworkspace));
          } else {
            assertUnreachable(workspaceType);
          }

          await terminal.execute({
            command: getXcodeBuildCommand(),
            args: args,
            cwd: cwd,
            closeStdin: true,
            onOutputLine: async (output) => {
              await this.parseOutputLine({
                line: output.value,
                testRun: run,
                className: className,
                runContext: runContext,
              });
            },
          });
        },
      });
    } catch (error) {
      console.error("Test class failed due to an error", error);
      // Handle any errors during test execution
      const errorMessage = `Test class failed due to an error: ${error instanceof Error ? error.message : "Test failed"}`;
      run.failed(classTest, new vscode.TestMessage(errorMessage));

      // Mark all unprocessed child tests as failed
      for (const methodTest of runContext.getUnprocessedMethodTests()) {
        run.failed(methodTest, new vscode.TestMessage("Test failed due to an error."));
      }
    } finally {
      // Mark any unprocessed tests as skipped
      for (const methodTest of runContext.getUnprocessedMethodTests()) {
        run.skipped(methodTest);
      }

      // Determine the overall status of the test class
      const overallStatus = runContext.getOverallStatus();
      if (overallStatus === "failed") {
        run.failed(classTest, new vscode.TestMessage("One or more tests failed."));
      } else if (overallStatus === "passed") {
        run.passed(classTest);
      } else if (overallStatus === "skipped") {
        run.skipped(classTest);
      }
    }
  }

  async runMethodTest(options: {
    run: vscode.TestRun;
    methodTest: vscode.TestItem;
    xcworkspace: string;
    workspaceRoot: string;
    scheme: string;
    configuration: string;
    destination: Destination;
    defaultTarget: string | null;
  }): Promise<void> {
    const { run: testRun, methodTest, scheme, configuration, defaultTarget } = options;
    const [className, methodName] = methodTest.id.split(".");

    const runContext = new XcodebuildTestRunContext({
      methodTests: [[methodTest.id, methodTest]],
    });

    // Some test items like SPM packages have a separate target for tests, in other case we use
    // the same target for all selected tests
    const testTarget = this.testItems.get(methodTest)?.spmTarget ?? defaultTarget;

    if (!testTarget) {
      throw new Error("Test target is not defined");
    }

    const destinationRaw = getXcodeBuildDestinationString({ destination: options.destination });

    // Run "xcodebuild" command as a task to see the test output
    await runTask(this.execution, {
      workspaceRoot: options.workspaceRoot,
      name: "sweetpad.build.test",
      lock: "sweetpad.build",
      terminateLocked: true,
      callback: async (terminal) => {
        try {
          const workspaceType = detectWorkspaceType(options.xcworkspace);
          const args: string[] = [
            "test-without-building",
            "-destination",
            destinationRaw,
            "-scheme",
            scheme,
            "-configuration",
            configuration,
            `-only-testing:${testTarget}/${className}/${methodName}`,
          ];

          let cwd: string;
          if (workspaceType === "spm") {
            cwd = getSwiftPMDirectory(options.xcworkspace);
          } else if (workspaceType === "xcode") {
            cwd = options.workspaceRoot;
            args.push(...xcodeContainerArgs(options.xcworkspace));
          } else {
            assertUnreachable(workspaceType);
          }
          await terminal.execute({
            command: getXcodeBuildCommand(),
            args: args,
            cwd: cwd,
            closeStdin: true,
            onOutputLine: async (output) => {
              await this.parseOutputLine({
                line: output.value,
                testRun: testRun,
                className: className,
                runContext: runContext,
              });
            },
          });
        } catch (error) {
          // todo: ??? can we extract error message from error object?
          const errorMessage = error instanceof Error ? error.message : "Test failed";
          testRun.failed(methodTest, new vscode.TestMessage(errorMessage));
        } finally {
          if (!runContext.isMethodTestProcessed(methodTest.id)) {
            testRun.skipped(methodTest);
          }
        }
      },
    });
  }
}
