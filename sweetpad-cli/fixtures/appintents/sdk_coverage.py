#!/usr/bin/env python3
"""Check the selected iOS SDK against the versioned registration checklist."""

import argparse
from collections import defaultdict
import difflib
import hashlib
import json
from pathlib import Path
import re
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
BASELINE = "27.2"
CHECKLIST = HERE / f"sdk-{BASELINE}.md"
EXAMPLES = {"result.OpensIntent+ProvidesDialog", "result.OpensIntent+ShowsSnippetView", "summary.table"}
# Source forms of classified declarations whose registration depends on a value the compiler
# capture does not hold as a constant.
FORMS = {"form.computedDeprecationMessage", "form.computedIntentClassName"}
SCHEMA_KIND = re.compile(r"(\w+?)(Intent|Entity|Enum)")
CONTENT_TYPES = HERE.parents[1] / "src/cli/appintents/metadata/content_types.rs"


def checklist():
    rows = {}
    for line in CHECKLIST.read_text().splitlines():
        if not line.startswith("| `"):
            continue
        name, status, evidence = [c.strip() for c in line.strip("|").split("|")]
        name = name.strip("`")
        links = re.findall(r"\[[^\]]+\]\(([^)]+)\)", evidence)
        if (name in rows or status not in {"Match", "Diagnostic", "No effect"} or not links
                or not all((HERE / link.split("#")[0]).is_file() for link in links)):
            raise ValueError(f"Invalid or duplicate checklist entry: {line}")
        rows[name] = status
    return rows


def inventory(graphs):
    symbols = {}
    edges = []
    for graph in graphs:
        for symbol in graph["symbols"]:
            symbols[symbol["identifier"]["precise"]] = symbol
        edges.extend((r["source"], r["target"]) for r in graph["relationships"]
                     if r["kind"] in {"conformsTo", "inheritsFrom"})
    roots = {s["pathComponents"][0]: uid for uid, s in symbols.items()
             if len(s["pathComponents"]) == 1 and s["kind"]["identifier"] == "swift.protocol"}

    def descendants(name):
        found = {roots[name]}
        while True:
            more = {src for src, dst in edges if dst in found} - found
            if not more:
                return found
            found.update(more)

    result_types = descendants("IntentResult")
    summaries = descendants("ParameterSummary") - {roots["ParameterSummary"]}
    aliases = {}
    keys = EXAMPLES | FORMS
    declarations = defaultdict(set)
    # A protocol refining a registered kind can change what Xcode writes for an adopting type,
    # so a new one has to be classified before the extractor ships against its SDK.
    for root in ("AppIntent", "AppEntity", "AppEnum", "EntityQuery"):
        for uid in descendants(root) - {roots[root]}:
            # Types from other modules, such as Never, appear only as relationship endpoints.
            s = symbols.get(uid)
            if s and s["kind"]["identifier"] == "swift.protocol" and not s["pathComponents"][-1].startswith("_"):
                keys.add("protocol." + ".".join(s["pathComponents"]))

    for s in symbols.values():
        p, kind = s["pathComponents"], s["kind"]["identifier"]
        # Each Apple Intelligence schema is a member of a per-domain kind. AssistantSchemas is the
        # older family; it spells every schema the same way AppSchema does.
        domain = len(p) == 3 and p[0] in ("AppSchema", "AssistantSchemas") and SCHEMA_KIND.fullmatch(p[1])
        if domain and kind == "swift.property":
            name, schema_kind = domain.groups()
            keys.add(f"schema.{schema_kind.lower()}.{name[0].lower()}{name[1:]}.{p[2]}")
        elif len(p) == 1 and kind == "swift.macro":
            keys.add("macro." + p[0])

    def record(s):
        path = ".".join(s["pathComponents"])
        signature = "".join(f["spelling"] for f in s["declarationFragments"])
        declarations[path].add(s["identifier"]["precise"] + " " + signature)

    for s in symbols.values():
        p = s["pathComponents"]
        if p[:-1] != ["AppIntent"] or s["kind"]["identifier"] != "swift.typealias":
            continue
        # The first type after '=' is the alias target, before generic constraints.
        target = next((f for f in s["declarationFragments"] if f["kind"] == "typeIdentifier"), None)
        if target and (target.get("preciseIdentifier") in summaries or "ParameterSummary" in target["spelling"]):
            aliases[target["spelling"]] = p[-1]
            keys.add("summary." + p[-1])
            record(s)

    for uid, s in symbols.items():
        kind, p = s["kind"]["identifier"], s["pathComponents"]
        owner, name = p[:-1], p[-1]
        if kind == "swift.protocol" and uid in result_types:
            keys.add("result." + name)
        elif kind == "swift.init" and owner in (["IntentParameter"], ["String", "IntentInputOptions"]):
            family = "parameter" if owner == ["IntentParameter"] else "inputOptions"
            keys.update(f"{family}.{label}" for label in re.findall(r"(\w+):", name))
        elif kind == "swift.enum.case" and owner == ["InputConnectionBehavior"]:
            keys.add("connection." + name)
        elif kind == "swift.enum.case" and owner[:2] == ["String", "IntentInputOptions"]:
            keys.add(".".join(["inputOptions", *p[2:]]))
        elif len(owner) == 1 and owner[0] in aliases and kind == "swift.init":
            if aliases[owner[0]] == "Summary":
                keys.add("summary.Summary" + name.removeprefix("init"))
        elif uid in summaries and kind in {"swift.struct", "swift.enum", "swift.class", "swift.protocol"}:
            keys.add("summary." + aliases.get(name, name))
        else:
            continue
        record(s)
    return keys, declarations


