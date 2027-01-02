/**
 * Unit tests for the check that CodeLLDB starts with the LLDB in `lldb.library`. A shell script stands for
 * CodeLLDB: it loads a library that says "good" and quits with any other, as CodeLLDB does when a function is missing.
 */

import { promises as fs } from "node:fs";
import os from "node:os";
import path from "node:path";

import type { Mock } from "vitest";
import * as vscode from "vscode";

import { getDeveloperDir } from "../common/cli/scripts";
import { exec } from "../common/exec";
import { type QuickPickItemRow, showQuickPick } from "../common/quick-pick";
import type { SweetpadCliStatus } from "./cli";
import { ensureCodelldbStarts, resetLibraryStatuses } from "./codelldb";

vi.mock("../common/logger", () => ({
  commonLogger: { log: vi.fn(), debug: vi.fn(), warn: vi.fn(), error: vi.fn() },
}));
vi.mock("../common/exec", () => ({ exec: vi.fn() }));
vi.mock("../common/cli/scripts", () => ({ getDeveloperDir: vi.fn(), getSweetpadCliPath: vi.fn() }));
vi.mock("../common/quick-pick", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../common/quick-pick")>()),
  showQuickPick: vi.fn(),
}));

const CODELLDB = `#!/bin/sh
echo run >> "$(dirname "$0")/runs"
if grep -q good "$2"; then
  echo '[INFO codelldb] Loaded "lib"' >&2
  exec sleep 30
fi
echo 'Unable to resolve liblldb symbol' >&2
exit 1
`;

const CLI_READY: SweetpadCliStatus = { kind: "ready", path: "/opt/homebrew/bin/sweetpad" };
const CLI_MISSING: SweetpadCliStatus = { kind: "missing", configuredPath: undefined };

type Inspected = { globalValue?: string; workspaceValue?: string; workspaceFolderValue?: string };

