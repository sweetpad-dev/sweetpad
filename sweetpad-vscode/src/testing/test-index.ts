import * as sweetpadLib from "@sweetpad/native";

import { getTestTargets } from "../common/cli/scripts.js";
import { getWorkspaceConfig } from "../common/config.js";

export type TestMethod = {
  name: string;
  path: string;
  /** Where its keyword is: a zero-based line, and a column in UTF-16 units. */
  line: number;
  character: number;
};

export type TestClass = TestMethod & {
  methods: TestMethod[];
  /** The types it is nested in, outermost first. */
  enclosingTypes: sweetpadLib.SwiftEnclosingType[];
};

/**
 * Class names whose subclasses hold XCTest test methods. `XCTestCase` is always
 * recognized; `sweetpad.testing.baseClasses` adds project-specific ones, which
 * is the only way to reach a base class declared outside the test target: in
 * a test-support package, a pod or a binary framework.
 */
function getTestBaseClasses(): Set<string> {
  return new Set(["XCTestCase", ...(getWorkspaceConfig("testing.baseClasses") ?? [])]);
}

/**
 * Find every class in `files` that inherits from one of `baseClasses`, directly or through other classes
 * in `files`, with the test methods in its body and in its extensions.
 */
export function findTestClasses(files: sweetpadLib.SwiftFile[], baseClasses: Set<string>): TestClass[] {
  const declarations = files.flatMap(({ path, declarations: inFile }) =>
    inFile.map((declaration) => ({ path, declaration })),
  );

  const known = new Set(baseClasses);
  let previousSize: number;
  do {
    previousSize = known.size;
    for (const { declaration } of declarations) {
      const { name, superclass } = declaration;
      if (superclass !== undefined && known.has(superclass)) {
        known.add(name);
      }
    }
  } while (known.size > previousSize);

  const classes = new Map<string, TestClass>();
  for (const { path, declaration } of declarations) {
    const { name, superclass, enclosingTypes, line, character } = declaration;
    if (superclass !== undefined && known.has(superclass) && !classes.has(name)) {
      classes.set(name, { name, path, line, character, methods: [], enclosingTypes });
    }
  }
  for (const { path, declaration } of declarations) {
    const methods = classes.get(declaration.name)?.methods;
    for (const { name, line, character } of declaration.testMethods) {
      // Branches of an `#if` can declare the same method
      if (methods && !methods.some((method) => method.name === name)) {
        methods.push({ name, path, line, character });
      }
    }
  }
  return [...classes.values()];
}

/**
 * Find the test classes of one file on its own.
 */
export function findTestClassesInFile(path: string, text: string): TestClass[] {
  // Parsing takes longer than this check, and every open Swift file goes through here on each edit
  if (!/test/i.test(text)) {
    return [];
  }
  return findTestClasses([{ path, declarations: sweetpadLib.swiftTypeDeclarations(text) }], getTestBaseClasses());
}

/**
 * What the test targets of a project declare. Holds no more than the files say: the editor's side of it,
 * which files changed and when to read them again, is the testing manager's.
 */
export class TestIndex {
  /** The project read last, whether or not that worked. */
  xcworkspace: string | undefined;
  private targets: sweetpadLib.TestTarget[] = [];
  /** The targets each file is compiled into. */
  private targetsByFile = new Map<string, sweetpadLib.TestTarget[]>();
  private files = new Map<string, sweetpadLib.SwiftFile>();

  /**
   * Read the test targets of `xcworkspace` again, and the files that are new to them. Pass `force` to read
   * the files already known too. Keeps what it has when the project can't be read, as it often can't halfway
   * through an edit of its manifest.
   */
  async load(options: { xcworkspace: string | undefined; force: boolean }): Promise<void> {
    if (options.xcworkspace !== this.xcworkspace) {
      this.setTargets([]);
      this.xcworkspace = options.xcworkspace;
    }
    if (options.xcworkspace === undefined) {
      return;
    }

    const targets = await getTestTargets({ xcworkspace: options.xcworkspace });
    const paths = [...new Set(targets.flatMap((target) => target.swiftFiles))];
    const files = await sweetpadLib.swiftFileDeclarations(
      options.force ? paths : paths.filter((path) => !this.files.has(path)),
    );
    for (const file of files) {
      this.files.set(file.path, file);
    }
    this.setTargets(targets);
  }

  private setTargets(targets: sweetpadLib.TestTarget[]): void {
    this.targets = targets;
    this.targetsByFile.clear();
    for (const target of targets) {
      for (const path of target.swiftFiles) {
        const owners = this.targetsByFile.get(path);
        if (owners) {
          owners.push(target);
        } else {
          this.targetsByFile.set(path, [target]);
        }
      }
    }
    for (const path of this.files.keys()) {
      if (!this.targetsByFile.has(path)) {
        this.files.delete(path);
      }
    }
  }

  getTargets(): sweetpadLib.TestTarget[] {
    return this.targets;
  }

  /**
   * The targets the file at `path` is compiled into, none when it isn't part of a test target
   */
  getTargetsOfFile(path: string): sweetpadLib.TestTarget[] {
    return this.targetsByFile.get(path) ?? [];
  }

  /**
   * Take what the file at `path` declares from `text`
   */
  updateFile(path: string, text: string): void {
    this.files.set(path, { path, declarations: sweetpadLib.swiftTypeDeclarations(text) });
  }

  /**
   * Read `paths` off disk again
   */
  async reloadFiles(paths: string[]): Promise<void> {
    const files = await sweetpadLib.swiftFileDeclarations(paths);
    for (const path of paths) {
      this.files.delete(path);
    }
    for (const file of files) {
      this.files.set(file.path, file);
    }
  }

  /**
   * The test classes of `target`. A class is found through a base class or an extension in any of its files.
   */
  getTestClasses(target: sweetpadLib.TestTarget): TestClass[] {
    const files = target.swiftFiles.flatMap((path) => this.files.get(path) ?? []);
    return findTestClasses(files, getTestBaseClasses());
  }
}
