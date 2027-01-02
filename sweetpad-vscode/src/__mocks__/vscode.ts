export const window = {
  showInformationMessage: vi.fn(),
  showWarningMessage: vi.fn(),
  showErrorMessage: vi.fn(),
  createOutputChannel: vi.fn(() => ({
    appendLine: vi.fn(),
    show: vi.fn(),
    clear: vi.fn(),
  })),
};

export const commands = {
  registerCommand: vi.fn(),
  executeCommand: vi.fn(),
};

export const extensions = {
  getExtension: vi.fn(),
};

export const tasks = {
  fetchTasks: vi.fn(async () => []),
  taskExecutions: [],
};

export const workspace = {
  getConfiguration: vi.fn(() => ({
    get: vi.fn(),
    inspect: vi.fn(),
  })),
  onDidChangeConfiguration: vi.fn(() => ({
    dispose: vi.fn(),
  })),
  onDidChangeWorkspaceFolders: vi.fn(() => ({
    dispose: vi.fn(),
  })),
  // Mirrors the real API, which looks the URI up in a prefix tree over the folder URIs: when
  // folders nest ("/repo" and "/repo/ios"), the innermost containing folder wins regardless of the
  // order they were added, and path comparison ignores case as the macOS file system provider does.
  getWorkspaceFolder: vi.fn((uri: { fsPath: string }) => {
    const folders = (workspace as { workspaceFolders?: { uri: { fsPath: string } }[] }).workspaceFolders;
    const target = uri.fsPath.toLowerCase();
    let match: { uri: { fsPath: string } } | undefined;
    for (const folder of folders ?? []) {
      const root = folder.uri.fsPath.toLowerCase();
      if (target !== root && !target.startsWith(`${root}/`)) {
        continue;
      }
      if (match === undefined || folder.uri.fsPath.length > match.uri.fsPath.length) {
        match = folder;
      }
    }
    return match;
  }),
};

export const Uri = {
  file: vi.fn((fsPath: string) => ({ fsPath })),
  parse: vi.fn((value: string) => ({ toString: () => value })),
};

export const debug = {
  registerDebugConfigurationProvider: vi.fn(() => ({ dispose: vi.fn() })),
  registerDebugAdapterDescriptorFactory: vi.fn(() => ({ dispose: vi.fn() })),
  registerDebugAdapterTrackerFactory: vi.fn(() => ({ dispose: vi.fn() })),
  onDidTerminateDebugSession: vi.fn(() => ({ dispose: vi.fn() })),
  startDebugging: vi.fn(),
  stopDebugging: vi.fn(),
};

export class DebugAdapterExecutable {
  constructor(
    public readonly command: string,
    public readonly args?: string[],
    public readonly options?: { cwd?: string; env?: { [key: string]: string } },
  ) {}
}

export const DebugConfigurationProviderTriggerKind = {
  Initial: 1,
  Dynamic: 2,
};

export class Position {
  constructor(
    public readonly line: number,
    public readonly character: number,
  ) {}
}

export class Range {
  readonly start: Position;
  readonly end: Position;

  constructor(...args: [start: Position, end: Position] | [number, number, number, number]) {
    if (args.length === 2) {
      [this.start, this.end] = args;
    } else {
      this.start = new Position(args[0], args[1]);
      this.end = new Position(args[2], args[3]);
    }
  }
}

export class Location {
  constructor(
    public readonly uri: { fsPath: string },
    public readonly range: Range | Position,
  ) {}
}

export class TestCoverageCount {
  constructor(
    public covered: number,
    public total: number,
  ) {}
}

export class FileCoverage {
  constructor(
    public readonly uri: { fsPath: string },
    public statementCoverage: TestCoverageCount,
    public branchCoverage?: TestCoverageCount,
    public declarationCoverage?: TestCoverageCount,
  ) {}
}

export class BranchCoverage {
  constructor(
    public executed: number | boolean,
    public location?: Position | Range,
    public label?: string,
  ) {}
}

export class StatementCoverage {
  constructor(
    public executed: number | boolean,
    public location: Position | Range,
    public branches: BranchCoverage[] = [],
  ) {}
}

export class DeclarationCoverage {
  constructor(
    public name: string,
    public executed: number | boolean,
    public location: Position | Range,
  ) {}
}

export class TestMessage {
  location?: Location;

  constructor(public readonly message: string) {}
}

export class TestRunRequest {
  constructor(
    public readonly include?: readonly TestItem[],
    public readonly exclude?: readonly TestItem[],
    public readonly profile?: unknown,
  ) {}
}

class TestItemCollection {
  private items = new Map<string, TestItem>();

  constructor(private readonly owner?: TestItem) {}

  get size() {
    return this.items.size;
  }

  get(id: string) {
    return this.items.get(id);
  }

  add(item: TestItem) {
    this.delete(item.id);
    item.parent = this.owner;
    this.items.set(item.id, item);
  }

  delete(id: string) {
    const item = this.items.get(id);
    if (item) {
      item.parent = undefined;
      this.items.delete(id);
    }
  }

  replace(items: readonly TestItem[]) {
    for (const id of this.items.keys()) {
      this.delete(id);
    }
    for (const item of items) {
      this.add(item);
    }
  }

  [Symbol.iterator]() {
    return this.items[Symbol.iterator]();
  }
}

class TestItem {
  readonly children = new TestItemCollection(this);
  parent: TestItem | undefined;
  range: Range | undefined;
  description: string | undefined;

  constructor(
    readonly id: string,
    public label: string,
    readonly uri?: { fsPath: string },
  ) {}
}

export const tests = {
  createTestController: vi.fn(() => ({
    items: new TestItemCollection(),
    createTestItem: (id: string, label: string, uri?: { fsPath: string }) => new TestItem(id, label, uri),
    createRunProfile: vi.fn(() => ({})),
    createTestRun: vi.fn(),
    dispose: vi.fn(),
  })),
};

export const TestRunProfileKind = {
  Run: 1,
  Debug: 2,
  Coverage: 3,
};

// Modules under test reach for vscode both as `import * as vscode` and as a default import;
// the real extension host module satisfies both.
export default {
  window,
  commands,
  extensions,
  tasks,
  workspace,
  debug,
  DebugAdapterExecutable,
  DebugConfigurationProviderTriggerKind,
  tests,
  TestRunProfileKind,
  Position,
  Range,
  Location,
  TestCoverageCount,
  FileCoverage,
  BranchCoverage,
  StatementCoverage,
  DeclarationCoverage,
  TestMessage,
  TestRunRequest,
  Uri,
};

export const ConfigurationTarget = {
  Global: 1,
  Workspace: 2,
  WorkspaceFolder: 3,
};
