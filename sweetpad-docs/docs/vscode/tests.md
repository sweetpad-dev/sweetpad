---
sidebar_position: 5
---

# Tests

SweetPad wires Swift test targets into VSCode's native Testing UI, so XCTest and Swift Testing (`@Test`) tests behave like
any other VSCode tests. Click the gutter ▶️ next to a test, or browse them in the **Testing** panel.

![Tests](/images/test-menu-run.png)

## Run a test

1. Open the **Testing** panel from the activity bar. It lists every test target of the selected project and its local
   Swift packages, with their `XCTestCase` classes, their Swift Testing suites, and the tests in them.
2. Click ▶️ next to a test, a class, a suite or a whole target, or in the gutter of an open Swift file.
3. SweetPad builds the scheme for testing, runs the tests on your active destination, and reports pass/fail and how long each
   test took inline.

The first run builds the test bundle (this can take a moment). Subsequent runs reuse the build.

The list follows your files as you edit, add and delete them. If it misses something, such as a file outside the
workspace folder, press **Refresh Tests** at the top of the panel. In a workspace with several projects, the list stays
empty until you select one in the **Build** panel or run a test.

A Swift Testing test or suite with a display name, as in `@Test("Adds numbers")`, is listed under that name. Once a
test with arguments has run, each argument has its own row under it, with its own result. Click ▶️ next to a row to run
or debug the test with just that argument. Running the whole test updates the rows.

## Run several tests at once

Selecting a target, or several tests, runs them in a single `xcodebuild` call. The **Run Tests** button at the top of
the panel runs everything the [testing scheme](#pick-a-scheme-for-testing) tests, the way ⌘U does in Xcode. A target the
scheme leaves out isn't run, so pick a scheme that includes it. When two targets have a test class of the same name,
that run isn't parallel, since `xcodebuild` wouldn't say which target a result is from.

## Debug a test

Right-click ▶️ next to a test, a class, a suite or a target and pick **Debug Test**, or use the debug button in the
**Testing** panel. SweetPad builds the tests, waits for the process that runs them, and stops at your breakpoints in the
tests and in the code they call. It uses the same debugger as your app; see
[Choosing the debugger](./debug.md#choosing-the-debugger).

Tests of several targets are debugged one target after the other, and not in parallel. This works on your Mac, on
simulators, and on iPhones and iPads with iOS 17 or later.

On a device, keep the screen unlocked. The test target needs a host application, since Xcode can't run tests on a device
without one, and you need the SweetPad CLI, since CodeLLDB can't wait for tests there. If stopping and reading variables
is slow, run any app on the device from Xcode once. Xcode then copies the device's system libraries to your Mac, and the
debugger no longer reads them from the device.

## See what a test printed

Select a test in the **Test Results** panel to see its own output: what it printed or logged, and what Xcode said about
it. Select the run to see the output of all tests. In a parallel run, the output of the tests comes once they are done.

Swift Testing runs tests at the same time in one process, and then nothing tells which of them printed a line. Such
lines are only in the output of the run. To see them with their test, run that test alone or give its suite the
`.serialized` trait.

## See which code your tests run

Right-click ▶️ next to a test, a class, a suite or a target and pick **Run Test with Coverage**, or use the coverage
button in the **Testing** panel. SweetPad builds and runs the tests with Xcode's code coverage turned on. The **Test
Coverage** view then lists your files with how much of each ran, and an open file shows which lines did. Dependencies
and the tests themselves are left out.

Xcode builds your code differently for coverage, so the first run with coverage, and the first one without it
afterwards, can take longer. This needs VS Code 1.88 or newer.

## Tests that inherit from a custom base class

SweetPad reads the inheritance clause to decide what's a test class, so `class FooTests: XCTestCase` is picked up on
its own. If your tests inherit from a shared base instead, as in `class FooTests: BaseTestCase`, name that base class:

```json title=".vscode/settings.json"
{
  "sweetpad.testing.baseClasses": ["BaseTestCase", "QuickSpec"]
}
```

A class also lists the tests it inherits, each with the name of the class it comes from, and they run on the class they
are listed under. SweetPad finds them, and follows a longer chain, as long as the classes are in the same test target.
For a chain such as `FooTests: UITestCase: BaseTestCase: XCTestCase`, list only the base classes declared outside it,
for example in a test-support package.

## Files outside a test target

SweetPad reads which target a test belongs to from your project and `Package.swift` files. A test class in an open file
that isn't part of any test target is listed on its own. Running it asks which target to use and remembers your choice
per-workspace. To change it, run `> SweetPad.Testing: Select testing target` from the command palette.

## Pick a scheme for testing

SweetPad keeps a separate scheme for testing from the one you build with, which is common in apps that split **`MyApp`**
(build) from **`MyAppTests`** (test). The first time you run a test it asks which scheme to use and remembers your
choice per-workspace.

To change it later, or pin it up front so you're not prompted, run `> SweetPad.Testing: Set scheme for testing`
from the command palette.

## Use a different configuration for testing

Some test suites need a non-Debug configuration (e.g. a `Testing` configuration that disables analytics or points at a
mock backend). Set `sweetpad.testing.configuration` to override the configuration `xcodebuild` uses when running tests:

```json title=".vscode/settings.json"
{
  "sweetpad.testing.configuration": "Testing"
}
```

Or pick interactively with `> SweetPad.Testing: Select configuration for testing`.

## Pick a different destination for testing

SweetPad's testing flow keeps a separate destination from your normal build destination, so you can target an iPad
Simulator for tests while still building/running the app on an iPhone. Pick it with
`> SweetPad.Testing: Select destination for testing`.

## Build without running tests

If you only want to verify the test target compiles (e.g. as part of a pre-commit check):

- `> SweetPad.Testing: Build for testing (without running tests)`

To run everything in the testing scheme without rebuilding:

- `> SweetPad.Testing: Test without building`

This pair mirrors `xcodebuild build-for-testing` / `test-without-building` and is much faster than a full
build-and-test cycle when you're iterating on test code.

## Tuist projects

For Tuist projects you can shortcut straight to `tuist test`, which builds and runs every target Tuist knows about
without needing a scheme selection:

- `> SweetPad: Test Generated project using Tuist`

See [Tuist](./tuist.md) for the rest of the Tuist integration.

## Tasks for tasks.json

You can wire SweetPad's test action into VSCode tasks:

```json title=".vscode/tasks.json"
{
  "version": "2.0.0",
  "tasks": [
    {
      "label": "sweetpad: test",
      "type": "sweetpad",
      "action": "test",
      "scheme": "MyAppTests",
      "configuration": "Debug",
      "problemMatcher": ["$sweetpad-watch"]
    }
  ]
}
```
