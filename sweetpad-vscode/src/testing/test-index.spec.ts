import * as sweetpadLib from "@sweetpad/native";
import { describe, expect, it } from "vitest";

import { type TestClass, findTestClasses } from "./test-index";

const DEFAULT_BASES = new Set(["XCTestCase"]);

/** What the parser would find in a file: each class or extension, with its superclass and its test methods. */
function file(
  path: string,
  declarations: { name: string; superclass?: string; methods?: string[] }[],
): sweetpadLib.SwiftFile {
  return {
    path,
    declarations: declarations.map(({ name, superclass, methods }, line) => ({
      name,
      superclass,
      isExtension: superclass === undefined,
      enclosingTypes: [],
      line,
      character: 0,
      testMethods: (methods ?? []).map((method, i) => ({ name: method, line: line, character: i + 1 })),
    })),
  };
}

/** Each class with its methods, and the file each comes from. */
function list(classes: TestClass[]): Record<string, string[]> {
  return Object.fromEntries(
    classes.map((testClass) => [
      `${testClass.name} ${testClass.path}`,
      testClass.methods.map((method) => `${method.name} ${method.path}`),
    ]),
  );
}

describe("findTestClasses", () => {
  it("follows base classes across files", () => {
    const files = [
      file("Foo.swift", [{ name: "FooTests", superclass: "Base", methods: ["testFoo"] }]),
      file("Base.swift", [{ name: "Base", superclass: "XCTestCase" }]),
      file("Model.swift", [{ name: "Model", superclass: "NSObject", methods: ["testNothing"] }]),
    ];
    expect(list(findTestClasses(files, DEFAULT_BASES))).toEqual({
      "FooTests Foo.swift": ["testFoo Foo.swift"],
      "Base Base.swift": [],
    });
  });

  it("adds methods from extensions in other files", () => {
    const files = [
      file("Foo+More.swift", [{ name: "FooTests", methods: ["testB"] }]),
      file("Foo.swift", [{ name: "FooTests", superclass: "XCTestCase", methods: ["testA"] }]),
    ];
    expect(list(findTestClasses(files, DEFAULT_BASES))).toEqual({
      "FooTests Foo.swift": ["testB Foo+More.swift", "testA Foo.swift"],
    });
  });

  it("lists a method declared in two branches of an #if once", () => {
    const files = [file("Foo.swift", [{ name: "FooTests", superclass: "XCTestCase", methods: ["testA", "testA"] }])];
    expect(list(findTestClasses(files, DEFAULT_BASES))).toEqual({ "FooTests Foo.swift": ["testA Foo.swift"] });
  });
});

/** The test classes in a file with the text `src`. */
function parse(src: string, bases: Set<string> = DEFAULT_BASES): TestClass[] {
  const declarations = sweetpadLib.swiftTypeDeclarations(src);
  return findTestClasses([{ path: "/repo/FooTests.swift", declarations }], bases);
}

/** Class names found in `src`, in source order. */
function names(src: string, bases?: Set<string>): string[] {
  return parse(src, bases).map((testClass) => testClass.name);
}

