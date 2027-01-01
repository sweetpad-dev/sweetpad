import * as sweetpadLib from "@sweetpad/native";
import { describe, expect, it } from "vitest";

import { type SwiftSuite, type TestClass, findSwiftTests, findTestClasses } from "./test-index";

const DEFAULT_BASES = new Set(["XCTestCase"]);

/** What the parser would find in a file: each class or extension, with its superclass and its test methods. */
function file(
  path: string,
  declarations: { name: string; superclass?: string; methods?: string[] }[],
): sweetpadLib.SwiftFile {
  return {
    path,
    declarations: {
      types: declarations.map(({ name, superclass, methods }, line) => ({
        name,
        superclass,
        isExtension: superclass === undefined,
        enclosingTypes: [],
        line,
        character: 0,
        testMethods: (methods ?? []).map((method, i) => ({ name: method, line: line, character: i + 1 })),
      })),
      suites: [],
      testFunctions: [],
    },
  };
}

/** Each class with its methods, and the file each comes from. */
function list(classes: TestClass[]): Record<string, string[]> {
  return Object.fromEntries(
    classes.map((testClass) => [
      `${testClass.name} ${testClass.path}`,
      testClass.methods.map(({ name, path, inheritedFrom }) =>
        [name, path, ...(inheritedFrom === undefined ? [] : [`from ${inheritedFrom}`])].join(" "),
      ),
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

  it("adds the methods a class inherits, less those it overrides", () => {
    const files = [
      file("Foo.swift", [{ name: "FooTests", superclass: "Middle", methods: ["testFoo", "testSetUp"] }]),
      file("Middle.swift", [{ name: "Middle", superclass: "Base", methods: ["testMiddle"] }]),
      file("Base.swift", [{ name: "Base", superclass: "XCTestCase", methods: ["testSetUp"] }]),
      file("Base+More.swift", [{ name: "Base", methods: ["testMore"] }]),
    ];
    expect(list(findTestClasses(files, DEFAULT_BASES))).toEqual({
      "FooTests Foo.swift": [
        "testFoo Foo.swift",
        "testSetUp Foo.swift",
        "testMiddle Middle.swift from Middle",
        "testMore Base+More.swift from Base",
      ],
      "Middle Middle.swift": [
        "testMiddle Middle.swift",
        "testSetUp Base.swift from Base",
        "testMore Base+More.swift from Base",
      ],
      "Base Base.swift": ["testSetUp Base.swift", "testMore Base+More.swift"],
    });
  });

  it("gets by with a class that inherits from itself", () => {
    const files = [
      file("Foo.swift", [
        { name: "A", superclass: "B", methods: ["testA"] },
        { name: "B", superclass: "A", methods: ["testB"] },
      ]),
    ];
    expect(list(findTestClasses(files, new Set(["A"])))).toEqual({
      "A Foo.swift": ["testA Foo.swift", "testB Foo.swift from B"],
      "B Foo.swift": ["testB Foo.swift", "testA Foo.swift from A"],
    });
  });

  it("lists a method declared in two branches of an #if once", () => {
    const files = [file("Foo.swift", [{ name: "FooTests", superclass: "XCTestCase", methods: ["testA", "testA"] }])];
    expect(list(findTestClasses(files, DEFAULT_BASES))).toEqual({ "FooTests Foo.swift": ["testA Foo.swift"] });
  });
});

/** What the parser would find in a file: suites and tests by their path (`Outer/Inner/test()`). */
function swiftTestingFile(path: string, suites: string[], tests: string[]): sweetpadLib.SwiftFile {
  return {
    path,
    declarations: {
      types: [],
      suites: suites.map((suite, line) => ({ path: suite.split("/"), line, character: 0 })),
      testFunctions: tests.map((test, line) => {
        const suite = test.split("/");
        const name = suite.pop() ?? "";
        return { suite, name, line, character: 2 };
      }),
    },
  };
}

type Outline = { [name: string]: Outline | string };

/** Each suite with what is in it, and each test with its display name. */
function outline(parent: Pick<SwiftSuite, "suites" | "tests">): Outline {
  return Object.fromEntries([
    ...parent.suites.map((suite) => [suite.displayName ?? suite.name, outline(suite)] as const),
    ...parent.tests.map((test) => [test.name, test.displayName ?? ""] as const),
  ]);
}

describe("findSwiftTests", () => {
  it("puts tests in their suites, and leaves out types without tests", () => {
    const files = [
      swiftTestingFile("A.swift", ["Outer", "Outer/Inner", "Helper"], ["free()", "Outer/Inner/nested()"]),
      swiftTestingFile("B.swift", [], ["Outer/Inner/more()", "Outer/Inner/nested()"]),
    ];
    const tests = findSwiftTests(files);
    expect(outline(tests)).toEqual({ "free()": "", Outer: { Inner: { "nested()": "", "more()": "" } } });
    const [inner] = tests.suites[0].suites;
    expect(inner).toMatchObject({ path: "A.swift", position: { line: 1, character: 0 } });
    expect(inner.tests[1].path).toBe("B.swift");
  });

  it("keeps tests in an extension of a type from elsewhere", () => {
    const { suites } = findSwiftTests([swiftTestingFile("A.swift", [], ["Model/works()"])]);
    expect(suites).toMatchObject([
      { name: "Model", path: "A.swift", position: undefined, tests: [{ name: "works()" }] },
    ]);
  });
});

/** The test classes in a file with the text `src`. */
function parse(src: string, bases: Set<string> = DEFAULT_BASES): TestClass[] {
  const declarations = sweetpadLib.swiftDeclarations(src);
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

describe.runIf(process.platform === "darwin")("findSwiftTests in parsed files", () => {
  function parseTests(src: string) {
    return findSwiftTests([{ path: "/repo/Tests.swift", declarations: sweetpadLib.swiftDeclarations(src) }]);
  }

  it("finds functions with the attribute, in any kind of type or in none", () => {
    const src = [
      "@Test func free() {}",
      "@Testing.Test @MainActor private func qualified() async throws {}",
      "func helper() { @Test func local() {} }",
      "struct S { @Test func a() {}\n func helper() {} }",
      "final class C { @Test func b() {} }",
      "actor A { @Test func c() {} }",
      "enum E { @Test static func d() {} }",
      "struct Empty {}",
    ];
    expect(outline(parseTests(src.join("\n")))).toEqual({
      "free()": "",
      "qualified()": "",
      S: { "a()": "" },
      C: { "b()": "" },
      A: { "c()": "" },
      E: { "d()": "" },
    });
  });

  it("names a test with its argument labels", () => {
    const src = [
      "@Test(arguments: [1]) func one(value: Int) {}",
      "@Test(arguments: [1], [2]) func two(_ a: Int, with b: Int) {}",
    ];
    expect(Object.keys(outline(parseTests(src.join("\n"))))).toEqual(["one(value:)", "two(_:with:)"]);
  });

  it("keeps the backticks of a raw identifier, and not those of a keyword", () => {
    const src = [
      "@Test func `default`() {}",
      "struct `raw suite` { @Test(arguments: [1]) func `1 digit`(`in`: Int, `the value` b: Int) {} }",
    ];
    expect(outline(parseTests(src.join("\n")))).toEqual({
      "default()": "",
      "`raw suite`": { "`1 digit`(in:`the value`:)": "" },
    });
  });

  it("reads display names", () => {
    const src = [
      '@Suite("My \\"suite\\"", .serialized) struct S {',
      '  @Test("Adds numbers", .disabled()) func a() {}',
      "  @Test(.tags(.fast)) func b() {}",
      "}",
    ];
    expect(outline(parseTests(src.join("\n")))).toEqual({
      'My "suite"': { "a()": "Adds numbers", "b()": "" },
    });
  });

  it("follows extensions and nested types", () => {
    const src = [
      "enum Outer { struct Inner { @Test func a() {} } }",
      "extension Outer.Inner { @Test func b() {} }",
      "extension Outer { struct Other { @Test func c() {} } }",
      "#if DEBUG\n@Test func d() {}\n#else\n@Test func d() {}\n#endif",
    ];
    expect(outline(parseTests(src.join("\n")))).toEqual({
      Outer: { Inner: { "a()": "", "b()": "" }, Other: { "c()": "" } },
      "d()": "",
    });
  });

  it("drops the module from the type an extension names", () => {
    const src = [
      "@testable import Kit",
      "extension Kit.Model { @Test func a() {} }",
      "extension Outer.Inner { @Test func b() {} }",
      "extension Kit { @Test func c() {} }",
    ];
    expect(outline(parseTests(src.join("\n")))).toEqual({
      Model: { "a()": "" },
      Outer: { Inner: { "b()": "" } },
      Kit: { "c()": "" },
    });
  });

  it("reports where a suite and its tests are", () => {
    const { suites } = parseTests('@Suite\nfinal class S {\n  @Test("é") func a() {}\n}');
    expect(suites[0].position).toEqual({ line: 1, character: 6 });
    expect(suites[0].tests[0]).toMatchObject({ line: 2, character: 13 });
  });
});
