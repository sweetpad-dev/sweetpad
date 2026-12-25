#!/usr/bin/env python3
"""Capture registration, localization, and phrase models with the user's Xcode.
Requires xcodegen and a built target/debug/sweetpad on macOS.

    DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer python3 -I sweetpad-cli/fixtures/appintents/regen.py

The captures normalize source paths and JSON formatting. Rust tests also
normalize the generator identity, resolver sets, and metadata key/value order.
The SSU test compares phrases because native training adds a timestamp and
reorders phrases.
"""

import ctypes
import argparse
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
PROBES = {
    # Swift source name, module name and checked-in registration.
    "DataApp": ("DataApp", "extract.actionsdata"),
    "Types": ("MetadataProbe", "Types.actionsdata"),
    "Files": ("FileProbe", "Files.actionsdata"),
    "InputOptionsProbe": ("InputOptionsProbe", "InputOptionsProbe.actions.json"),
    "OutputProbe": ("OutputProbe", "OutputProbe.actions.json"),
    "SystemProtocolsProbe": ("SystemProtocolsProbe", "SystemProtocolsProbe.actions.json"),
    "IntentProtocolsProbe": ("IntentProtocolsProbe", "IntentProtocolsProbe.actionsdata"),
    "EntityProtocolsProbe": ("EntityProtocolsProbe", "EntityProtocolsProbe.actionsdata"),
    "ContentTypesProbe": ("ContentTypesProbe", "ContentTypesProbe.actionsdata"),
    "ResultProtocols": ("ResultProtocols", "ResultProtocols.actionsdata"),
    "SchemasProbe": ("SchemasProbe", "SchemasProbe.actionsdata"),
    "ParameterOptionsProbe": ("ParameterOptionsProbe", "ParameterOptionsProbe.actionsdata"),
    "ParameterLookupProbe": ("ParameterLookupProbe", "ParameterLookupProbe.actionsdata"),
    "SummariesProbe": ("SummariesProbe", "SummariesProbe.actionsdata"),
    "QueriesProbe": ("QueriesProbe", "QueriesProbe.actionsdata"),
    "AssistantSchemasProbe": ("AssistantSchemasProbe", "AssistantSchemasProbe.actionsdata"),
    "ResolversProbe": ("ResolversProbe", "ResolversProbe.actionsdata"),
    "PackageProbe": ("PackageProbe", "PackageProbe.actionsdata"),
    "DefaultsProbe": ("DefaultsProbe", "DefaultsProbe.actionsdata"),
    "ShortcutsProbe": ("ShortcutsProbe", "ShortcutsProbe.actionsdata"),
    "ShortcutOptionsProbe": ("ShortcutOptionsProbe", "ShortcutOptionsProbe.actionsdata"),
    "AppNamesProbe": ("AppNamesProbe", "AppNamesProbe.actionsdata"),
}
# App Shortcuts probes whose strings data and compressed phrase model are checked in too.
SHORTCUTS = {"ShortcutsProbe", "ShortcutOptionsProbe"}
# Probes with an Info.plist and localized string tables in a folder named after them.
RESOURCES = {"AppNamesProbe"}
# App Shortcuts probes whose training the Linux replay compares with Xcode's.
TRAINED = SHORTCUTS | RESOURCES | {"DataApp"}
# Probes that build for a device, whose SDK has frameworks the simulator's lacks.
DEVICE = {"SchemasProbe", "AssistantSchemasProbe"}
# Probes Xcode must refuse to build, each with the error it must report. The capture records
# what this Xcode named in its errors, for the replay to check against the extractor's own.
REJECTED = {
    "ContentTypesRejected": re.compile(r"Could not determine the identifier of '\.(\w+)'"),
    "ComputedDeprecationRejected": re.compile(r"(Expected 'IntentDeprecation' to be provided a text and/or replaced by symbol)"),
}

def capture(*args):
    return subprocess.check_output(args, text=True).strip()


def save_json(path, value):
    path.write_text(json.dumps(value, indent=2, sort_keys=True) + "\n")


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


def decompress(path):
    data = path.read_bytes()
    library = ctypes.CDLL("/usr/lib/libcompression.dylib")
    decode = library.compression_decode_buffer
    decode.restype = ctypes.c_size_t
    decode.argtypes = [ctypes.c_void_p, ctypes.c_size_t, ctypes.c_void_p, ctypes.c_size_t,
                       ctypes.c_void_p, ctypes.c_int]
    output = ctypes.create_string_buffer(8 * 1024 * 1024)
    count = decode(output, len(output), data, len(data), None, 0x801)  # COMPRESSION_LZFSE
    if not count:
        raise RuntimeError("libcompression could not decode the native phrase model")
    return output.raw[:count]