// The Swift parser is only part of the addon on macOS, the one platform the extension ships for.
describe.runIf(process.platform === "darwin")("findTestClasses in parsed files", () => {
  it("finds a class inheriting from XCTestCase directly", () => {
    expect(names("class FooTests: XCTestCase {\n}")).toEqual(["FooTests"]);
  });

  it("finds a class inheriting from a configured base class", () => {
    const src = "class FooTests: BaseTestCase {\n}";
    expect(names(src)).toEqual([]);
    expect(names(src, new Set(["XCTestCase", "BaseTestCase"]))).toEqual(["FooTests"]);
  });

  it("ignores a class inheriting from an unknown type", () => {
    expect(names("class ViewModel: ObservableObject {\n}")).toEqual([]);
  });

  it("finds a class that also conforms to protocols", () => {
    expect(names("final class FooTests: XCTestCase, Sendable {\n}")).toEqual(["FooTests"]);
  });

  it("finds a class whose inheritance clause is wrapped across lines", () => {
    expect(names("class FooTests:\n    XCTestCase\n{\n}")).toEqual(["FooTests"]);
  });

  it("finds a generic test class", () => {
    expect(names("class FooTests<Subject>: XCTestCase {\n}")).toEqual(["FooTests"]);
  });

  it("accepts a module-qualified base class", () => {
    expect(names("class FooTests: XCTest.XCTestCase {\n}")).toEqual(["FooTests"]);
  });

  it("looks past attributes and access modifiers", () => {
    expect(names("@MainActor\npublic final class FooTests: XCTestCase {\n}")).toEqual(["FooTests"]);
  });

  it("does not match a type whose name merely ends in 'class'", () => {
    expect(names("let subclass: XCTestCase\n")).toEqual([]);
  });

  it("finds every test class in a file, leaving other classes out", () => {
    const src = ["class Helper: NSObject {}", "class FooTests: XCTestCase {}", "class BarTests: BaseTestCase {}"].join(
      "\n",
    );
    expect(names(src, new Set(["XCTestCase", "BaseTestCase"]))).toEqual(["FooTests", "BarTests"]);
  });

  it("follows a chain of classes within the file", () => {
    const src = "class FooTests: Middle {}\nclass Middle: Base {}\nclass Base: XCTestCase {}\nclass Other: Thing {}";
    expect(names(src)).toEqual(["FooTests", "Middle", "Base"]);
  });

  it("ignores a commented-out class", () => {
    expect(names("// class FooTests: XCTestCase {}\n/* class BarTests: XCTestCase {} */")).toEqual([]);
  });

  it("finds a class nested in other types", () => {
    const src =
      "enum Suite {\n  struct Part {\n    final class FooTests: XCTestCase {}\n  }\n}\nclass B: XCTestCase {}";
    expect(parse(src).map(({ name, enclosingTypes }) => ({ name, enclosingTypes }))).toEqual([
      {
        name: "FooTests",
        enclosingTypes: [
          { kind: "enum", name: "Suite" },
          { kind: "struct", name: "Part" },
        ],
      },
      { name: "B", enclosingTypes: [] },
    ]);
  });

  it("keeps reading past code that doesn't parse yet", () => {
    expect(names("class FooTests: XCTestCase {\n  func testA() { let x = }\n}\nclass BarTests: XCTestCase {")).toEqual([
      "FooTests",
      "BarTests",
    ]);
  });

  it("reports where the class and its methods are, in UTF-16 columns", () => {
    const src = '// 😀 é\r\nfinal class FooTests: XCTestCase {\r\n  let a = "😀"; func testA() {}\r\n}';
    expect(parse(src)).toEqual([
      {
        name: "FooTests",
        path: "/repo/FooTests.swift",
        line: 1,
        character: 6,
        methods: [{ name: "testA", path: "/repo/FooTests.swift", line: 2, character: 16 }],
        enclosingTypes: [],
      },
    ]);
  });

  /** Names of the methods found in a test class with the given body. */
  function methods(body: string, rest = ""): string[] {
    const [testClass] = parse(`class FooTests: XCTestCase {\n${body}\n}\n${rest}`);
    return testClass.methods.map((method) => method.name);
  }

  it("is not thrown off by braces and quotes in comments and strings", () => {
    const body = [
      "// doesn't } work",
      '/* } /* " */ } */',
      'let a = #"\\" }"#',
      'let b = "\\(f("}")) }"',
      "func testA() {}",
    ];
    expect(methods(body.join("\n"))).toEqual(["testA"]);
  });

  it("lists only the methods XCTest runs", () => {
    const body = [
      "func testA() async throws { func testInner() {} }",
      "func testB() -> Void {}",
      "// func testCommented() {}",
      "func testWithArgument(_ value: Int) {}",
      "func testResult() -> Int { 1 }",
      "static func testStatic() {}",
      "private func testPrivate() {}",
      "func helper() {}",
    ];
    expect(methods(body.join("\n"))).toEqual(["testA", "testB"]);
  });

  it("lists methods in every #if branch", () => {
    expect(methods("#if DEBUG\nfunc testA() {}\n#else\nfunc testB() {}\n#endif")).toEqual(["testA", "testB"]);
  });

  it("adds methods from the class's extensions in the file", () => {
    expect(methods("func testA() {}", "extension FooTests {\n  func testB() {}\n}")).toEqual(["testA", "testB"]);
  });
});
