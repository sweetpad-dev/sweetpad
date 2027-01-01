import * as sweetpadLib from "@sweetpad/native";
import * as vscode from "vscode";

/**
 * A test class in a run, with the methods of it that are to run.
 */
export type TestRunClass = {
  item: vscode.TestItem;
  name: string;
  /** The target it belongs to, undefined when SweetPad doesn't know it. */
  target: string | undefined;
  methods: Map<string, vscode.TestItem>;
};

/**
 * The module a target's classes are in, unless the target names it otherwise: its name, with everything that
 * can't be in an identifier replaced.
 */
function getModuleName(target: string): string {
  return target.replaceAll(/[^\p{L}\p{N}_]/gu, "_").replace(/^\p{N}/u, "_");
}

/**
 * What `xcodebuild` calls a test class: its name, or the mangled one the Objective-C runtime has for a class
 * nested in other types, such as `_TtCO8AppTests5Outer10InnerTests` for `Outer.InnerTests`.
 */
export function getRuntimeClassName(options: {
  target: string;
  name: string;
  enclosingTypes: sweetpadLib.SwiftEnclosingType[];
}): string {
  const { target, name, enclosingTypes } = options;
  if (enclosingTypes.length === 0) {
    return name;
  }
  const kinds = enclosingTypes.map(({ kind }) => ({ class: "C", struct: "V", enum: "O" })[kind]).toReversed();
  const names = [getModuleName(target), ...enclosingTypes.map((type) => type.name), name];
  return `_TtC${kinds.join("")}${names.map((part) => `${part.length}${part}`).join("")}`;
}

/**
 * The module and the name without enclosing types of a class in the output
 */
function parseClassName(marker: { module?: string; className: string }): { module?: string; name: string } {
  const mangled = marker.className.match(/^_Tt[COV]+(\d.*)/)?.[1];
  if (mangled === undefined) {
    return { module: marker.module, name: marker.className.slice(marker.className.lastIndexOf(".") + 1) };
  }

  const names: string[] = [];
  let rest = mangled;
  while (rest !== "") {
    // `P` is in front of the file's own identifier, which comes with a private type
    const length = rest.match(/^P?(\d+)/);
    if (!length) {
      break;
    }
    const end = length[0].length + Number.parseInt(length[1], 10);
    names.push(rest.slice(length[0].length, end));
    rest = rest.slice(end);
  }
  return { module: names[0], name: names.at(-1) ?? marker.className };
}

// Assertion failures, printed before the "failed" line of their test. A parallel run doesn't print them.
// Example output:
// "/Users/username/Projects/ControlRoom/ControlRoomTests/SimCtlSubCommandsTests.swift:10: error: -[ControlRoomTests.SimCtlSubCommandsTests testDeleteUnavailable] : failed: caught "NSInternalInconsistencyException", "Failed to delete unavailable device with UDID '00000000-0000-0000-0000-000000000000'."
// "/Users/hyzyla/Developer/sweetpad-examples/ControlRoom/ControlRoomTests/Controllers/SimCtl+SubCommandsTests.swift:76: error: -[ControlRoomTests.SimCtlSubCommandsTests testDefaultsForApp] : XCTAssertEqual failed: ("1") is not equal to ("2")"
// {filePath}:{lineNumber}: error: -[{moduleAndClassName} {methodName}] : {errorMessage}
const INLINE_ERROR_REGEXP = /^(.*?):(\d+): error: -\[(\S+ \S+)\] : (.*)/;

// Why `xcodebuild` ran no tests, or stopped halfway. The reason can go on for a few lines, up to an empty one.
// Example output:
// "xcodebuild: error: Failed to build project App with scheme App.: Cannot test target “AppTests” on “My Mac”: ..."
// "Testing failed:"
const RUN_ERROR_REGEXP = /^(xcodebuild: error: |Testing failed:)/;

/**
 * Follow the output of an `xcodebuild` test run and report each test's result to VS Code.
 *
 * Classes and targets get no result of their own: VS Code works it out from the tests inside.
 */
export class TestRunReporter {
  private readonly run: vscode.TestRun;
  /** By name, as several targets can have a class of the same name. */
  private readonly classes = new Map<string, TestRunClass[]>();
  /** Assertion failures of the tests that haven't ended yet. */
  private readonly messages = new Map<string, vscode.TestMessage[]>();
  private readonly startedItems = new Set<vscode.TestItem>();
  private readonly finishedItems = new Set<vscode.TestItem>();
  private readonly failedItems = new Set<vscode.TestItem>();
  private readonly seenTargets = new Set<string | undefined>();
  private readonly errorLines: string[] = [];
  private isReadingError = false;

  constructor(options: { run: vscode.TestRun; classes: TestRunClass[] }) {
    this.run = options.run;
    for (const testClass of options.classes) {
      this.classes.set(testClass.name, [...(this.classes.get(testClass.name) ?? []), testClass]);
    }
  }

