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
        failures: [{ text: "2: n == 1\nn → 2", location: { file: "Tests.swift", line: 7 } }],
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
