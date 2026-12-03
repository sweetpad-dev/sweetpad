"""Write the Apple Intelligence schema table the extractor registers schemas from.

Xcode reads each schema's name, version, Spotlight keys and update target from the build Mac's
AppIntentSchemas catalog, not from the SDK. This script reads that catalog for the schemas the
SDK declares and writes `src/cli/appintents/metadata/schemas.rs`.

usage: schema_catalog.py [--catalog PATH] [--interface PATH]
"""
import argparse
import json
import re
import sqlite3
import subprocess
from pathlib import Path

HERE = Path(__file__).resolve().parent
OUTPUT = HERE.parents[1] / "src/cli/appintents/metadata/schemas.rs"
CATALOG = Path("/System/Library/PrivateFrameworks/AppIntentSchemas.framework/Resources/AppIntentSchemas.sqlite")
TABLES = {"intent": "intentSchema", "entity": "entitySchema", "enum": "enumSchema"}


def sdk_schemas(interface):
    """Each `AppSchema` member the SDK declares: (kind, domain, member, catalog id, deprecated)."""
    text = interface.read_text()
    domains = {}
    for prop, kind in re.findall(r"public static var (\w+): some AppIntents::AppSchema\.AppIntents::(\w+?)(?:Intent|Entity|Enum) \{", text):
        domains.setdefault(kind, prop)
    extension = re.compile(r"((?:@available\([^)]*\)\s*\n)*)extension AppIntents::AppSchema\.AppIntents::(\w+?)(Intent|Entity|Enum) \{\n(.*?)\n\}\n", re.S)
    member = re.compile(r"((?:\s*@available\([^)]*\)\n)*)\s*@_alwaysEmitIntoClient public var (\w+): some [\w:.]+ \{\n\s*get \{\n\s*AppSchema\.(?:Intent|Entity|Enum)\(\"(\w+)\"\)")
    result = []
    for extension_availability, domain_kind, kind, body in extension.findall(text):
        for availability, name, identifier in member.findall(body):
            deprecated = "deprecated" in availability + extension_availability
            result.append((kind.lower(), domains[domain_kind], name, identifier, deprecated))
    return sorted(set(result), key=lambda s: (s[1], s[2]))


def latest(db, table, identifier, columns):
    """A catalog row's columns at the schema's newest version."""
    return db.execute(f"select {columns} from {table} where id=? order by cast(versionMajor as int) desc, "
                      "cast(versionMinor as int) desc, cast(versionPatch as int) desc", (identifier,)).fetchone()


def interface_path(given):
    if given:
        return given
    sdk = Path(subprocess.check_output(["xcrun", "--sdk", "iphoneos", "--show-sdk-path"], text=True).strip())
    return sdk / "System/Library/Frameworks/AppIntents.framework/Modules/AppIntents.swiftmodule/arm64e-apple-ios.swiftinterface"


def schema_default(kind):
    """The default a schema parameter declares, looking through optionals."""
    (name, value), = [(k, v) for k, v in kind.items()]
    if name == "optional":
        return schema_default(value["_0"])
    return value.get("default") if isinstance(value, dict) else None


def rust_string(value):
    return json.dumps(value)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--catalog", type=Path, default=CATALOG)
    parser.add_argument("--interface", type=Path)
    args = parser.parse_args()
    interface = interface_path(args.interface)
    db = sqlite3.connect(f"file:{args.catalog}?mode=ro", uri=True)
    rows = []
    for kind, domain, member, identifier, _ in sdk_schemas(interface):
        # Xcode registers a schema's first catalog version, even where it requires a newer one's
        # properties: `photos.asset` registers 1.0.0 and needs 1.1.0's.
        record = db.execute(f"select versionMajor, versionMinor, versionPatch from {TABLES[kind]} where id=? order by "
                            "cast(versionMajor as int), cast(versionMinor as int), cast(versionPatch as int)", (identifier,)).fetchone()
        if record is None:
            raise SystemExit(f"{domain}.{member} ({identifier}) is not in {args.catalog}")
        version = ".".join(str(part) for part in record)
        keys, updates, defaults = [], "", []
        if kind == "entity":
            properties, = latest(db, "entitySchema", identifier, "_properties")
            keys = [(p["name"], p["indexingKey"]) for p in json.loads(properties or "[]") if p.get("indexingKey")]
        if kind == "intent":
            parameters, = db.execute("select _parameters from intentSchema where id=?", (identifier,)).fetchone()
            defaults = [(p["name"], json.dumps(default)) for p in json.loads(parameters or "[]") if (default := schema_default(p["type"])) is not None]
            protocols, = db.execute("select _systemProtocols from intentSchema where id=?", (identifier,)).fetchone()
            for protocol in json.loads(protocols or "[]"):
                if "schema" in protocol:
                    updates = protocol["schema"]["wrapper"]["id"]
        key_list = ", ".join(f"({rust_string(n)}, {rust_string(k)})" for n, k in keys)
        default_list = ", ".join(f"({rust_string(n)}, {rust_string(d)})" for n, d in defaults)
        rows.append(f"    Schema {{ kind: SchemaKind::{kind.capitalize()}, domain: {rust_string(domain)}, member: {rust_string(member)}, "
                    f"name: {rust_string(identifier)}, version: {rust_string(version)}, spotlight_keys: &[{key_list}], "
                    f"updates: {rust_string(updates)}, defaults: &[{default_list}] }},")
    OUTPUT.write_text(
        "// Generated by fixtures/appintents/schema_catalog.py from the build Mac's AppIntentSchemas catalog.\n"
        "// Do not edit by hand.\n\n"
        "use super::schema::{Schema, SchemaKind};\n\n"
        "/// Every Apple Intelligence schema the iOS SDK declares, as the catalog defines it.\n"
        "#[rustfmt::skip]\n"
        "pub(super) const SCHEMAS: &[Schema] = &[\n" + "\n".join(rows) + "\n];\n")
    print(f"{len(rows)} schemas written to {OUTPUT}")


if __name__ == "__main__":
    main()