def version_number(version):
    return tuple(map(int, version.split(".")))


def reviewed_baseline(version, suffix, directory):
    versions = {version_number(f.name.split("-")[1]): f for f in directory.glob(f"sdk-*-{suffix}")}
    current = version_number(version)
    candidates = [v for v in versions if v <= current]
    primary = version_number(BASELINE)
    if not candidates or (current >= primary and primary not in versions):
        raise ValueError(f"No reviewed {suffix} baseline for iOS {version}")
    return versions[max(candidates)]


def content_type_forms(graphs):
    """UTType's initializers, the forms a file entity can list besides its constants."""
    return {"contentType." + s["pathComponents"][1] for graph in graphs for s in graph["symbols"]
            if s["pathComponents"][0] == "UTType" and len(s["pathComponents"]) == 2
            and s["kind"]["identifier"] == "swift.init"}


def check(keys, declarations, version, update=False, directory=HERE, export=None):
    rows = checklist()
    newer = version_number(version) >= version_number(BASELINE)
    # Older SDKs can legitimately expose a subset of the most recent checklist.
    errors = [f"Unclassified SDK declaration: {k}" for k in sorted(keys - rows.keys())]
    if newer:
        errors += [f"Checklist declaration missing from SDK: {k}" for k in sorted(rows.keys() - keys)]
    lines = []
    for name, overloads in sorted(declarations.items()):
        digest = hashlib.sha256("\n".join(sorted(overloads)).encode()).hexdigest()[:20]
        lines.append(f"{name}\t{len(overloads)}\t{digest}\n")
    name = f"sdk-{version}-signatures.txt"
    if export:
        export.mkdir(parents=True, exist_ok=True)
        (export / name).write_text("".join(lines))
    if errors:
        raise ValueError("\n".join(errors))
    if update:
        (directory / name).write_text("".join(lines))
    else:
        baseline = reviewed_baseline(version, "signatures.txt", directory)
        previous = baseline.read_text().splitlines(keepends=True)
        if previous != lines:
            diff = difflib.unified_diff(previous, lines, fromfile=baseline.name, tofile=f"iOS {version} SDK")
            raise ValueError("SDK overloads changed. Review the named declarations and their evidence.\n" + "".join(diff))
    statuses = defaultdict(int)
    for key in keys:
        statuses[rows[key]] += 1
    summary = ", ".join(f"{count} {status}" for status, count in sorted(statuses.items()))
    print(f"iOS {version}: {len(keys)} classified entries ({summary}), {sum(map(len, declarations.values()))} declarations")


