"""Exercise the shipped host and standard SwiftPM plugins on Linux without an Apple SDK."""
import json
import os
import platform
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
GEN = HERE.parents[2] / "sweetpad-lib/ci/fixture-build-tool-plugin/Gen"


def fixture(root):
    workspace = root / "Workspace"
    workspace.mkdir()
    (workspace / "Package.swift").write_text(
        '// swift-tools-version: 6.0\nimport PackageDescription\n'
        f'let package = Package(name: "Workspace", dependencies: ['
        f'.package(path: {json.dumps(str(GEN))}), .package(path: {json.dumps(str(HERE / "Probe"))})])\n')
    project = root / "Project With Spaces"
    app = project / "App"
    (app / "en.lproj").mkdir(parents=True)
    members = [app / "Shared.swift", root / "External.swift"]
    resources = [app / "en.lproj/Info.strings"]
    for path in [*members, *resources, app / "Nonmember.swift", app / "Nonmember.txt"]:
        path.touch()
    output = root / "output"
    plugins = [{"package": "gen", "product": "GenPlugin", "builtTools": {"GenTool": "GenTool"}},
               {"package": "probe", "product": "Probe", "builtTools": {}}]
    target = dict(guid="T", name="AppTests", kind="test", developmentRegion="en", directory=project,
                  outputDirectory=output, sources=members, resources=resources, plugins=plugins)
    request = dict(workspace=workspace, resolvedPackages=root / "SourcePackages",
                   hostProducts=root / f"Products/Debug-linux-{platform.machine()}",
                   configuration="Debug", platform="iOS", toolchainBin=Path(shutil.which("swiftc")).resolve().parent,
                   targets=[target])
    return request


def check(host, root):
    request = fixture(root)
    target, = request["targets"]
    project, plugins, members = target["directory"], target["plugins"], target["sources"]

    def plan():
        return subprocess.run(host, input=json.dumps(request, default=str), capture_output=True, text=True, timeout=120)

    result = plan()
    assert result.returncode == 0, result.stderr
    plan_for_target = json.loads(result.stdout)["T"]
    command, = plan_for_target["commands"]
    assert command["workingDirectory"] == str(project)
    assert command["commandLine"][0].startswith("${BUILD_DIR}/${CONFIGURATION}-linux-")
    assert command["commandLine"][0].endswith("/GenTool")
    assert set(command["commandLine"][3:]) == set(map(str, members))
    sources = [Path(p) for p in plan_for_target["sources"]]
    assert [s.name for s in sources] == ["Generated.swift", "Prebuilt.swift"]
    assert not sources[0].exists() and sources[1].read_text().strip() == "let prebuilt = 42"
    resource, = map(Path, plan_for_target["resources"])
    assert resource.name == "PluginInputs.txt"

    products = request["hostProducts"]
    products.mkdir(parents=True)
    subprocess.run(["swiftc", GEN / "Sources/GenTool/main.swift", "-o", products / "GenTool"], check=True)
    tool, *arguments = command["commandLine"]
    tool = tool.replace("${BUILD_DIR}", str(products.parent)).replace("${CONFIGURATION}", "Debug")
    subprocess.run([tool, *arguments], cwd=command["workingDirectory"],
                   env={**os.environ, **dict(command["environment"])}, check=True)
    assert resource.read_text().splitlines() == sorted(path.name for path in members)

    main = root / "main.swift"
    main.write_text("print(generatedGreeting, prebuilt)\n")
    consumer = root / "consumer"
    subprocess.run(["swiftc", *members, *sources, main, "-o", consumer], check=True)
    assert subprocess.check_output([consumer], text=True).strip() == "hello from the plugin 42"

    (project / "fail-planning").touch()
    failure = plan()
    assert failure.returncode and "Inspect AppTests exited with status 17" in failure.stderr, failure.stderr
    plugins.reverse()
    reordered = plan()
    assert reordered.returncode and "GenPlugin must run first" in reordered.stderr, reordered.stderr


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as temporary:
        check([str(Path(sys.argv[1]).resolve()), *sys.argv[2:]], Path(temporary))
