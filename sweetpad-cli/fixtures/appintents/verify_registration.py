#!/usr/bin/env python3
"""Replay fresh Xcode probe registrations and verify the SDK checklist's diagnostics."""

import argparse
from copy import deepcopy
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE.parents[2] / "sweetpad-lib/ci"))
from bundle_comparison import differences, normalize_registration
from regen import PROBES
from sdk_coverage import BASELINE, CONTENT_TYPES, checklist, content_types, reviewed_baseline, version_number


def read(path):
    return json.loads(path.read_text())


def equal(label, expected, actual):
    delta = differences(expected, actual)
    if delta:
        raise ValueError(f"{label}: {len(delta)} differences\n" + json.dumps(delta[:12], indent=2))


def extract(binary, work, constants, module, version, expected_error=None):
    work.mkdir()
    listing = work / "inputs"
    listing.write_text("".join(str(path.resolve()) + "\n" for path in constants))
    # The probes' Swift sources, which the AssistantSchemas macros are read from.
    sources = work / "sources"
    sources.write_text("".join(f"{path}\n" for path in sorted(HERE.glob("*.swift"))))
    result = subprocess.run(["appintentsmetadataprocessor", "--compile-time-extraction", "--module-name", module,
                             "--bundle-identifier", "dev.sweetpad." + module, "--xcode-version", version,
                             "--output", str(work), "--swift-const-vals-list", str(listing),
                             "--source-file-list", str(sources)],
                            executable=binary, capture_output=True, text=True)
    metadata = work / "Metadata.appintents"
    if expected_error is None:
        if result.returncode:
            raise ValueError(f"{module}: {result.stderr}")
    elif result.returncode != 1 or expected_error not in result.stderr or metadata.exists():
        raise ValueError(f"{work.name}: expected '{expected_error}' and no registration, "
                         f"got exit {result.returncode}: {result.stderr}")
    return metadata


def compare_capture(capture, work, binary, module):
    version = read(capture / "version.json")
    native = read(capture / "extract.actionsdata")
    output = extract(binary, work, sorted(capture.glob("*.swiftconstvalues")), module, version["toolsVersion"])
    actual = read(output / "extract.actionsdata")
    if native["generator"]["name"] != "xcode-tools" or actual["generator"]["name"] != "sweetpad":
        raise ValueError(f"{module}: unexpected registration generators")
    equal(module + "/extract.actionsdata", normalize_registration(native), normalize_registration(actual))
    equal(module + "/version.json", version, read(output / "version.json"))
    package = capture / "extract.packagedata"
    if package.exists() or (output / "extract.packagedata").exists():
        equal(module + "/extract.packagedata", read(package), read(output / "extract.packagedata"))
    return len(native["actions"])


def verify_no_effect(registration):
    actions = registration["actions"]
    # Only type identity differs between these two native Swift declarations.
    identity = {"identifier", "fullyQualifiedTypeName", "mangledTypeName", "mangledTypeNameV2"}
    pair = [{k: v for k, v in actions[name].items() if k not in identity}
            for name in ("ConfirmProbe", "PromptProbe")]
    equal("native requestValueDialog control", *map(normalize_registration, pair))


def verify_diagnostics(captures, work, binary):
    version = read(captures / "ResultProtocols/version.json")["toolsVersion"]

    def run_case(tag, declarations, error):
        path = work / (tag + ".swiftconstvalues")
        path.write_text(json.dumps(declarations))
        extract(binary, work / tag, [path], "ResultProtocols", version, error)

    # Exercise the argument-label guard separately from Swift overload resolution.
    # Each row classified Diagnostic must still reject that exact option.
    options = [k.removeprefix("parameter.") for k, status in checklist().items()
               if k.startswith("parameter.") and status == "Diagnostic"]
    base = next(t for t in read(captures / "ResultProtocols/ResultProtocols.swiftconstvalues")
                if t["typeName"].endswith(".ConfirmProbe"))
    for label in options:
        intent = deepcopy(base)
        param = next(p for p in intent["properties"] if p["label"] == "text")
        param["propertyWrappers"][0]["arguments"].append({"label": label, "valueKind": "RawLiteral", "value": "1"})
        run_case(label, [intent], f"unsupported App Intents parameter option '{label}'")
    return len(options)


# Probes whose registration depends on the build Mac's macOS as well as Xcode. Xcode numbers file
# content types from the host's UTType table, which macOS 27 adds .markdown to, and reads schema
# names, versions and Spotlight keys from the host's App Intents schema catalog. The extractor
# matches Xcode 26 on macOS 26 and Xcode 27 on macOS 27.
HOST_DEPENDENT = ("ContentTypesProbe", "SchemasProbe", "AssistantSchemasProbe")


def xcode26(build):
    """Whether an Xcode build number is Xcode 26's, by the extractor's own rule."""
    return re.match(r"17[A-Z]", build) is not None


