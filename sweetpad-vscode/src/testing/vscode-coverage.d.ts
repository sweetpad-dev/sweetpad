/**
 * The part of VS Code's API for code coverage that SweetPad uses. It came with VS Code 1.88, which is newer than the
 * oldest one that SweetPad supports, so all of it can be missing.
 */
declare module "vscode" {
  export class TestCoverageCount {
    constructor(covered: number, total: number);
    covered: number;
    total: number;
  }

  export interface FileCoverage {
    readonly uri: Uri;
    statementCoverage: TestCoverageCount;
    declarationCoverage?: TestCoverageCount;
  }

  /** Undefined before VS Code 1.88. The rest of the API is there when this is. */
  export const FileCoverage:
    | (new (
        uri: Uri,
        statementCoverage: TestCoverageCount,
        branchCoverage?: TestCoverageCount,
        declarationCoverage?: TestCoverageCount,
      ) => FileCoverage)
    | undefined;

  export class BranchCoverage {
    constructor(executed: number | boolean, location?: Position | Range, label?: string);
    executed: number | boolean;
    location?: Position | Range;
    label?: string;
  }

  export class StatementCoverage {
    constructor(executed: number | boolean, location: Position | Range, branches?: BranchCoverage[]);
    executed: number | boolean;
    location: Position | Range;
    branches: BranchCoverage[];
  }

  export class DeclarationCoverage {
    constructor(name: string, executed: number | boolean, location: Position | Range);
    name: string;
    executed: number | boolean;
    location: Position | Range;
  }

  export type FileCoverageDetail = StatementCoverage | DeclarationCoverage;

  export interface TestRun {
    addCoverage(fileCoverage: FileCoverage): void;
  }

  export interface TestRunProfile {
    loadDetailedCoverage?: (
      testRun: TestRun,
      fileCoverage: FileCoverage,
      token: CancellationToken,
    ) => Thenable<FileCoverageDetail[]>;
  }
}
