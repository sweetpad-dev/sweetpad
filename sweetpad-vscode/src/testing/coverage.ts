import { existsSync } from "node:fs";

import * as vscode from "vscode";

import { exec } from "../common/exec.js";
import { commonLogger } from "../common/logger.js";

/** A function in a coverage report. */
type FunctionCoverage = {
  name: string;
  /** Zero-based. */
  line: number;
  executionCount: number;
};

/** What a coverage report says about a file in one of the targets that have it. The numbers are of all of them. */
export type ReportedFile = {
  path: string;
  /** Whether the target is a test bundle. */
  isInTests: boolean;
  coveredLines: number;
  executableLines: number;
  functions: FunctionCoverage[];
};

/** A line that can run. */
export type LineCoverage = {
  /** Zero-based. */
  line: number;
  executionCount: number;
  /** The parts of it that run a different number of times than the line, with zero-based columns. */
  parts: { start: number; end: number; executionCount: number }[];
};

/** What `xccov view --report --json` prints. */
type Report = {
  targets?: {
    name: string;
    buildProductPath?: string;
    files?: {
      path: string;
      coveredLines: number;
      executableLines: number;
      functions?: { name: string; lineNumber: number; executionCount: number }[];
    }[];
  }[];
};

/** What `xccov view --archive --json` prints: the lines of each file, or of the one asked for, by its path. */
type Archive = {
  [path: string]: {
    line: number;
    isExecutable: boolean;
    executionCount?: number;
    /** One without a length goes on to the end of the line. */
    subranges?: { column: number; length: number; executionCount: number }[];
  }[];
};

/** A column past the end of any line. */
const LINE_END = 2 ** 31 - 1;

// "closure #1 in Calc.total(_:)", "implicit closure #2 in ...". Xcode lists them inside of their function.
const CLOSURE_REGEXP = /^(?:implicit )?closure #\d+ /;

/**
 * Whether this VS Code can show code coverage
 */
export function isCoverageSupported(): boolean {
  return vscode.FileCoverage !== undefined;
}

/**
 * The files in the output of `xccov view --report --json`, each as often as there are targets that have it
 */
export function parseCoverageReport(json: string): ReportedFile[] {
  const { targets } = JSON.parse(json) as Report;
  return (targets ?? []).flatMap(({ name, buildProductPath, files }) =>
    (files ?? []).map((file) => ({
      path: file.path,
      // Only an Xcode project's target has the extension in its name
      isInTests: name.endsWith(".xctest") || (buildProductPath ?? "").includes(".xctest/"),
      coveredLines: file.coveredLines,
      executableLines: file.executableLines,
      functions: (file.functions ?? [])
        .filter((fn) => !CLOSURE_REGEXP.test(fn.name))
        .map((fn) => ({ name: fn.name, line: Math.max(fn.lineNumber - 1, 0), executionCount: fn.executionCount })),
    })),
  );
}

/**
 * The lines that can run of each file in the output of `xccov view --archive --json`, by its path
 */
export function parseCoverageLines(json: string): Map<string, LineCoverage[]> {
  const archive = JSON.parse(json) as Archive;
  return new Map(Object.entries(archive).map(([file, lines]) => [file, parseLines(lines)]));
}

function parseLines(lines: Archive[string]): LineCoverage[] {
  return lines
    .filter(({ isExecutable }) => isExecutable)
    .map(({ line, executionCount, subranges }) => ({
      line: line - 1,
      executionCount: executionCount ?? 0,
      parts: (subranges ?? []).map((part) => ({
        start: Math.max(part.column - 1, 0),
        end: part.length === 0 ? LINE_END : Math.max(part.column - 1, 0) + part.length,
        executionCount: part.executionCount,
      })),
    }));
}

/** `lists` of the same file as one. */
function mergeLines(lists: LineCoverage[][]): LineCoverage[] {
  const merged = new Map<number, LineCoverage>();
  for (const line of lists.flat()) {
    const same = merged.get(line.line);
    if (!same) {
      merged.set(line.line, line);
      continue;
    }
    const parts = same.parts.map((part) => {
      const other = line.parts.find(({ start, end }) => start === part.start && end === part.end);
      // Without a count of its own, a part ran as often as the line
      return { ...part, executionCount: part.executionCount + (other ?? line).executionCount };
    });
    const added = line.parts
      .filter((part) => !same.parts.some(({ start, end }) => start === part.start && end === part.end))
      .map(({ start, end, executionCount }) => ({ start, end, executionCount: executionCount + same.executionCount }));
    merged.set(line.line, {
      line: line.line,
      executionCount: same.executionCount + line.executionCount,
      parts: [...parts, ...added],
    });
  }
  return [...merged.values()].toSorted((a, b) => a.line - b.line);
}

/** `lists` of the same file's functions as one. */
function mergeFunctions(lists: FunctionCoverage[][]): FunctionCoverage[] {
  const merged = new Map<string, FunctionCoverage>();
  for (const fn of lists.flat()) {
    const key = `${fn.line}:${fn.name}`;
    merged.set(key, { ...fn, executionCount: fn.executionCount + (merged.get(key)?.executionCount ?? 0) });
  }
  return [...merged.values()];
}

async function readReport(bundlePath: string): Promise<ReportedFile[]> {
  const args = ["xccov", "view", "--report", "--json", bundlePath];
  return parseCoverageReport(await exec({ command: "xcrun", args, cwd: null }));
}