CONTENT_TYPE_ROW = re.compile(r'\(\s*"(\w+)",\s*"([^"]+)",\s*(\d+),\s*(None|Some\(\d+\)),\s*(None|Some\(\d+\)),?\s*\)')


def content_types(table):
    """The extractor's UTType rows: member to (identifier, iOS major if newer than 26, Xcode 26 index, current index)."""
    def index(value):
        return None if value == "None" else int(value.removeprefix("Some(").removesuffix(")"))
    return {member: (uti, int(since), index(xcode26), index(current))
            for member, uti, since, xcode26, current in CONTENT_TYPE_ROW.findall(table)}


def sdk_content_types(graphs):
    """UTType's static members in the SDK, each with the iOS major that introduced it."""
    members = {}
    for graph in graphs:
        for s in graph["symbols"]:
            path = s["pathComponents"]
            if len(path) == 2 and path[0] == "UTType" and s["kind"]["identifier"] == "swift.type.property":
                members[path[1]] = next((a["introduced"]["major"] for a in s.get("availability", [])
                                         if a.get("domain") == "iOS" and "introduced" in a), 0)
    return members


def check_content_types(members, table, version):
    # Building ContentTypesProbe checks Xcode's own numbering. This check catches a constant an
    # SDK adds, so it is mapped against Xcode before the extractor ships against that SDK.
    rows = content_types(table)
    major = version_number(version)[0]
    expected = {m for m, (_, since, _, _) in rows.items() if since <= major}
    errors = [f"UTType.{m} is not in the extractor's content type table" for m in sorted(members.keys() - expected)]
    errors += [f"UTType.{m} is missing from the iOS {version} SDK" for m in sorted(expected - members.keys())]
    errors += [f"UTType.{m} is iOS {members[m]} in the SDK; the table says {rows[m][1] or 'iOS 26 or earlier'}"
               for m in sorted(expected & members.keys()) if (members[m] if members[m] > 26 else 0) != rows[m][1]]
    if errors:
        raise ValueError("UTType constants changed. Map them against Xcode with ContentTypesProbe.\n" + "\n".join(errors))
    print(f"iOS {version}: {len(members)} UTType constants classified")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--update-signatures", action="store_true", help="record reviewed overloads for the selected SDK")
    parser.add_argument("--export-signatures", type=Path, help="export this SDK's declaration inventory for review")
    args = parser.parse_args()
    sdk = subprocess.check_output(["xcrun", "--sdk", "iphoneos", "--show-sdk-path"], text=True).strip()
    version = subprocess.check_output(["xcrun", "--sdk", "iphoneos", "--show-sdk-version"], text=True).strip()
    with tempfile.TemporaryDirectory(prefix="sweetpad-intents-sdk-") as tmp:
        path = Path(tmp)
        for module in ("AppIntents", "UniformTypeIdentifiers"):
            (path / module).mkdir()
            subprocess.run(["xcrun", "--sdk", "iphoneos", "swift-symbolgraph-extract", "-module-name", module,
                            "-target", f"arm64-apple-ios{version}", "-sdk", sdk, "-minimum-access-level", "public",
                            "-output-dir", str(path / module)], check=True)

        def graphs(module):
            return [json.loads(f.read_text()) for f in sorted((path / module).glob("*.symbols.json"))]
        keys, declarations = inventory(graphs("AppIntents"))
        keys |= content_type_forms(graphs("UniformTypeIdentifiers"))
        check(keys, declarations, version, args.update_signatures, export=args.export_signatures)
        check_content_types(sdk_content_types(graphs("UniformTypeIdentifiers")), CONTENT_TYPES.read_text(), version)

if __name__ == "__main__":
    main()
