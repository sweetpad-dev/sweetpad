import { type ChildProcess, spawn } from "node:child_process";
import { promises as fs } from "node:fs";
import os from "node:os";
import path from "node:path";

import * as vscode from "vscode";

import { getDeveloperDir } from "../common/cli/scripts";
import { exec } from "../common/exec";
import { commonLogger } from "../common/logger";
import { type QuickPickItem, showQuickPick } from "../common/quick-pick";
import type { SweetpadCliStatus } from "./cli";
import { CODELLDB_EXTENSION_ID, cliAction, openSettingsAction } from "./route";

/** What CodeLLDB logs once it has every function it needs from the library. */
const LOADED_REGEXP = /\bLoaded "|Listening on /;
/** How long CodeLLDB has to load a library before the answer is "unknown", in milliseconds. */
const LOAD_TIMEOUT = 5000;
const LLDB_IN_XCODE = "Contents/SharedFrameworks/LLDB.framework/Versions/A/LLDB";

/** "unknown" is for a CodeLLDB that can't be asked, which then starts as if there was no check. */
type LibraryStatus = "usable" | "unusable" | "unknown";

const statuses = new Map<string, Promise<LibraryStatus>>();

/** Forget the checked libraries. For tests. */
export function resetLibraryStatuses(): void {
  statuses.clear();
}

/**
 * Whether CodeLLDB starts with `library` as its LLDB. It needs each function of LLDB's API that it was built
 * with and quits when one is missing, as in Xcode 27.0 to 27.3. The answer is kept until either of the two changes.
 */
async function getLibraryStatus(adapter: string, library: string): Promise<LibraryStatus> {
  let key: string;
  try {
    const { mtimeMs } = await fs.stat(adapter);
    key = `${adapter}:${mtimeMs}`;
  } catch {
    // CodeLLDB downloads its adapter when it's first used
    return "unknown";
  }
  try {
    // Two Xcodes can be links to the same one
    const target = await fs.realpath(library);
    key += `:${target}:${(await fs.stat(target)).mtimeMs}`;
  } catch {
    return "unusable";
  }
  let status = statuses.get(key);
  if (status === undefined) {
    status = tryLibrary(adapter, library);
    statuses.set(key, status);
  }
  const result = await status;
  if (result === "unknown") {
    statuses.delete(key);
  }
  return result;
}

/** Start CodeLLDB with `library` for as long as it takes to load it. */
function tryLibrary(adapter: string, library: string): Promise<LibraryStatus> {
  return new Promise((resolve) => {
    let output = "";
    let status: LibraryStatus | undefined;
    let child: ChildProcess;
    try {
      child = spawn(adapter, ["--liblldb", library, "--port", "0"], {
        env: { ...process.env, RUST_LOG: "error,codelldb=debug" },
        stdio: ["ignore", "ignore", "pipe"],
      });
    } catch (error) {
      commonLogger.warn("Failed to start CodeLLDB to check its LLDB", { error });
      resolve("unknown");
      return;
    }
    const stop = (result: LibraryStatus) => {
      status ??= result;
      child.kill("SIGKILL");
    };
    const timer = setTimeout(() => stop("unknown"), LOAD_TIMEOUT);
    child.stderr?.on("data", (data: Buffer) => {
      output += data.toString();
      if (LOADED_REGEXP.test(output)) {
        stop("usable");
      }
    });
    child.on("error", (error) => {
      clearTimeout(timer);
      commonLogger.warn("Failed to start CodeLLDB to check its LLDB", { error });
      resolve("unknown");
    });
    // Only once it has quit, since a test session looks for its own CodeLLDB among the running ones
    child.on("close", (code) => {
      clearTimeout(timer);
      // It was ended by something else if it has neither a status nor an exit code
      const result = status ?? (code === null ? "unknown" : "unusable");
      commonLogger.log("Checked an LLDB with CodeLLDB", { library, result, output });
      resolve(result);
    });
  });
}

type XcodeLldb = { name: string; app: string; library: string };

/** The Xcodes on this Mac whose LLDB CodeLLDB starts with. */
async function findUsableXcodes(adapter: string, folder: vscode.WorkspaceFolder | undefined): Promise<XcodeLldb[]> {
  const apps = new Set<string>();
  const add = async (app: string) => {
    try {
      apps.add(await fs.realpath(app));
    } catch {
      // Spotlight can list an Xcode that is gone
    }
  };
  const developerDir = await getDeveloperDir({ workspaceRoot: folder?.uri.fsPath ?? os.homedir() });
  const selected = /^(.+\.app)(\/|$)/.exec(developerDir ?? "")?.[1];
  if (selected !== undefined) {
    await add(selected);
  }
  try {
    const query = "kMDItemCFBundleIdentifier == 'com.apple.dt.Xcode'";
    const output = await exec({ command: "mdfind", args: [query], cwd: null });
    for (const app of output.split("\n").filter((line) => line !== "")) {
      await add(app);
    }
  } catch (error) {
    commonLogger.warn("Failed to look for other Xcodes", { error });
  }

  const xcodes = await Promise.all(
    [...apps].map(async (app) => {
      const library = path.join(app, LLDB_IN_XCODE);
      if ((await getLibraryStatus(adapter, library)) !== "usable") {
        return undefined;
      }
      return { name: await getXcodeName(app), app: app, library: library };
    }),
  );
  return xcodes.filter((xcode) => xcode !== undefined);
}

