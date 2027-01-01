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

/** A method of a test class. */
export type ClassTestMethod = TestMethod & {
  /** The class it is declared in, when that is another one the class inherits from. */
  inheritedFrom: string | undefined;
};

export type TestClass = TestMethod & {
  methods: ClassTestMethod[];
  /** The types it is nested in, outermost first. */
  enclosingTypes: sweetpadLib.SwiftEnclosingType[];
};

/** A function Swift Testing runs. Its name has the argument labels, as in `adds(_:to:)`. */
export type SwiftTest = TestMethod & { displayName: string | undefined };

/** A type with Swift Testing tests in it, or in the types nested in it. */
export type SwiftSuite = {
  name: string;
  displayName: string | undefined;
  path: string;
  /** Where its keyword is, as in `TestMethod`. Undefined when the type is declared outside the files that were read. */
  position: { line: number; character: number } | undefined;
  suites: SwiftSuite[];
  tests: SwiftTest[];
};

/** Everything there is to run. */
export type Tests = {
  classes: TestClass[];
  /** The outermost ones. */
  suites: SwiftSuite[];
  /** The tests outside any suite. */
  tests: SwiftTest[];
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
 * in `files`, with the test methods in its body and in its extensions, then those it inherits.
 */
export function findTestClasses(files: sweetpadLib.SwiftFile[], baseClasses: Set<string>): TestClass[] {
  const declarations = files.flatMap(({ path, declarations: { types } }) =>
    types.map((declaration) => ({ path, declaration })),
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

  const superclasses = new Map<string, string>();
  const methodsByClass = new Map<string, Map<string, TestMethod>>();
  for (const { path, declaration } of declarations) {
    const { name: className, superclass, testMethods } = declaration;
    if (superclass !== undefined && !superclasses.has(className)) {
      superclasses.set(className, superclass);
    }
    const methods = methodsByClass.get(className) ?? new Map<string, TestMethod>();
    methodsByClass.set(className, methods);
    for (const { name, line, character } of testMethods) {
      // Branches of an `#if` can declare the same method
      if (!methods.has(name)) {
        methods.set(name, { name, path, line, character });
      }
    }
  }

  /** The methods of a class and of those it inherits from, nearest first. An override hides what it overrides. */
  const getMethods = (className: string): ClassTestMethod[] => {
    const methods = new Map<string, ClassTestMethod>();
    const visited = new Set<string>();
    let current: string | undefined = className;
    // Code that is being edited can have a class inherit from itself
    while (current !== undefined && !visited.has(current)) {
      visited.add(current);
      for (const [name, method] of methodsByClass.get(current) ?? []) {
        if (!methods.has(name)) {
          methods.set(name, { ...method, inheritedFrom: current === className ? undefined : current });
        }
      }
      current = superclasses.get(current);
    }
    return [...methods.values()];
  };

  const classes = new Map<string, TestClass>();
  for (const { path, declaration } of declarations) {
    const { name, superclass, enclosingTypes, line, character } = declaration;
    if (superclass !== undefined && known.has(superclass) && !classes.has(name)) {
      classes.set(name, { name, path, line, character, methods: getMethods(name), enclosingTypes });
    }
  }
  return [...classes.values()];
}

/**
 * Find the Swift Testing functions in `files`, and the suites around them. Any type with a test in it is a
 * suite, with the `@Suite` attribute or without.
 */
export function findSwiftTests(files: sweetpadLib.SwiftFile[]): Pick<Tests, "suites" | "tests"> {
  const declared = new Map<string, { path: string; suite: sweetpadLib.SwiftSuite }>();
  for (const { path, declarations } of files) {
    for (const suite of declarations.suites) {
      const key = suite.path.join("/");
      if (!declared.has(key)) {
        declared.set(key, { path, suite });
      }
    }
  }

  const root: Pick<Tests, "suites" | "tests"> = { suites: [], tests: [] };
  for (const { path, declarations } of files) {
    for (const { suite: suitePath, name, displayName, line, character } of declarations.testFunctions) {
      let parent = root;
      for (const [i, suiteName] of suitePath.entries()) {
        let suite = parent.suites.find((sibling) => sibling.name === suiteName);
        if (!suite) {
          const found = declared.get(suitePath.slice(0, i + 1).join("/"));
          suite = {
            name: suiteName,
            displayName: found?.suite.displayName,
            path: found?.path ?? path,
            position: found && { line: found.suite.line, character: found.suite.character },
            suites: [],
            tests: [],
          };
          parent.suites.push(suite);
        }
        parent = suite;
      }
      // Branches of an `#if` can declare the same function. Overloads that differ only in types have one name too.
      if (!parent.tests.some((test) => test.name === name)) {
        parent.tests.push({ name, displayName, path, line, character });
      }
    }
  }
  return root;
}

function findTests(files: sweetpadLib.SwiftFile[]): Tests {
  return { classes: findTestClasses(files, getTestBaseClasses()), ...findSwiftTests(files) };
}

/**
 * Find the tests of one file on its own.
 */
export function findTestsInFile(path: string, text: string): Tests {
  // Parsing takes longer than this check, and every open Swift file goes through here on each edit
  if (!/test/i.test(text)) {
    return { classes: [], suites: [], tests: [] };
  }
  return findTests([{ path, declarations: sweetpadLib.swiftDeclarations(text) }]);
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
    this.files.set(path, { path, declarations: sweetpadLib.swiftDeclarations(text) });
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
   * The tests of `target`. A class is found through a base class or an extension in any of its files.
   */
  getTests(target: sweetpadLib.TestTarget): Tests {
    const files = target.swiftFiles.flatMap((path) => this.files.get(path) ?? []);
    return findTests(files);
  }
}
