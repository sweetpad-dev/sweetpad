import { describe, expect, it } from "vitest";

import { type BundleTest, ResultBundlePath, parseResultBundle } from "./result-bundle";

function failure(name: string) {
  return { name, nodeType: "Failure Message", sourceLocation: { filePath: "/repo/Tests.swift", lineNumber: 8 } };
}

function testCase(name: string, state: string, url?: string) {
  return { name, nodeType: "Test Case", nodeIdentifier: name, nodeIdentifierURL: url, result: state };
}

function result(id: string, state: BundleTest["result"]): BundleTest {
  const [target, ...path] = id.split("/");
  return {
    target,
    identifier: path.join("/"),
    result: state,
    duration: undefined,
    failures: [],
    arguments: [],
    framework: "Swift Testing",
  };
}

describe("parseResultBundle", () => {
  it("reads XCTest and Swift Testing tests", () => {
    // As Xcode 27 writes it, with fewer tests
    const url = "test://com.apple.xcode/App/AppTests";
    const json = JSON.stringify({
      testNodes: [
        {
          name: "App",
          nodeType: "Test Plan",
          children: [
            {
              name: "AppTests",
              nodeType: "Unit test bundle",
              nodeIdentifierURL: url,
              children: [
                {
                  name: "free()",
                  nodeType: "Test Case",
                  nodeIdentifier: "free()",
                  nodeIdentifierURL: `${url}/free()`,
                  result: "Passed",
                },
                {
                  name: "FooTests",
                  nodeType: "Test Suite",
                  children: [
                    {
                      name: "testA()",
                      nodeType: "Test Case",
                      nodeIdentifier: "FooTests/testA()",
                      nodeIdentifierURL: `${url}/FooTests/testA`,
                      result: "Failed",
                      durationInSeconds: 0.25,
                      children: [failure("XCTAssertTrue failed")],
                    },
                  ],
                },
                {
                  name: "Greeting",
                  nodeType: "Test Suite",
                  children: [
                    {
                      name: "A display name",
                      nodeType: "Test Case",
                      nodeIdentifier: "Greeting/named()",
                      nodeIdentifierURL: `${url}/Greeting/named()`,
                      result: "Failed",
                      children: [failure("Expectation failed: Bool(false)\nfalse → ()")],
                    },
                    {
                      name: "param(n:)",
                      nodeType: "Test Case",
                      nodeIdentifier: "Greeting/param(n:)",
                      nodeIdentifierURL: `${url}/Greeting/param(n:)`,
                      result: "Failed",
                      children: [
                        { name: "1", nodeType: "Arguments", result: "Passed" },
                        {
                          name: "2",
                          nodeType: "Arguments",
                          result: "Failed",
                          // Without the location of its own
                          children: [{ name: "Tests.swift:8: n == 1\nn → 2", nodeType: "Failure Message" }],
                        },
                      ],
                    },
                  ],
                },
              ],
            },
          ],
        },
      ],
    });
    const location = { file: "/repo/Tests.swift", line: 7 };
    expect(parseResultBundle(json)).toEqual([
      result("AppTests/free()", "passed"),
      {
        ...result("AppTests/FooTests/testA()", "failed"),
        duration: 250,
        failures: [{ text: "XCTAssertTrue failed", location }],
        framework: "XCTest",
      },
      {
        ...result("AppTests/Greeting/named()", "failed"),
        failures: [{ text: "Expectation failed: Bool(false)\nfalse → ()", location }],
      },
      {
        ...result("AppTests/Greeting/param(n:)", "failed"),
        arguments: [
          { id: "1", name: "1", urls: [], result: "passed", duration: undefined, failures: [] },
          {
            id: "2",
            name: "2",
            urls: [],
            result: "failed",
            duration: undefined,
            failures: [{ text: "2: n == 1\nn → 2", location: { file: "Tests.swift", line: 7 } }],
          },
        ],
      },
    ]);
  });

  it("reads how to run a test with one argument", () => {
    // As Xcode 27.3 writes it, with shorter hashes. The second argument is there twice.
    const url = "test://com.apple.xcode/App/AppTests/twice(n:)";
    const repetition = (name: string, query: string) => ({
      name,
      nodeType: "Repetition",
      nodeIdentifierURL: `${url}?args=${query}`,
      result: "Passed",
    });
    const test = {
      ...testCase("twice(n:)", "Failed", url),
      children: [
        {
          name: "1",
          nodeType: "Arguments",
          nodeIdentifierURL: `${url}?args=6b86`,
          result: "Passed",
          durationInSeconds: 0.5,
        },
        {
          name: "2",
          nodeType: "Arguments",
          result: "Passed",
          children: [repetition("Repetition 1", "d473"), repetition("Repetition 2", "d473&disc=1")],
        },
        // The process died on it
        { name: "3", nodeType: "Arguments", result: "unknown", children: [failure("Crash")] },
      ],
    };
    const json = JSON.stringify({ testNodes: [{ name: "AppTests", nodeType: "Unit test bundle", children: [test] }] });
    const passed = { result: "passed", failures: [] } as const;
    expect(parseResultBundle(json)).toEqual([
      {
        ...result("AppTests/twice(n:)", "failed"),
        failures: [{ text: "3: Crash", location: { file: "/repo/Tests.swift", line: 7 } }],
        arguments: [
          { id: "6b86", name: "1", urls: [`${url}?args=6b86`], duration: 500, ...passed },
          {
            id: "d473",
            name: "2",
            urls: [`${url}?args=d473`, `${url}?args=d473&disc=1`],
            duration: undefined,
            ...passed,
          },
        ],
      },
    ]);
  });

  it("leaves out tests without a result, and marks what it can't tell from XCTest", () => {
    const json = JSON.stringify({
      testNodes: [
        {
          name: "AppTests",
          nodeType: "Unit test bundle",
          children: [
            testCase("slow()", "unknown", "test://com.apple.xcode/App/AppTests/slow()"),
            testCase("known()", "Expected Failure", "test://com.apple.xcode/App/AppTests/known()"),
            testCase("old()", "Passed"),
            testCase("xctest (1) encountered an error", "Failed"),
          ],
        },
      ],
    });
    expect(parseResultBundle(json)).toEqual([
      result("AppTests/known()", "passed"),
      { ...result("AppTests/old()", "passed"), framework: undefined },
      { ...result("AppTests/xctest (1) encountered an error", "failed"), framework: undefined },
    ]);
  });
});

describe("ResultBundlePath", () => {
  it("finds the path under its heading only", () => {
    const bundlePath = new ResultBundlePath();
    const lines = ["/tmp/Other.xcresult", "", "Test session results, code coverage, and logs:", "a warning"];
    for (const line of lines) {
      bundlePath.readLine(line);
    }
    expect(bundlePath.value).toBeUndefined();
    bundlePath.readLine("\t/Derived Data/Logs/Test/Test-App-2027.01.01_20-58-27-+0100.xcresult");
    expect(bundlePath.value).toBe("/Derived Data/Logs/Test/Test-App-2027.01.01_20-58-27-+0100.xcresult");
  });
});