/** The lines of `file`, or of every file there is. */
async function readLines(bundlePath: string, file: string | undefined): Promise<Map<string, LineCoverage[]>> {
  const args = ["xccov", "view", "--archive", ...(file === undefined ? [] : ["--file", file]), "--json", bundlePath];
  return parseCoverageLines(await exec({ command: "xcrun", args, cwd: null }));
}

/** What it takes to get the details of a file once it is opened. */
type CoverageSource = { path: string; bundlePaths: string[]; functions: FunctionCoverage[] };

const sources = new WeakMap<vscode.FileCoverage, CoverageSource>();

/**
 * The code coverage of a test run, which can take several `xcodebuild` calls
 */
export class RunCoverage {
  private readonly bundlePaths: string[] = [];
  private hasFiles = false;
  private readonly isListed: (file: ReportedFile) => boolean;

  /** `isListed` is whether to show a file, in one of the targets that have it. */
  constructor(options: { isListed: (file: ReportedFile) => boolean }) {
    this.isListed = options.isListed;
  }

  /**
   * Count in the result bundle of an `xcodebuild` call
   */
  addBundle(bundlePath: string | undefined): void {
    if (bundlePath !== undefined && existsSync(bundlePath)) {
      this.bundlePaths.push(bundlePath);
    }
  }

  /** Whether tests ran, and there was nothing to show for it. */
  get isEmpty(): boolean {
    return this.bundlePaths.length > 0 && !this.hasFiles;
  }

  /**
   * Show the coverage in VS Code
   */
  async report(run: vscode.TestRun): Promise<void> {
    const files = new Map<string, { bundlePath: string; file: ReportedFile }[]>();
    for (const bundlePath of this.bundlePaths) {
      try {
        const reported = (await readReport(bundlePath)).filter((file) => this.isListed(file));
        // The targets that share a file have the same numbers for it
        for (const file of new Map(reported.map((other) => [other.path, other])).values()) {
          files.set(file.path, [...(files.get(file.path) ?? []), { bundlePath, file }]);
        }
      } catch (error) {
        commonLogger.error("Failed to read the code coverage", { error, bundlePath });
      }
    }
    this.hasFiles = files.size > 0;

    // How many lines two calls cover together takes knowing which ones these are
    const isShared = [...files.values()].some((reports) => reports.length > 1);
    const lines = isShared ? await readAllLines(this.bundlePaths, undefined) : new Map<string, LineCoverage[]>();
    for (const [path, reports] of files) {
      const source = {
        path: path,
        bundlePaths: reports.map(({ bundlePath }) => bundlePath),
        functions: mergeFunctions(reports.map(({ file }) => file.functions)),
      };
      const best = reports.map(({ file }) => file).reduce((a, b) => (b.coveredLines > a.coveredLines ? b : a));
      reportFile(run, source, reports.length > 1 ? (countLines(lines.get(path)) ?? best) : best);
    }
  }
}

type LineCount = Pick<ReportedFile, "coveredLines" | "executableLines">;

function countLines(lines: LineCoverage[] | undefined): LineCount | undefined {
  return (
    lines && {
      coveredLines: lines.filter(({ executionCount }) => executionCount > 0).length,
      executableLines: lines.length,
    }
  );
}

function reportFile(run: vscode.TestRun, source: CoverageSource, lines: LineCount): void {
  if (!vscode.FileCoverage) {
    return;
  }
  const { functions } = source;
  const calledCount = functions.filter(({ executionCount }) => executionCount > 0).length;
  const coverage = new vscode.FileCoverage(
    vscode.Uri.file(source.path),
    new vscode.TestCoverageCount(lines.coveredLines, lines.executableLines),
    undefined,
    functions.length > 0 ? new vscode.TestCoverageCount(calledCount, functions.length) : undefined,
  );
  sources.set(coverage, source);
  run.addCoverage(coverage);
}

/** The lines of `file`, or of every file, in all of `bundlePaths` together. Those that can't be read are left out. */
async function readAllLines(bundlePaths: string[], file: string | undefined): Promise<Map<string, LineCoverage[]>> {
  const lists = new Map<string, LineCoverage[][]>();
  for (const bundlePath of bundlePaths) {
    try {
      for (const [path, lines] of await readLines(bundlePath, file)) {
        lists.set(path, [...(lists.get(path) ?? []), lines]);
      }
    } catch (error) {
      // `xcodebuild` deletes old bundles
      commonLogger.error("Failed to read the lines that ran", { error, bundlePath, file });
    }
  }
  return new Map([...lists].map(([path, all]) => [path, mergeLines(all)]));
}

/**
 * Which lines and functions of a file ran, for VS Code to show in its editor
 */
export async function loadCoverageDetails(coverage: vscode.FileCoverage): Promise<vscode.FileCoverageDetail[]> {
  const source = sources.get(coverage);
  if (!source) {
    return [];
  }
  const lines = (await readAllLines(source.bundlePaths, source.path)).get(source.path) ?? [];
  return [
    ...source.functions.map(
      ({ name, line, executionCount }) =>
        new vscode.DeclarationCoverage(name, executionCount, new vscode.Position(line, 0)),
    ),
    ...lines.map(({ line, executionCount, parts }) => {
      const branches = parts.map(
        (part) => new vscode.BranchCoverage(part.executionCount, new vscode.Range(line, part.start, line, part.end)),
      );
      // A position stands for the whole line
      return new vscode.StatementCoverage(executionCount, new vscode.Position(line, 0), branches);
    }),
  ];
}
