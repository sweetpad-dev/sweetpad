#!/usr/bin/env python3
"""Capture an app that statically links a framework with App Intents, with the user's Xcode.

    DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer python3 -I sweetpad-cli/fixtures/appintents/static/regen.py

The app registers the framework's metadata with its own, and its AppIntentsPackage includes the
framework's package. Requires xcodegen.
"""
import json
from pathlib import Path
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent


def normalize_paths(value):
    if isinstance(value, dict):
        for key, member in value.items():
            if key in ("file", "source") and isinstance(member, str):
                value[key] = Path(member).name
            else:
                normalize_paths(member)
    elif isinstance(value, list):
        for member in value:
            normalize_paths(member)


def save(path, value):
    path.write_text(json.dumps(value, indent=2, sort_keys=True) + "\n")


with tempfile.TemporaryDirectory(prefix="sweetpad-appintents-static-") as tmp:
    work = Path(tmp)
    for name in ("project.yml", "Kit", "App"):
        source = HERE / name
        (shutil.copytree if source.is_dir() else shutil.copy)(source, work / name)
    subprocess.run(["xcodegen", "generate", "-q"], cwd=work, check=True)
    subprocess.run(["xcodebuild", "-project", "M.xcodeproj", "-scheme", "MultiApp",
                    "-destination", "generic/platform=iOS Simulator", "-derivedDataPath", "dd",
                    "ARCHS=arm64", "ONLY_ACTIVE_ARCH=YES", "CODE_SIGNING_ALLOWED=NO", "build"],
                   cwd=work, check=True, stdout=subprocess.DEVNULL)
    products = work / "dd/Build/Products/Debug-iphonesimulator"
    kit = products / "Kit.appintents/Metadata.appintents"
    app = products / "MultiApp.app/Metadata.appintents"
    save(HERE / "Kit.actionsdata", json.loads((kit / "extract.actionsdata").read_text()))
    save(HERE / "MultiApp.actionsdata", json.loads((app / "extract.actionsdata").read_text()))
    save(HERE / "MultiApp.packagedata", json.loads((app / "extract.packagedata").read_text()))
    constants = next(work.glob("dd/Build/Intermediates.noindex/**/MultiApp.build/**/App.swiftconstvalues"))
    values = json.loads(constants.read_text())
    normalize_paths(values)
    save(HERE / "App.swiftconstvalues", values)