describe("ensureCodelldbStarts", () => {
  let root: string;
  let update: Mock;

  async function addXcode(name: string, content: string): Promise<{ app: string; library: string }> {
    const app = path.join(root, `${name}.app`);
    const library = path.join(app, "Contents/SharedFrameworks/LLDB.framework/Versions/A/LLDB");
    await fs.mkdir(path.dirname(library), { recursive: true });
    await fs.writeFile(library, content);
    return { app, library };
  }

  function useLibrary(library: string | null, inspected: Inspected = { globalValue: library ?? undefined }) {
    (vscode.workspace.getConfiguration as Mock).mockImplementation((section: string) => ({
      get: vi.fn(() => (section === "lldb" ? library : undefined)),
      inspect: vi.fn(() => (section === "lldb" ? inspected : {})),
      update: (...args: unknown[]) => update(section, ...args),
    }));
  }

  /** What Spotlight finds. The version of an Xcode is the name of its app. */
  function useXcodes(apps: string[]) {
    vi.mocked(exec).mockImplementation(async ({ command, args }) =>
      command === "mdfind" ? `${apps.join("\n")}\n` : path.basename((args?.at(-1) ?? "").split(".app")[0]),
    );
  }

  /** Choose the item with this label, and return the labels of all. */
  function choose(label: string): string[] {
    const labels: string[] = [];
    vi.mocked(showQuickPick).mockImplementation(async ({ items }) => {
      labels.push(...items.map((item) => item.label));
      return items.find((item) => item.label === label) as QuickPickItemRow<any>;
    });
    return labels;
  }

  const ensure = (cli?: SweetpadCliStatus) => ensureCodelldbStarts({ folder: undefined, getCli: async () => cli });
  const getRuns = async () => (await fs.readFile(path.join(root, "adapter/runs"), "utf8")).trim().split("\n").length;

  beforeEach(async () => {
    vi.clearAllMocks();
    resetLibraryStatuses();
    update = vi.fn(async () => {});
    root = await fs.realpath(await fs.mkdtemp(path.join(os.tmpdir(), "codelldb-")));
    await fs.mkdir(path.join(root, "adapter"));
    await fs.writeFile(path.join(root, "adapter/codelldb"), CODELLDB, { mode: 0o755 });
    (vscode.extensions.getExtension as Mock).mockReturnValue({ extensionPath: root });
    vi.mocked(getDeveloperDir).mockResolvedValue(undefined);
    useXcodes([]);
  });

  afterEach(async () => {
    await fs.rm(root, { recursive: true, force: true });
  });

  it.each([null, "", "${workspaceFolder}/LLDB"])(
    "starts CodeLLDB without a check for the setting %j",
    async (value) => {
      useLibrary(value);
      expect(await ensure(CLI_MISSING)).toBe("codelldb");
      await expect(getRuns()).rejects.toThrow("ENOENT");
    },
  );

  it("starts CodeLLDB with a library that it loads, and checks that once", async () => {
    const { library } = await addXcode("26", "good");
    useLibrary(library);
    expect(await ensure(CLI_MISSING)).toBe("codelldb");
    expect(await ensure(CLI_MISSING)).toBe("codelldb");
    expect(await getRuns()).toBe(1);
    expect(showQuickPick).not.toHaveBeenCalled();
  });

  it("checks a library again once it has changed", async () => {
    const { library } = await addXcode("27", "bad");
    useLibrary(library);
    choose("Use CodeLLDB with its own debugger");
    await ensure(CLI_MISSING);
    expect(showQuickPick).toHaveBeenCalledTimes(1);

    await fs.writeFile(library, "good");
    await fs.utimes(library, new Date(), new Date(Date.now() + 5000));
    expect(await ensure(CLI_MISSING)).toBe("codelldb");
    expect(showQuickPick).toHaveBeenCalledTimes(1);
  });

  it("starts CodeLLDB when its adapter isn't there to ask", async () => {
    const { library } = await addXcode("27", "bad");
    await fs.rm(path.join(root, "adapter/codelldb"));
    useLibrary(library);
    expect(await ensure(CLI_MISSING)).toBe("codelldb");
    expect(showQuickPick).not.toHaveBeenCalled();
  });

  it("offers to install the CLI, and ends the session for it", async () => {
    useLibrary((await addXcode("27", "bad")).library);
    const labels = choose("Install SweetPad CLI");
    expect(await ensure(CLI_MISSING)).toBe("canceled");
    expect(labels).toEqual(["Install SweetPad CLI", "Use CodeLLDB with its own debugger"]);
    expect(vscode.commands.executeCommand).toHaveBeenCalledWith("sweetpad.tools.install", "sweetpad-cli");
    expect(update).not.toHaveBeenCalled();
  });

  it("goes over to a CLI that is there", async () => {
    useLibrary((await addXcode("27", "bad")).library);
    choose("Use SweetPad CLI");
    expect(await ensure(CLI_READY)).toBe("sweetpad");
    expect(update).toHaveBeenCalledWith("sweetpad", "debugger.adapter", "auto", vscode.ConfigurationTarget.Global);
  });

  it("leaves out the CLI for a device that it can't debug", async () => {
    useLibrary((await addXcode("27", "bad")).library);
    const labels = choose("Use CodeLLDB with its own debugger");
    await ensure(undefined);
    expect(labels).toEqual(["Use CodeLLDB with its own debugger"]);
  });

  it("offers each other Xcode that works once, and keeps the choice where the setting is", async () => {
    const broken = await addXcode("27", "bad");
    const older = await addXcode("26", "good");
    await fs.symlink(older.app, path.join(root, "Xcode-link.app"));
    useLibrary(broken.library, { globalValue: "/other", workspaceValue: broken.library });
    useXcodes([broken.app, older.app, path.join(root, "Xcode-link.app"), path.join(root, "gone.app")]);

    const labels = choose("Use CodeLLDB with Xcode 26");
    expect(await ensure(CLI_MISSING)).toBe("codelldb");
    expect(labels).toEqual([
      "Install SweetPad CLI",
      "Use CodeLLDB with Xcode 26",
      "Use CodeLLDB with its own debugger",
    ]);
    expect(update).toHaveBeenCalledWith("lldb", "library", older.library, vscode.ConfigurationTarget.Workspace);
  });

  it("offers the selected Xcode when the setting names one that is gone", async () => {
    const { app, library } = await addXcode("26", "good");
    vi.mocked(getDeveloperDir).mockResolvedValue(path.join(app, "Contents/Developer"));
    useLibrary(path.join(root, "Gone.app/LLDB"));
    choose("Use CodeLLDB with Xcode 26");
    expect(await ensure(CLI_MISSING)).toBe("codelldb");
    expect(update).toHaveBeenCalledWith("lldb", "library", library, vscode.ConfigurationTarget.Global);
  });
});
