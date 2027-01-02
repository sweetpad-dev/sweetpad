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

/** What a coverage report says about a file in one of the targets that have it. */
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
    files?: {
      path: string;
      coveredLines: number;
      executableLines: number;
      functions?: { name: string; lineNumber: number; executionCount: number }[];
    }[];
  }[];
};

/** What `xccov view --archive --file <path> --json` prints: the lines of the file, by its path. */
type Archive = {
  [path: string]: {
    line: number;
    isExecutable: boolean;
    executionCount?: number;
    subranges?: { column: number; length: number; executionCount: number }[];
  }[];
};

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
  return (targets ?? []).flatMap(({ name, files }) =>
    (files ?? []).map((file) => ({
      path: file.path,
      isInTests: name.endsWith(".xctest"),
      coveredLines: file.coveredLines,
      executableLines: file.executableLines,
      functions: (file.functions ?? [])
        .filter((fn) => !CLOSURE_REGEXP.test(fn.name))
        .map((fn) => ({ name: fn.name, line: Math.max(fn.lineNumber - 1, 0), executionCount: fn.executionCount })),
    })),
  );
}

/**
 * The lines that can run in the output of `xccov view --archive --file <path> --json`
 */
export function parseCoverageLines(json: string): LineCoverage[] {
  const archive = JSON.parse(json) as Archive;
  return Object.values(archive)
    .flat()
    .filter(({ isExecutable }) => isExecutable)
    .map(({ line, executionCount, subranges }) => ({
      line: line - 1,
      executionCount: executionCount ?? 0,
      parts: (subranges ?? []).map((part) => ({
        start: Math.max(part.column - 1, 0),
        end: Math.max(part.column - 1, 0) + part.length,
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
      .map((part) => ({ ...part, executionCount: part.executionCount + same.executionCount }));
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

async function readLines(bundlePath: string, file: string): Promise<LineCoverage[]> {
  const args = ["xccov", "view", "--archive", "--file", file, "--json", bundlePath];
  return parseCoverageLines(await exec({ command: "xcrun", args, cwd: null }));
}