def export_training(product, dest):
    """The product's App Shortcuts training inputs and Xcode's training outputs, for the replay."""
    dest.mkdir(parents=True, exist_ok=True)
    shutil.copy2(product / "Info.plist", dest / "Info.plist")
    # Each language's string tables, and the model Xcode trained for a localized app.
    for folder in sorted(product.glob("*.lproj")):
        shutil.copytree(folder, dest / folder.name)
    metadata = product / "Metadata.appintents"
    (dest / "Metadata.appintents").mkdir()
    for name in ("extract.actionsdata", "version.json", "root.ssu.yaml"):
        shutil.copy2(metadata / name, dest / "Metadata.appintents" / name)
    if (metadata / "nlu").is_dir():
        shutil.copytree(metadata / "nlu", dest / "Metadata.appintents/nlu")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--only", choices=[*PROBES, *REJECTED])
    parser.add_argument("--export-registration", type=Path,
                        help="export fresh complete registrations and compiler inputs for Linux replay, without updating fixtures")
    args = parser.parse_args()
    developer = Path(os.environ.get("DEVELOPER_DIR") or capture("xcode-select", "-p"))
    sweetpad = HERE.parents[2] / "target/debug/sweetpad"
    if args.export_registration:
        args.export_registration.mkdir(parents=True, exist_ok=True)
        save_json(args.export_registration / "sdk.json", {
            "version": capture("xcrun", "--sdk", "iphoneos", "--show-sdk-version"),
            "xcode": capture("xcodebuild", "-version"),
            # Xcode numbers file content types from the build Mac's own UTType table.
            "macos": capture("sw_vers", "-productVersion"),
        })
    outputs = {}
    with tempfile.TemporaryDirectory(prefix="sweetpad-appintents-oracle-") as tmp:
        work = Path(tmp)
        (work / "Host.swift").write_text('import SwiftUI\n@main struct ProbeApp: App { var body: some Scene { WindowGroup { Text("Metadata") } } }\n')
        spec = {"name": "AppIntentsOracle", "options": {"deploymentTarget": {"iOS": "18.0"}}, "targets": {}}
        modules = {**{source: module for source, (module, _) in PROBES.items()}, **{source: source for source in REJECTED}}
        for source, module in modules.items():
            spec["targets"][module] = {"type": "application", "platform": "iOS",
                "sources": [{"path": str(HERE / f"{source}.swift")}, {"path": "Host.swift"}],
                "settings": {"base": {"GENERATE_INFOPLIST_FILE": "YES", "SWIFT_VERSION": "6.0", "SWIFT_EMIT_LOC_STRINGS": "YES",
                    "PRODUCT_BUNDLE_IDENTIFIER": f"dev.sweetpad.{module}"}}}
            if source in RESOURCES:
                # Xcode merges this Info.plist into the one it generates.
                spec["targets"][module]["sources"].append({"path": str(HERE / source), "excludes": ["Info.plist"]})
                spec["targets"][module]["settings"]["base"]["INFOPLIST_FILE"] = str(HERE / source / "Info.plist")
        save_json(work / "project.json", spec)
        subprocess.run(["xcodegen", "generate", "--spec", str(work / "project.json"), "--project", str(work)], check=True)
        derived = work / "DerivedData"

        def build(module):
            platform = "iOS" if module in DEVICE else "iOS Simulator"
            command = [str(sweetpad), "build", "--developer-dir", str(developer),
                "--project", str(work / "AppIntentsOracle.xcodeproj"), "--scheme", module,
                "--destination", f"generic/platform={platform}", "--json", "--non-interactive",
                "--", "-derivedDataPath", str(derived), "ARCHS=arm64", "ONLY_ACTIVE_ARCH=YES", "CODE_SIGNING_ALLOWED=NO"]
            result = subprocess.run(command, capture_output=True, text=True)
            sdk = "iphoneos" if module in DEVICE else "iphonesimulator"
            objects = derived / f"Build/Intermediates.noindex/AppIntentsOracle.build/Debug-{sdk}/{module}.build"
            return result, objects / "Objects-normal/arm64"

        for source, error in REJECTED.items():
            if args.only and source != args.only:
                continue
            result, objects = build(source)
            rejected = sorted(set(error.findall(result.stdout + result.stderr)))
            if not result.returncode or not rejected:
                raise RuntimeError(f"{source}: expected Xcode to fail with '{error.pattern}'\n" + result.stdout + result.stderr)
            values = json.loads((objects / f"{source}.swiftconstvalues").read_text())
            normalize_paths(values)
            if args.export_registration:
                dest = args.export_registration / source
                dest.mkdir(parents=True, exist_ok=True)
                save_json(dest / f"{source}.swiftconstvalues", values)
                save_json(dest / "rejected.json", rejected)
            else:
                outputs[f"{source}.swiftconstvalues"] = json.dumps(values, indent=2, sort_keys=True).encode() + b"\n"
                outputs[f"{source}.json"] = json.dumps(rejected, indent=2).encode() + b"\n"
        for source, (module, expected) in PROBES.items():
            if args.only and source != args.only:
                continue
            result, objects = build(module)
            if result.returncode:
                raise RuntimeError(result.stdout + result.stderr)
            report = json.loads(result.stdout)
            if not report.get("data", {}).get("built"):
                raise RuntimeError(result.stdout + result.stderr)
            constants = objects / f"{source}.swiftconstvalues"
            metadata = Path(report["data"]["productPath"]) / "Metadata.appintents"
            if args.export_registration:
                dest = args.export_registration / source
                dest.mkdir(parents=True, exist_ok=True)
                for path in sorted(objects.glob("*.swiftconstvalues")):
                    values = json.loads(path.read_text())
                    normalize_paths(values)
                    save_json(dest / path.name, values)
                for name in ("extract.actionsdata", "version.json", "extract.packagedata"):
                    if (metadata / name).exists():
                        save_json(dest / name, json.loads((metadata / name).read_text()))
                if source in TRAINED:
                    export_training(Path(report["data"]["productPath"]), dest / "product")
                continue
            values = json.loads(constants.read_text())
            normalize_paths(values)
            outputs[f"{source}.swiftconstvalues"] = json.dumps(values, indent=2, sort_keys=True).encode() + b"\n"
            if expected is None:
                continue
            if expected.endswith(".actions.json"):
                # The probe's actions only: the metadata under test.
                actions = json.loads((metadata / "extract.actionsdata").read_text())["actions"]
                outputs[expected] = json.dumps(actions, indent=2, sort_keys=True).encode() + b"\n"
            elif source == "ResultProtocols":
                registration = json.loads((metadata / "extract.actionsdata").read_text())
                outputs[expected] = json.dumps(registration, indent=2, sort_keys=True).encode() + b"\n"
            else:
                outputs[expected] = (metadata / "extract.actionsdata").read_bytes()
            if source in SHORTCUTS:
                strings = json.loads((objects / "ExtractedAppShortcutsMetadata.stringsdata").read_text())
                normalize_paths(strings)
                outputs[f"{source}.stringsdata"] = json.dumps(strings, indent=2, sort_keys=True).encode() + b"\n"
                outputs[f"{source}.nlu"] = (metadata / "nlu/nlu.lzfse").read_bytes()
                outputs[f"{source}.ssu.yaml"] = (metadata / "root.ssu.yaml").read_bytes()
            if source in RESOURCES:
                outputs[f"{source}.ssu.yaml"] = (metadata / "root.ssu.yaml").read_bytes()
                for model in sorted(Path(report["data"]["productPath"]).glob("*.lproj/nlu.appintents/nlu.lzfse")):
                    outputs[f"{source}.{model.parent.parent.stem}.nlu"] = model.read_bytes()
            if source == "DataApp":
                strings = json.loads((objects / "ExtractedAppShortcutsMetadata.stringsdata").read_text())
                normalize_paths(strings)
                outputs["Shortcuts.stringsdata"] = json.dumps(strings, indent=2, sort_keys=True).encode() + b"\n"
                outputs["DataApp.nlu"] = decompress(metadata / "nlu/nlu.lzfse")
                outputs["root.ssu.yaml"] = (metadata / "root.ssu.yaml").read_bytes()
                outputs["version.json"] = (metadata / "version.json").read_bytes()
    for name, data in outputs.items():
        (HERE / name).write_bytes(data)


if __name__ == "__main__":
    main()
