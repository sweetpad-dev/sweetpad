import { existsSync } from "node:fs";
import path from "node:path";

import * as vscode from "vscode";

import { exec } from "../common/exec.js";
import { commonLogger } from "../common/logger.js";

/** Why a test failed. */
export type TestFailure = {
  text: string;
  /** The file, with its full path or only by name, and a zero-based line. */
  location: { file: string; line: number } | undefined;
};

export type TestResult = "passed" | "failed" | "skipped";

/** A test in a result bundle. */
export type BundleTest = {
  target: string;
  /** Its suite or class and its name, with parentheses for XCTest's too: `Suite/function()`, `Class/method()`. */
  identifier: string;
  result: TestResult;
  /** How long it took, in milliseconds. */
  duration: number | undefined;
  failures: TestFailure[];
  /**
   * Undefined when the bundle doesn't say. That is so in bundles of older Xcode versions, and for what went wrong
   * outside of any test, such as a crash of the test process.
   */
  framework: "XCTest" | "Swift Testing" | undefined;
};

/** A node of what `xcresulttool get test-results tests` prints. */
type BundleNode = {
  name?: string;
  nodeType?: string;
  nodeIdentifier?: string;
  nodeIdentifierURL?: string;
  result?: string;
  durationInSeconds?: number;
  sourceLocation?: { filePath: string; lineNumber: number };
  children?: BundleNode[];
};

// How Xcode puts the location in a message when it doesn't give it on its own
// "MathTests.swift:12: Expectation failed: 1 == 2"
const LOCATION_REGEXP = /^([^/:]+\.swift):(\d+): ([\s\S]*)$/;

/** The failures in `node`, each with the argument it is about if the test takes any. */
function getFailures(node: BundleNode, argument: string | undefined): TestFailure[] {
  return (node.children ?? []).flatMap((child) => {
    const name = child.name ?? "";
    if (child.nodeType === "Failure Message") {
      const [, fileName, lineNumber, rest] = name.match(LOCATION_REGEXP) ?? [];
      const text = rest ?? name;
      const { filePath, lineNumber: line } = child.sourceLocation ?? {
        filePath: fileName,
        lineNumber: Number.parseInt(lineNumber, 10),
      };
      return [
        {
          text: argument === undefined ? text : `${argument}: ${text}`,
          location: filePath === undefined ? undefined : { file: filePath, line: line - 1 },
        },
      ];
    }
    return getFailures(child, child.nodeType === "Arguments" ? name : argument);
  });
}

/** The result of a test case. Undefined when it has none, as when the test process died on it. */
function getResult(node: BundleNode): TestResult | undefined {
  switch (node.result) {
    case "Passed":
    case "Expected Failure":
      return "passed";
    case "Failed":
      return "failed";
    case "Skipped":
      return "skipped";
    default:
      return undefined;
  }
}

/** `failures` without those that repeat one before them, as when a test failed the same way twice. */
function withoutRepeats(failures: TestFailure[]): TestFailure[] {
  return [...new Map(failures.map((failure) => [JSON.stringify(failure), failure])).values()];
}

/**
 * The tests in the output of `xcresulttool get test-results tests`
 */
export function parseResultBundle(json: string): BundleTest[] {
  const tests = new Map<string, BundleTest>();

  const visit = (node: BundleNode, target: string | undefined) => {
    if (node.nodeType === "Test Case") {
      const { nodeIdentifier: identifier, nodeIdentifierURL: url } = node;
      const result = getResult(node);
      if (target === undefined || !identifier || !result) {
        return;
      }
      // Only the URL of an XCTest method is without parentheses
      const framework = url === undefined ? undefined : url.endsWith(")") ? "Swift Testing" : "XCTest";
      const failures = withoutRepeats(getFailures(node, undefined));
      const duration = node.durationInSeconds === undefined ? undefined : node.durationInSeconds * 1000;
      // A class and a suite can have the same name
      const key = `${framework}:${target}/${identifier}`;
      // Overloads share an identifier
      const overload = tests.get(key);
      if (overload) {
        overload.failures.push(...failures);
        overload.duration = (overload.duration ?? 0) + (duration ?? 0);
        if (result === "failed" || overload.result === "skipped") {
          overload.result = result;
        }
      } else {
        tests.set(key, { target, identifier, result, duration, failures, framework });
      }
      return;
    }
    const isBundle = node.nodeType === "Unit test bundle" || node.nodeType === "UI test bundle";
    for (const child of node.children ?? []) {
      visit(child, isBundle ? node.name : target);
    }
  };

  const { testNodes } = JSON.parse(json) as { testNodes?: BundleNode[] };
  for (const node of testNodes ?? []) {
    visit(node, undefined);
  }
  return [...tests.values()];
}

/**
 * Where `xcodebuild` keeps the result bundle of a test run, which it says at the end of its output. It deletes old
 * ones on its own.
 *
 * "Test session results, code coverage, and logs:"
 * "\t/Users/username/Library/Developer/Xcode/DerivedData/App-abc/Logs/Test/Test-App-2027.01.01_20-58-27-+0100.xcresult"
 */
export class ResultBundlePath {
  value: string | undefined;
  private isAnnounced = false;

  /**
   * Read one line of the output
   */
  readLine(line: string): void {
    const text = line.trim();
    // A line of the error output can come in between
    if (this.isAnnounced && path.isAbsolute(text) && text.endsWith(".xcresult")) {
      this.value = text;
    }
    this.isAnnounced ||= text === "Test session results, code coverage, and logs:";
  }
}

/**
 * The tests in the result bundle at `bundlePath`. Undefined when it can't be read, as when
 * `xcodebuild` stopped before it ran anything.
 */
export async function readResultBundle(bundlePath: string | undefined): Promise<BundleTest[] | undefined> {
  if (bundlePath === undefined || !existsSync(bundlePath)) {
    commonLogger.debug("The test run has no result bundle", { bundlePath: bundlePath });
    return undefined;
  }
  try {
    const output = await exec({
      command: "xcrun",
      args: ["xcresulttool", "get", "test-results", "tests", "--path", bundlePath, "--compact"],
      cwd: null,
    });
    return parseResultBundle(output);
  } catch (error) {
    commonLogger.error("Failed to read the test results", { error: error, bundlePath: bundlePath });
    return undefined;
  }
}

/**
 * `failure` the way VS Code shows it for the test `item`
 */
export function createTestMessage(failure: TestFailure, item: vscode.TestItem): vscode.TestMessage {
  const { text, location } = failure;
  const message = new vscode.TestMessage(text);
  const isFullPath = location !== undefined && path.isAbsolute(location.file);
  const uri = isFullPath ? vscode.Uri.file(location.file) : item.uri;
  if (location && uri && path.basename(uri.fsPath) === path.basename(location.file)) {
    message.location = new vscode.Location(uri, new vscode.Position(Math.max(location.line, 0), 0));
  }
  return message;
}
