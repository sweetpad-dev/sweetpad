import { beforeEach, describe, expect, it, vi } from "vitest";
import * as vscode from "vscode";

import { exec } from "../common/exec";
import { type ReportedFile, RunCoverage, loadCoverageDetails } from "./coverage";

vi.mock("../common/exec", () => ({ exec: vi.fn() }));
vi.mock("../common/logger", () => ({ commonLogger: { error: vi.fn() } }));
vi.mock("node:fs", async (importOriginal) => ({ ...(await importOriginal<object>()), existsSync: () => true }));

const CALC = "/repo/Sources/Kit/Calc.swift";
const TESTS = "/repo/Tests/KitTests/CalcTests.swift";

// Cut down from what Xcode 27.3 prints for a package, whose test target has the package's own code in it too
const CALC_REPORT = {
  name: "Calc.swift",
  path: CALC,
  coveredLines: 2,
  executableLines: 4,
  functions: [
    { name: "plus(_:_:)", lineNumber: 3, executionCount: 2 },
    { name: "closure #1 in plus(_:_:)", lineNumber: 4, executionCount: 2 },
    { name: "neverCalled(_:)", lineNumber: 12, executionCount: 0 },
  ],
};
const REPORT = {
  targets: [
    { name: "Kit", buildProductPath: "/DD/Debug/PackageFrameworks/Kit.framework/Kit", files: [CALC_REPORT] },
    {
      name: "KitTests",
      buildProductPath: "/DD/Debug/KitTests.xctest/Contents/MacOS/KitTests",
      files: [CALC_REPORT, { path: TESTS, coveredLines: 9, executableLines: 9, functions: [] }],
    },
  ],
};
const LINES = [
  { line: 1, isExecutable: false },
  { line: 3, isExecutable: true, executionCount: 2 },
  { line: 8, isExecutable: true, executionCount: 1, subranges: [{ column: 25, length: 1, executionCount: 0 }] },
  { line: 12, isExecutable: true, executionCount: 0 },
  { line: 18, isExecutable: true, executionCount: 0, subranges: [{ column: 14, length: 0, executionCount: 0 }] },
];
// Another run, which got to other lines
const OTHER_LINES = [
  { line: 3, isExecutable: true, executionCount: 1 },
  { line: 8, isExecutable: true, executionCount: 1 },
  { line: 12, isExecutable: true, executionCount: 3 },
  { line: 18, isExecutable: true, executionCount: 0 },
];

const range = (line: number, start: number, end: number) => ({
  start: { line, character: start },
  end: { line, character: end },
});

/** The coverage of `bundlePaths` the way VS Code gets it. */
async function report(bundlePaths: string[], isListed: (file: ReportedFile) => boolean = () => true) {
  const coverage = new RunCoverage({ isListed });
  for (const bundlePath of bundlePaths) {
    coverage.addBundle(bundlePath);
  }
  const files: vscode.FileCoverage[] = [];
  await coverage.report({ addCoverage: (file: vscode.FileCoverage) => files.push(file) } as unknown as vscode.TestRun);
  return { coverage, files };
}

beforeEach(() => {
  vi.mocked(exec).mockReset();
  vi.mocked(exec).mockImplementation(async ({ args }) => {
    if (args.at(-1) === "/none.xcresult") {
      throw new Error("No coverage data in result bundle");
    }
    return JSON.stringify(
      args.includes("--report") ? REPORT : { [CALC]: args.at(-1) === "/other.xcresult" ? OTHER_LINES : LINES },
    );
  });
});

describe("RunCoverage", () => {
  it("has each file once, with its lines and functions", async () => {
    const { files } = await report(["/a.xcresult"]);
    expect(files).toMatchObject([
      {
        uri: { fsPath: CALC },
        statementCoverage: { covered: 2, total: 4 },
        declarationCoverage: { covered: 1, total: 2 },
      },
      { uri: { fsPath: TESTS }, statementCoverage: { covered: 9, total: 9 }, declarationCoverage: undefined },
    ]);
    expect(exec).toHaveBeenCalledTimes(1);
  });

  it("knows which files are only in tests", async () => {
    const { files } = await report(["/a.xcresult"], ({ isInTests }) => !isInTests);
    expect(files.map(({ uri }) => uri.fsPath)).toEqual([CALC]);
  });

  it("shows the lines, the parts of them and the functions that ran", async () => {
    const { files } = await report(["/a.xcresult"]);
    expect(await loadCoverageDetails(files[0])).toEqual([
      { name: "plus(_:_:)", executed: 2, location: { line: 2, character: 0 } },
      { name: "neverCalled(_:)", executed: 0, location: { line: 11, character: 0 } },
      { executed: 2, location: { line: 2, character: 0 }, branches: [] },
      {
        executed: 1,
        location: { line: 7, character: 0 },
        branches: [{ executed: 0, location: range(7, 24, 25), label: undefined }],
      },
      { executed: 0, location: { line: 11, character: 0 }, branches: [] },
      {
        executed: 0,
        location: { line: 17, character: 0 },
        branches: [{ executed: 0, location: range(17, 13, 2 ** 31 - 1), label: undefined }],
      },
    ]);
  });

  it("adds up what several calls ran", async () => {
    const { files } = await report(["/a.xcresult", "/other.xcresult"]);
    expect(files[0].statementCoverage).toEqual({ covered: 3, total: 4 });
    const details = await loadCoverageDetails(files[0]);
    expect(details.slice(2).map(({ executed }) => executed)).toEqual([3, 2, 3, 0]);
    // The other call ran all of the line
    expect((details[3] as vscode.StatementCoverage).branches[0].executed).toBe(1);
  });

  it("says when nothing was measured", async () => {
    expect((await report(["/none.xcresult"])).coverage.isEmpty).toBe(true);
    expect((await report(["/a.xcresult"])).coverage.isEmpty).toBe(false);
    // Nothing ran, and the run says why
    expect((await report([])).coverage.isEmpty).toBe(false);
  });
});