  /**
   * Read one line of the output
   */
  readLine(rawLine: string): void {
    const line = rawLine.trim();

    const marker = line.startsWith("Test ") ? sweetpadLib.testCaseMarker(line) : null;
    if (marker?.className) {
      // A name with parentheses is a Swift Testing function, and its suite can share its name with a class
      if (!marker.name.endsWith(")")) {
        this.report({ ...marker, className: marker.className });
      }
      return;
    }

    const inlineError = line.match(INLINE_ERROR_REGEXP);
    if (inlineError) {
      const [, filePath, lineNumber, testId, errorMessage] = inlineError;
      const message = new vscode.TestMessage(errorMessage);
      message.location = new vscode.Location(
        vscode.Uri.file(filePath),
        new vscode.Position(Number.parseInt(lineNumber, 10) - 1, 0),
      );
      this.messages.set(testId, [...(this.messages.get(testId) ?? []), message]);
      return;
    }

    if (RUN_ERROR_REGEXP.test(line)) {
      this.isReadingError = true;
    } else if (line === "") {
      this.isReadingError = false;
    }
    if (this.isReadingError) {
      this.errorLines.push(line);
    }
  }

  private report(marker: {
    status: sweetpadLib.TestCaseMarker["status"];
    module?: string;
    className: string;
    name: string;
  }): void {
    const { status, className, name } = marker;

    const { module, name: unqualifiedName } = parseClassName(marker);
    const classes = this.classes.get(unqualifiedName) ?? [];
    const classesInModule = classes.filter(({ target }) => target !== undefined && getModuleName(target) === module);
    const candidates = classesInModule.length > 0 ? classesInModule : classes;

    const testId = `${marker.module === undefined ? "" : `${marker.module}.`}${className} ${name}`;
    // todo: parse .xcresult file to get more detailed error message
    const messages = this.messages.get(testId) ?? [
      new vscode.TestMessage("Test failed (error message is not extracted)."),
    ];
    if (status !== "started") {
      this.messages.delete(testId);
    }

    for (const testClass of candidates) {
      this.seenTargets.add(testClass.target);

      const item = testClass.methods.get(name);
      if (!item) {
        this.reportUnlisted({ testClass, name, status, messages });
      } else if (status === "started") {
        this.startedItems.add(item);
        this.run.started(item);
      } else if (status === "failed") {
        this.finishedItems.add(item);
        this.failedItems.add(item);
        this.run.failed(item, messages);
      } else if (candidates.length > 1 && this.failedItems.has(item)) {
        // The output doesn't say whose test this is, and the one of the same name has failed
      } else if (status === "passed") {
        this.finishedItems.add(item);
        this.failedItems.delete(item);
        this.run.passed(item);
      } else {
        this.finishedItems.add(item);
        this.run.skipped(item);
      }
    }
  }

  /**
   * A test that isn't listed under its class, such as one it inherits. The class itself stands in for it.
   */
  private reportUnlisted(options: {
    testClass: TestRunClass;
    name: string;
    status: sweetpadLib.TestCaseMarker["status"];
    messages: vscode.TestMessage[];
  }): void {
    const { testClass, name, status, messages } = options;
    if (status === "failed") {
      this.finishedItems.add(testClass.item);
      this.failedItems.add(testClass.item);
      this.run.failed(testClass.item, [new vscode.TestMessage(`${name} failed.`), ...messages]);
    } else if (status === "passed" && testClass.methods.size === 0 && !this.failedItems.has(testClass.item)) {
      this.finishedItems.add(testClass.item);
      this.run.passed(testClass.item);
    }
  }

  hasFailures(): boolean {
    return this.failedItems.size > 0;
  }

  /**
   * The reason `xcodebuild` gave for not running the tests
   */
  getError(): string | undefined {
    return this.errorLines.length > 0 ? this.errorLines.join("\n") : undefined;
  }

  /**
   * Settle the tests the output said nothing more about. `isEverything` is a run of whatever the scheme has,
   * in which a target that never came up is one the scheme leaves out.
   */
  end(options: { isCancelled: boolean; isEverything: boolean }): void {
    for (const testClass of [...this.classes.values()].flat()) {
      if (options.isEverything && !this.seenTargets.has(testClass.target)) {
        continue;
      }
      const items = testClass.methods.size > 0 ? testClass.methods.values() : [testClass.item];
      for (const item of items) {
        if (this.finishedItems.has(item)) {
          continue;
        }
        if (this.startedItems.has(item) && !options.isCancelled) {
          this.failedItems.add(item);
          this.run.failed(item, new vscode.TestMessage("The test didn't finish. It may have crashed."));
        } else {
          this.run.skipped(item);
        }
      }
    }
  }
}