async function getXcodeName(app: string): Promise<string> {
  try {
    const plist = path.join(app, "Contents", "Info.plist");
    const args = ["-extract", "CFBundleShortVersionString", "raw", plist];
    return `Xcode ${(await exec({ command: "plutil", args: args, cwd: null })).trim()}`;
  } catch {
    return path.basename(app, ".app");
  }
}

/** Write a setting where its current value comes from, so that nothing overrides it. */
async function updateSetting(
  section: string,
  key: string,
  value: string,
  folder: vscode.WorkspaceFolder | undefined,
): Promise<void> {
  const config = vscode.workspace.getConfiguration(section, folder);
  const current = config.inspect(key);
  const target =
    current?.workspaceFolderValue !== undefined
      ? vscode.ConfigurationTarget.WorkspaceFolder
      : current?.workspaceValue !== undefined
        ? vscode.ConfigurationTarget.Workspace
        : vscode.ConfigurationTarget.Global;
  await config.update(key, value, target);
}

/**
 * Make sure that CodeLLDB starts with the LLDB in its `lldb.library` setting, and have the user choose another way
 * to debug when it doesn't. `cli` is undefined when the CLI can't debug the destination.
 *
 * - "codelldb": go on with CodeLLDB.
 * - "sweetpad": the user chose the CLI, and the setting for it has changed.
 * - "canceled": there is nothing to debug with yet.
 */
export async function ensureCodelldbStarts(options: {
  folder: vscode.WorkspaceFolder | undefined;
  getCli: () => Promise<SweetpadCliStatus | undefined>;
}): Promise<"codelldb" | "sweetpad" | "canceled"> {
  const { folder, getCli } = options;
  const extensionPath = vscode.extensions.getExtension(CODELLDB_EXTENSION_ID)?.extensionPath;
  const library = vscode.workspace.getConfiguration("lldb", folder).get<string | null>("library");
  // CodeLLDB comes with an LLDB that it starts with, and fills in variables on its own
  if (!extensionPath || !library || library.includes("${")) {
    return "codelldb";
  }
  const adapter = path.join(extensionPath, "adapter", "codelldb");
  if ((await getLibraryStatus(adapter, library)) !== "unusable") {
    return "codelldb";
  }

  const [cli, xcodes] = await Promise.all([getCli(), findUsableXcodes(adapter, folder)]);
  type Choice = () => Promise<"codelldb" | "sweetpad" | "canceled">;
  const items: QuickPickItem<Choice>[] = [];
  if (cli?.kind === "ready") {
    items.push({
      label: "Use SweetPad CLI",
      description: "Recommended",
      detail: 'Debugs with the selected Xcode. Sets "sweetpad.debugger.adapter" to "auto".',
      context: async () => {
        await updateSetting("sweetpad", "debugger.adapter", "auto", folder);
        return "sweetpad";
      },
    });
  } else if (cli !== undefined) {
    const isPathWrong = cli.kind === "missing" && cli.configuredPath !== undefined;
    const action = isPathWrong ? openSettingsAction() : cliAction(cli);
    items.push({
      label: isPathWrong ? "Fix the path of SweetPad CLI" : action.label,
      description: "Recommended",
      detail: isPathWrong
        ? `There is no CLI at ${cli.configuredPath}, the path in "sweetpad.debugger.cliPath".`
        : "Debugs with the selected Xcode. Start debugging again once it's installed.",
      context: async () => {
        action.callback();
        return "canceled";
      },
    });
  }
  for (const xcode of xcodes) {
    items.push({
      label: `Use CodeLLDB with ${xcode.name}`,
      detail: `Sets "lldb.library" to the debugger in ${xcode.app}.`,
      context: async () => {
        await updateSetting("lldb", "library", xcode.library, folder);
        return "codelldb";
      },
    });
  }
  items.push({
    label: "Use CodeLLDB with its own debugger",
    detail: 'Shows no Swift variables, and no devices on iOS 17 and later. Clears "lldb.library".',
    context: async () => {
      await updateSetting("lldb", "library", "", folder);
      return "codelldb";
    },
  });

  const choice = await showQuickPick({
    title: 'CodeLLDB can\'t start with the debugger in "lldb.library"',
    placeholder: "Choose how to debug",
    items: items,
  });
  return await choice.context();
}
