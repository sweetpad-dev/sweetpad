import { existsSync } from "node:fs";
import { mkdtemp, readFile, readdir, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";

import * as sweetpadLib from "@sweetpad/native";
import * as vscode from "vscode";

import { exec } from "../common/exec.js";
import { commonLogger } from "../common/logger.js";
import { ISSUE_REGEXP, RESTART_REGEXP, type SwiftTestItem, getTestNames } from "./swift-test-run.js";
import { type TestRunClass, findRunClasses } from "./test-run.js";

// Swift Testing puts these next to what it prints, and next to what a test prints.
const ZERO_WIDTH_SPACE_REGEXP = /\u200B/g;

// What a test prints without a line break at the end has the next line of the test log right behind it.
// "value 30◇ Test case passing 1 argument value → 10 to param(_:) started."
const GLUED_REGEXP = /(?<=.)(?=[◇✔✘➜] (?:Test|Suite) |Test Case '-\[)/u;

// Only in the output of a parallel run, which leaves out what the tests print.
// "Test case 'FooTests.testA()' passed on 'My Mac - xctest (87762)' (0.000 seconds)"
const PARALLEL_REGEXP = /^Test (?:suite|case) '.*' .* on '/;

// What a test does with one argument, which isn't a test of its own
// "◇ Test case passing 1 argument value → 10 to param(_:) started."
const ARGUMENT_REGEXP = /[◇✔✘➜] Test case passing .* to (?:"(.*)"|(\S+)) (?:started|passed|failed|skipped)/u;

// The rest of what Swift Testing says about an issue: "↳ Comment"
const ISSUE_DETAIL_REGEXP = /^\s*↳ /;

const OUTPUT_FILE_NAME = "StandardOutputAndStandardError.txt";

/** What the tests of one process printed. */
export type ProcessOutput = {
  /** The target of the tests. */
  target: string | undefined;
  text: string;
};

type OutputLine = { text: string; item: vscode.TestItem | undefined };

/**
 * Tells which test each line of a serial test log is from
 */
class OutputReader {
  private readonly classes: TestRunClass[];
  private readonly swiftTestsByName = new Map<string, SwiftTestItem[]>();
  /** The XCTest test that runs now. There is never more than one. */
  private currentItem: vscode.TestItem | undefined;
  /** The Swift Testing tests that run now, by what the log calls them. The item is undefined for an unknown one. */
  private readonly running = new Map<string, { item: vscode.TestItem | undefined; count: number }>();
  /** The test with the issue that the log describes now. */
  private issueItem: vscode.TestItem | undefined;

  /** `target` is the one that the log is about, if it is about one. */
  constructor(options: { classes: TestRunClass[]; swiftItems: SwiftTestItem[]; target: string | undefined }) {
    const { target } = options;
    const isInTarget = (other: { target: string | undefined }) =>
      target === undefined || other.target === undefined || other.target === target;
    this.classes = options.classes.filter(isInTarget);
    for (const test of options.swiftItems.filter((other) => other.isTest && isInTarget(other))) {
      for (const name of getTestNames(test)) {
        this.swiftTestsByName.set(name, [...(this.swiftTestsByName.get(name) ?? []), test]);
      }
    }
  }

  read(rawLine: string): OutputLine[] {
    const line = rawLine.replace(ZERO_WIDTH_SPACE_REGEXP, "").replace(/\r?\n?$/, "");
    return line.split(GLUED_REGEXP).map((text) => ({ text, item: this.findItem(text) }));
  }

  private findItem(line: string): vscode.TestItem | undefined {
    if (ISSUE_DETAIL_REGEXP.test(line) && this.issueItem) {
      return this.issueItem;
    }
    this.issueItem = undefined;

    if (RESTART_REGEXP.test(line)) {
      this.currentItem = undefined;
      this.running.clear();
      return undefined;
    }

    const issue = line.match(ISSUE_REGEXP);
    if (issue) {
      this.issueItem = this.findSwiftItem(issue[1] ?? issue[2]);
      return this.issueItem;
    }

    const argument = line.match(ARGUMENT_REGEXP);
    if (argument) {
      return this.findSwiftItem(argument[1] ?? argument[2]);
    }

    const marker = line.includes("Test ") ? sweetpadLib.testCaseMarker(line) : null;
    if (marker?.className) {
      const item = this.findMethodItem({ ...marker, className: marker.className });
      this.currentItem = marker.status === "started" ? item : undefined;
      return item;
    }
    if (marker) {
      const item = this.findSwiftItem(marker.name);
      const count = (this.running.get(marker.name)?.count ?? 0) + (marker.status === "started" ? 1 : -1);
      if (count > 0) {
        this.running.set(marker.name, { item, count });
      } else {
        this.running.delete(marker.name);
      }
      return item;
    }

    if (this.currentItem) {
      return this.currentItem;
    }
    // Tests of Swift Testing run at the same time, and then nothing says which one a line is from
    return this.running.size === 1 ? [...this.running.values()][0].item : undefined;
  }

  private findMethodItem(marker: { module?: string; className: string; name: string }): vscode.TestItem | undefined {
    const found = findRunClasses(this.classes, marker);
    // The class stands in for a test that isn't listed
    return found.length === 1 ? (found[0].methods.get(marker.name) ?? found[0].item) : undefined;
  }

  private findSwiftItem(name: string): vscode.TestItem | undefined {
    const found = this.swiftTestsByName.get(name) ?? [];
    if (found.length !== 1) {
      return undefined;
    }
    const [{ item, argumentItems }] = found;
    if (!argumentItems) {
      return item;
    }
    // The test itself isn't part of the run when only some of its arguments are
    return argumentItems.length === 1 ? argumentItems[0] : undefined;
  }
}

/**
 * Shows the output of an `xcodebuild` test run in VS Code, each line with the test that it is from
 */
export class TestOutput {
  private readonly run: vscode.TestRun;
  private readonly classes: TestRunClass[];
  private readonly swiftItems: SwiftTestItem[];
  private readonly reader: OutputReader;
  /** Tests that the output of `xcodebuild` had something from. */
  private readonly seenItems = new Set<vscode.TestItem>();
  private isParallel = false;

  constructor(options: { run: vscode.TestRun; classes: TestRunClass[]; swiftItems: SwiftTestItem[] }) {
    this.run = options.run;
    this.classes = options.classes;
    this.swiftItems = options.swiftItems;
    this.reader = new OutputReader({ ...options, target: undefined });
  }

  /**
   * Read one line of the output
   */
  readLine(line: string): void {
    if (PARALLEL_REGEXP.test(line.trim())) {
      // The test's own output has a line like it, and comes later
      this.isParallel = true;
      this.append({ text: line.trimEnd(), item: undefined });
      return;
    }
    for (const outputLine of this.reader.read(line)) {
      if (outputLine.item) {
        this.seenItems.add(outputLine.item);
      }
      this.append(outputLine);
    }
  }

  /**
   * Whether the output left out what tests print, which only the result bundle has then
   */
  needsProcessOutputs(): boolean {
    return this.isParallel;
  }

  /**
   * Show what the result bundle has of the output
   */
  addProcessOutputs(outputs: ProcessOutput[]): void {
    for (const { target, text } of outputs) {
      const reader = new OutputReader({ classes: this.classes, swiftItems: this.swiftItems, target });
      const lines = text
        .replace(/\n$/, "")
        .split("\n")
        .flatMap((line) => reader.read(line));
      // Some targets of a parallel run can be serial, and the bundle has those too
      if (!lines.some(({ item }) => item && this.seenItems.has(item))) {
        for (const line of lines) {
          this.append(line);
        }
      }
    }
  }

  private append({ text, item }: OutputLine): void {
    // VS Code shows it in a terminal
    this.run.appendOutput(`${text}\r\n`, undefined, item);
  }
}

/**
 * What the tests printed by the result bundle at `bundlePath`, which has a file for each process that ran tests
 */
export async function readProcessOutputs(bundlePath: string | undefined): Promise<ProcessOutput[]> {
  if (bundlePath === undefined || !existsSync(bundlePath)) {
    return [];
  }
  const directory = await mkdtemp(path.join(tmpdir(), "sweetpad-test-output-"));
  try {
    try {
      await exec({
        command: "xcrun",
        args: ["xcresulttool", "export", "diagnostics", "--path", bundlePath, "--output-path", directory],
        cwd: null,
      });
    } catch (error) {
      // It may have exported the files all the same
      commonLogger.warn("Failed to export the output of the tests", { error, bundlePath });
    }
    const files = (await readdir(directory, { recursive: true })).filter(
      (file) => path.basename(file) === OUTPUT_FILE_NAME,
    );
    return await Promise.all(
      files.toSorted().map(async (file) => ({
        // "AppTests-0B5C6D5E-54F7-4E0B-8C0F-0A1B2C3D4E5F/StandardOutputAndStandardError.txt"
        target: path.basename(path.dirname(file)).match(/^(.+)-[0-9A-F]{8}(?:-[0-9A-F]{4}){3}-[0-9A-F]{12}$/i)?.[1],
        text: await readFile(path.join(directory, file), "utf8"),
      })),
    );
  } catch (error) {
    commonLogger.error("Failed to read the output of the tests", { error, bundlePath });
    return [];
  } finally {
    await rm(directory, { recursive: true, force: true });
  }
}
