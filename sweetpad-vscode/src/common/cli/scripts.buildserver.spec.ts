import { promises as fs } from "node:fs";

import type { Mock } from "vitest";

import { getBuildServerProvider } from "../../bsp/commands";
import { ExecBaseError } from "../errors";
import { exec } from "../exec";
import { isFileExists } from "../files";
import { commonLogger } from "../logger";
import { generateBuildServerConfig, isPackageSdkMissing } from "./scripts";

vi.mock("../../bsp/commands", () => ({ getBuildServerProvider: vi.fn() }));
vi.mock("../exec", () => ({ exec: vi.fn() }));
vi.mock("../files", () => ({ isFileExists: vi.fn(), readJsonFile: vi.fn() }));
vi.mock("../logger", () => ({
  commonLogger: { warn: vi.fn(), log: vi.fn(), debug: vi.fn(), error: vi.fn() },
}));

const mockProvider = getBuildServerProvider as Mock;
const mockExec = exec as Mock;
const mockIsFileExists = isFileExists as Mock;
const mockWarn = commonLogger.warn as Mock;
const mockLog = commonLogger.log as Mock;

// `detectWorkspaceType` / `getSwiftPMDirectory` are pure path helpers, so the
// real ones run here — only the provider, filesystem probe, and logger are mocked.
describe("generateBuildServerConfig — Swift package (sweetpad provider)", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    mockProvider.mockReturnValue("sweetpad");
    mockExec.mockResolvedValue("/opt/homebrew/bin/sweetpad\n");
  });

  it("writes no buildServer.json for a package (native sourcekit-lsp route)", async () => {
    const writeFile = vi.spyOn(fs, "writeFile");
    mockIsFileExists.mockResolvedValue(false);

    await generateBuildServerConfig({
      xcworkspace: "/pkg/Package.swift",
      scheme: "MyLib",
      workspaceRoot: "/pkg",
      configuration: undefined,
    });

    expect(writeFile).not.toHaveBeenCalled();
    expect(mockLog).toHaveBeenCalled();
    expect(mockWarn).not.toHaveBeenCalled();
    writeFile.mockRestore();
  });

  it("warns about a stale buildServer.json in the package directory", async () => {
    const writeFile = vi.spyOn(fs, "writeFile");
    mockIsFileExists.mockResolvedValue(true);

    await generateBuildServerConfig({
      xcworkspace: "/pkg/Package.swift",
      scheme: "MyLib",
      workspaceRoot: "/pkg",
      configuration: undefined,
    });

    expect(mockIsFileExists).toHaveBeenCalledWith("/pkg/buildServer.json");
    expect(mockWarn).toHaveBeenCalled();
    expect(writeFile).not.toHaveBeenCalled();
    writeFile.mockRestore();
  });

  it("has the CLI name the SDK, for the package rather than a project beside it", async () => {
    mockIsFileExists.mockResolvedValue(false);

    await generateBuildServerConfig({
      xcworkspace: "/pkg/Package.swift",
      scheme: "MyLib",
      workspaceRoot: "/pkg",
      configuration: undefined,
    });

    expect(mockExec).toHaveBeenLastCalledWith({
      command: "sweetpad",
      args: ["bsp", "init", "--package", "/pkg"],
      cwd: "/pkg",
    });
  });

  function setUp() {
    mockIsFileExists.mockResolvedValue(false);
    return generateBuildServerConfig({
      xcworkspace: "/pkg/Package.swift",
      scheme: "MyLib",
      workspaceRoot: "/pkg",
      configuration: undefined,
    });
  }

  /** The CLI is found, and its `bsp init` fails with `stderr`. */
  function failInit(stderr: string) {
    mockExec.mockReset();
    mockExec.mockResolvedValueOnce("/opt/homebrew/bin/sweetpad\n");
    mockExec.mockRejectedValueOnce(
      new ExecBaseError("failed", { errorMessage: "failed", stderr, command: "sweetpad", args: [] }),
    );
  }

  it("reports a CLI that is missing or too old without failing", async () => {
    expect(await setUp()).toBe("done");

    mockExec.mockReset();
    mockExec.mockRejectedValue(new Error("not found"));
    expect(await setUp()).toBe("cliUnavailable");

    failInit("error: unexpected argument '--package' found");
    expect(await setUp()).toBe("cliUnavailable");
  });

  it("fails with the CLI's own reason otherwise", async () => {
    failInit("error: can't read /pkg/.sourcekit-lsp/config.json: EOF");
    await expect(setUp()).rejects.toThrow(/can't read \/pkg\/.sourcekit-lsp\/config.json/);
  });
});

describe("isPackageSdkMissing", () => {
  beforeEach(() => {
    vi.resetAllMocks();
  });

  it.each([true, false])("asks the CLI without writing anything (%s)", async (missing) => {
    mockExec.mockResolvedValue(JSON.stringify({ ok: true, data: { missing } }));

    expect(await isPackageSdkMissing("/pkg/Package.swift")).toBe(missing);
    expect(mockExec).toHaveBeenCalledWith({
      command: "sweetpad",
      args: ["bsp", "init", "--package", "/pkg", "--dry-run", "--json"],
      cwd: "/pkg",
    });
  });

  it("is false when the CLI can't say", async () => {
    mockExec.mockRejectedValue(new Error("unexpected argument '--package'"));
    expect(await isPackageSdkMissing("/pkg/Package.swift")).toBe(false);
  });
});