def verify_rejected_content_types(captures, work, binary):
    """Xcode names exactly the listed UTType constants the extractor rejects, and the extractor stops on each."""
    source = "ContentTypesRejected"
    types = read(captures / source / f"{source}.swiftconstvalues")
    native = read(captures / source / "rejected.json")
    version = read(captures / "ContentTypesProbe/version.json")["toolsVersion"]
    column = 2 if xcode26(version) else 3
    rows = content_types(CONTENT_TYPES.read_text())

    def listing(declarations):
        for declaration in declarations:
            for member in declaration.get("properties", []):
                if member["label"] == "supportedContentTypes":
                    return member
        raise ValueError(f"{source}: no supportedContentTypes")

    listed = [item["value"]["memberLabel"] for item in listing(types)["value"]]
    equal(f"{source}/rejected constants", sorted(m for m in listed if not rows[m][column]), native)
    # The processor stops at the first rejection, so check each constant on its own.
    for member in native:
        isolated = deepcopy(types)
        property_ = listing(isolated)
        property_["value"] = [i for i in property_["value"] if i["value"]["memberLabel"] == member]
        path = work / f"{source}-{member}.swiftconstvalues"
        path.write_text(json.dumps(isolated))
        extract(binary, work / f"{source}-{member}", [path], source, version, f"unsupported content type 'UTType.{member}'")
    return len(native)


def verify_rejected_deprecation(captures, work, binary):
    """Xcode fails the build on each computed deprecation message, and the extractor stops on each."""
    source = "ComputedDeprecationRejected"
    equal(f"{source}/Xcode errors", ["Expected 'IntentDeprecation' to be provided a text and/or replaced by symbol"],
          read(captures / source / "rejected.json"))
    version = read(captures / "IntentProtocolsProbe/version.json")["toolsVersion"]
    for intent in read(captures / source / f"{source}.swiftconstvalues"):
        name = intent["typeName"].removeprefix(source + ".")
        if not name.endswith("Probe"):
            continue
        path = work / f"{source}-{name}.swiftconstvalues"
        path.write_text(json.dumps([intent]))
        extract(binary, work / f"{source}-{name}", [path], source, version,
                f"intent '{name}' has a computed deprecation message")


def registration_fingerprints(captures, build):
    fingerprints = {}
    for source in PROBES:
        capture = captures / source
        version = read(capture / "version.json")
        equal(f"{source}/toolsVersion", build, version.get("toolsVersion"))
        # Compare the build identifier literally in the replay. Allow its value
        # to advance when comparing native captures from different Xcode builds.
        version["toolsVersion"] = "<Xcode build>"
        documents = {
            "version.json": version,
            "extract.actionsdata": normalize_registration(read(capture / "extract.actionsdata")),
        }
        content = json.dumps(documents, sort_keys=True, separators=(",", ":")).encode()
        fingerprints[source] = hashlib.sha256(content).hexdigest()
    return fingerprints


def verify(captures, binary, update=False):
    toolchain = read(captures / "sdk.json")
    sdk = toolchain["version"]
    compare_baseline = version_number(sdk) >= version_number(BASELINE)
    build = toolchain["xcode"].splitlines()[-1].removeprefix("Build version ")
    with tempfile.TemporaryDirectory(prefix="sweetpad-intents-replay-") as tmp:
        work = Path(tmp)
        total = 0
        failures = []
        host = toolchain.get("macos", "an unrecorded version")
        wanted = "26" if xcode26(build) else "27"
        wrong_host = host.split(".")[0] != wanted
        if wrong_host:
            failures.append(f"{', '.join(HOST_DEPENDENT)} were captured on macOS {host}. Their registration "
                            f"depends on the build Mac, so capture them with this Xcode on macOS {wanted}.")
        for source, (module, expected) in PROBES.items():
            if expected is None or (source in HOST_DEPENDENT and wrong_host):
                continue
            if compare_baseline:
                native = read(captures / source / "extract.actionsdata")
                baseline = read(HERE / expected)
                if expected.endswith(".actions.json"):
                    native, baseline = {"actions": native["actions"]}, {"actions": baseline}
                try:
                    equal(source + "/Xcode baseline", normalize_registration(baseline), normalize_registration(native))
                except ValueError as error:
                    failures.append(str(error))
            try:
                count = compare_capture(captures / source, work / source, binary, module)
            except (ValueError, OSError) as error:
                failures.append(str(error))
                continue
            total += count
            print(f"{source}: {count} actions; complete registration and version match")
        try:
            verify_no_effect(read(captures / "ResultProtocols/extract.actionsdata"))
        except ValueError as error:
            failures.append(str(error))
        try:
            labels = verify_diagnostics(captures, work, binary)
        except ValueError as error:
            failures.append(str(error))
        try:
            rejected = verify_rejected_content_types(captures, work, binary)
        except (ValueError, OSError, KeyError) as error:
            failures.append(f"content type rejections: {error!r}")
        try:
            verify_rejected_deprecation(captures, work, binary)
        except (ValueError, OSError) as error:
            failures.append(f"deprecation rejection: {error!r}")
        try:
            fingerprints = registration_fingerprints(captures, build)
            if not update:
                baseline = reviewed_baseline(sdk, "registration.json", HERE)
                equal(f"Native registration changed since {baseline.name}", read(baseline), fingerprints)
        except ValueError as error:
            failures.append(str(error))
        if failures:
            raise ValueError("\n\n".join(failures))
        if update:
            (HERE / f"sdk-{sdk}-registration.json").write_text(json.dumps(fingerprints, indent=2, sort_keys=True) + "\n")
        print(f"{total} actions matched; {labels} option diagnostics "
              f"and {rejected} rejected UTType constants and the rejected deprecation passed")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("captures", type=Path)
    parser.add_argument("--sweetpad", type=Path, default=HERE.parents[2] / "target/debug/sweetpad")
    parser.add_argument("--update-registrations", action="store_true", help="record reviewed native registration fingerprints")
    args = parser.parse_args()
    verify(args.captures, args.sweetpad.resolve(), args.update_registrations)
