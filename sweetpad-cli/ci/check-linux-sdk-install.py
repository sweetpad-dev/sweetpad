#!/usr/bin/env python3
"""Build the iOS app, project plugin and watchOS test fixtures with the packaged CLI and a fresh home.

Bubblewrap exposes no developer home, source checkout, signing files, or app
build cache. The private SDK and the public compiler are prerequisites; Swift
Build and the macro plugin come from the package, with no library path set.
"""
import argparse
import hashlib
import json
import os
import platform
from pathlib import Path
import shutil
import subprocess
import tarfile


def check(args):
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=False)
    unpacked, work = out / "unpacked", out / "work"
    unpacked.mkdir()
    work.mkdir()
    fixture = Path(__file__).resolve().parent.parent / "fixtures/watch-link"
    shutil.copytree(fixture, work / "WatchLink", ignore=shutil.ignore_patterns(".build", "xcuserdata"))
    generator = Path(__file__).resolve().parents[2] / "sweetpad-lib/ci/fixture-build-tool-plugin"
    shutil.copytree(generator, work / "PluginApp", ignore=shutil.ignore_patterns(".build", "xcuserdata"))
    with tarfile.open(args.archive) as source:
        source.extractall(unpacked, filter="data")
    manifest = json.loads((unpacked / "manifest.json").read_text())
    for name, digest in manifest["files"].items():
        assert hashlib.sha256((unpacked / name).read_bytes()).hexdigest() == digest, name
    command = ["bwrap", "--die-with-parent", "--unshare-pid", "--unshare-ipc", "--unshare-uts",
               "--unshare-net", "--tmpfs", "/", "--ro-bind", "/usr", "/usr",
               "--ro-bind", "/etc", "/etc", "--symlink", "usr/bin", "/bin",
               "--symlink", "usr/sbin", "/sbin", "--symlink", "usr/lib", "/lib"]
    if Path("/usr/lib64").exists():
        command += ["--symlink", "usr/lib64", "/lib64"]
    command += ["--proc", "/proc", "--dev", "/dev", "--tmpfs", "/tmp",
                "--bind", str(work), "/work", "--ro-bind", str(unpacked), "/package",
                "--ro-bind", str(args.swift.resolve()), "/opt/swift",
                "--ro-bind", str(args.sdk.resolve()), "/opt/darwin-sdk",
                "--chdir", "/work", "--clearenv", "--setenv", "HOME", "/work/home",
                "--setenv", "PATH", "/work/home/.local/bin:/opt/swift/usr/bin:/usr/bin:/bin",
                "--setenv", "SWEETPAD_DARWIN_SDK", "/opt/darwin-sdk",
                "--setenv", "LANG", "C.UTF-8", "--setenv", "NO_COLOR", "1"]
    script = '''set -eu
umask 0002
mkdir -p "$HOME"
mkdir -p "$HOME/.local/bin"
# A link on PATH to the unpacked archive, which keeps libexec/sweetpad beside
# the binary.
ln -s /package/sweetpad "$HOME/.local/bin/sweetpad"
ln -s sweetpad "$HOME/.local/bin/sweetpad-dap"
! command -v swbuild
! command -v sweetpad-macros
sweetpad doctor --target ios --json > /work/doctor.json || true
test ! -e /Users
test ! -e /home
test ! -e /root
test ! -e /work/home/.cache
sweetpad project new LinuxApp --bundle-id dev.sweetpad.distribution --no-git --json > /work/project.json
mv /work/LinuxApp /work/Example
sweetpad build --project /work/Example/LinuxApp.xcodeproj --scheme LinuxApp \
  --destination 'generic/platform=iOS' --json --non-interactive -- \
  -derivedDataPath /work/DerivedData CODE_SIGNING_ALLOWED=NO > /work/build.json
sweetpad test build --project /work/WatchLink/WatchLink.xcodeproj --scheme WatchProbe \
  --destination 'generic/platform=watchOS Simulator,arch=arm64' --json --non-interactive -- \
  -derivedDataPath /work/WatchDerivedData CODE_SIGNING_ALLOWED=NO OTHER_LDFLAGS=-lz > /work/watch-build.json
sweetpad build --project /work/PluginApp/PluginApp.xcodeproj --scheme PluginApp \
  --destination 'generic/platform=iOS Simulator,arch=arm64' --json --non-interactive -- \
  -derivedDataPath /work/PluginDerivedData CODE_SIGNING_ALLOWED=NO > /work/plugin-build.json
'''
    result = subprocess.run([*command, "/bin/bash", "-c", script], capture_output=True, text=True, timeout=600)
    (out / "sandbox.stdout").write_text(result.stdout)
    (out / "sandbox.stderr").write_text(result.stderr)
    if result.returncode:
        for name in ("build.json", "watch-build.json", "plugin-build.json"):
            envelope = work / name
            if envelope.exists():
                print(envelope.read_text())
        print(result.stderr)
        result.check_returncode()
    build = json.loads((work / "build.json").read_text())
    assert build["ok"] and build["data"]["built"]
    generated = json.loads((work / "plugin-build.json").read_text())
    assert generated["ok"] and generated["data"]["built"], generated
    app = work / Path(generated["data"]["productPath"]).relative_to("/work")
    assert (app / "PluginInputs.txt").read_text() == "App.swift"
    assert any((work / "PluginDerivedData").rglob("Objects-normal/arm64/Generated.o"))
    product = work / Path(build["data"]["productPath"]).relative_to("/work")
    executable = product / "LinuxApp"
    assert executable.is_file()
    description = subprocess.check_output(["file", str(executable)], text=True).strip()
    assert "Mach-O" in description and "arm64" in description
    watch = json.loads((work / "watch-build.json").read_text())
    assert watch["ok"] and watch["data"]["built"], watch
    products = work / "WatchDerivedData/Build/Products/Debug-watchsimulator"
    watch_binaries = {}
    for name, kind in [
        ("PackageFrameworks/ValueKit.framework/ValueKit", "shared library"),
        ("WatchTests.xctest/WatchTests", "bundle"),
    ]:
        info = subprocess.check_output(["file", "-b", str(products / name)], text=True).strip()
        assert all(word in info for word in ("Mach-O", "arm64", kind)), (name, info)
        watch_binaries[name] = info
    doctor = {c["name"]: c for c in json.loads((work / "doctor.json").read_text())["data"]["checks"]}
    for name in ("Swift Build", "Swift Build service", "Swift Build patches", "Macro plugin"):
        assert doctor[name]["status"] == "ok", doctor[name]
        assert name == "Swift Build patches" or "/package/libexec/sweetpad/" in doctor[name]["detail"], doctor[name]
    report = {"passed": True, "hostArchitecture": platform.machine(), "targetArchitecture": "arm64", "targetPlatform": "iOS device", "freshHome": True, "sourceCheckoutVisible": False,
              "developerHomeVisible": False, "networkAvailable": False, "appBuildCacheReused": False,
              "toolchainsReadOnly": True, "sdkReadOnly": True, "signingMaterialAvailable": False,
              "installedBinarySha256": manifest["files"]["sweetpad"], "packagedSwiftHelpers": True,
              "watchSimulatorBinaries": watch_binaries, "projectPluginProduct": str(app),
              "product": str(product), "executableDescription": description,
              "scope": "Fresh app build from the installed release artifact; compiler and SDK installation are explicit prerequisites."}
    (out / "summary.json").write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps(report, indent=2))
    if not args.keep_build_cache:
        for build_dir in ["DerivedData", "WatchDerivedData", "PluginDerivedData"]:
            for relative in ["Build/Intermediates.noindex", "ModuleCache.noindex", "SDKStatCaches.noindex", "Index.noindex"]:
                shutil.rmtree(work / build_dir / relative, ignore_errors=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--swift", type=Path, required=True)
    parser.add_argument("--sdk", type=Path, required=True)
    parser.add_argument("--keep-build-cache", action="store_true")
    check(parser.parse_args())
