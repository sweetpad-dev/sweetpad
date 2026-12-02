"""Write SchemasProbe.swift: one app type adopting each Apple Intelligence schema the SDK declares.

Each type takes its members' names and types from the build Mac's AppIntentSchemas catalog, so
Xcode accepts it as the schema's adoption and registers every schema the extractor encodes.
Entities a schema refers to but the SDK does not declare become plain app entities.

usage: schema_probe.py [--catalog PATH] [--interface PATH]
"""
import argparse
import json
import keyword
import sqlite3
from pathlib import Path

from schema_catalog import CATALOG, interface_path, latest, sdk_schemas

HERE = Path(__file__).resolve().parent
OUTPUT = HERE / "SchemasProbe.swift"
SWIFT_KEYWORDS = {"default", "repeat", "case", "class", "func", "in", "is", "return", "switch", "where", "while", "for",
                  "if", "import", "init", "let", "var", "self", "Type", "protocol", "struct", "enum", "extension",
                  "operator", "internal", "public", "private", "static", "subscript", "throws", "true", "false", "nil",
                  "as", "do", "else", "guard", "try"}
# The catalog numbers an entity schema's system protocols.
ENTITY_PROTOCOLS = {0: "FileEntity", 1: "UniqueAppEntity", 2: "URLRepresentableEntity", 3: "IndexedEntity"}
VALUE_TYPES = {"string": "String", "attributedString": "AttributedString", "int": "Int", "double": "Double",
               "bool": "Bool", "date": "Date", "url": "URL", "file": "IntentFile", "person": "IntentPerson",
               "duration": "Measurement<UnitDuration>", "placeDescriptor": "PlaceDescriptor",
               "dateComponents": "DateComponents", "recurrenceRule": "Calendar.RecurrenceRule",
               "stringSearchCriteria": "StringSearchCriteria", "linkMetadata": "LinkMetadata",
               "sceneDescriptor": "SemanticContentDescriptor"}
INTENT_PROTOCOLS = [("open", "OpenIntent"), ("delete", "DeleteIntent"), ("search", "ShowInAppSearchResultsIntent"),
                    ("audioStarting", "AudioPlaybackIntent"), ("audioRecording", "AudioRecordingIntent")]
# Union cases Xcode 27's schema macro rejects although the catalog lists them.
REJECTED_CASE_ENTITIES = ("CallGroup", "ConversationEntity")


def field(name):
    return f"`{name}`" if name in SWIFT_KEYWORDS or keyword.iskeyword(name) else name


def type_name(identifier):
    return "S" + identifier


class Probe:
    def __init__(self, db, schemas):
        self.db = db
        self.schemas = {identifier: (domain, member) for _, domain, member, identifier, _ in schemas}
        self.declarations = {}
        self.order = []

    def macro(self, kind, identifier):
        if identifier not in self.schemas:
            return ""
        domain, member = self.schemas[identifier]
        return f"@{ {'intent': 'AppIntent', 'entity': 'AppEntity', 'enum': 'AppEnum'}[kind]}(schema: .{domain}.{member})\n"

    def add(self, identifier, source):
        if identifier not in self.declarations:
            self.declarations[identifier] = None
            self.declarations[identifier] = source()
            self.order.append(identifier)
        return type_name(identifier)

    def swift(self, value_type):
        (kind, value), = [(k, v) for k, v in value_type.items() if k != "default"]
        inner = value.get("_0", value) if isinstance(value, dict) else value
        if kind == "optional":
            return self.swift(inner) + "?"
        if kind == "array":
            return "[" + self.swift(inner) + "]"
        if kind == "set":
            return "Set<" + self.swift(inner) + ">"
        if kind == "entity":
            return self.entity(inner)
        if kind == "enum":
            return self.enum(inner)
        if kind == "unionSchema":
            return self.union(inner)
        if kind not in VALUE_TYPES:
            raise SystemExit(f"no Swift type for catalog value type '{kind}'")
        return VALUE_TYPES[kind]

    def enum(self, schema):
        identifier = schema["id"]

        def source():
            cases = [c["_name"] for c in schema.get("_cases") or []] or ["first", "second"]
            names = ", ".join(f'.{field(c)}: "{c}"' for c in cases)
            return (f"{self.macro('enum', identifier)}enum {type_name(identifier)}: String, AppEnum {{\n"
                    f"    case {', '.join(field(c) for c in cases)}\n"
                    f"    static let caseDisplayRepresentations: [{type_name(identifier)}: DisplayRepresentation] = [{names}]\n}}\n")
        return self.add(identifier, source)

    def union(self, schema):
        identifier = schema["id"]

        def source():
            cases = [c for c in schema.get("_cases") or []
                     if not any(f'"id": "{i}"' in json.dumps(c["_type"]) for i in REJECTED_CASE_ENTITIES)]
            body = "\n".join(f"    case {field(c['_name'])}({self.swift(c['_type'])})" for c in cases)
            return (f"@UnionValue\nenum {type_name(identifier)} {{\n{body}\n"
                    f"    static let typeDisplayRepresentation: TypeDisplayRepresentation = \"{identifier}\"\n}}\n")
        return self.add(identifier, source)

    def entity(self, schema):
        # An entity of any schema, as `system.open` takes, is one of the app's own.
        identifier = schema.get("id", "AnyItem")
        row = latest(self.db, "entitySchema", identifier, "_properties, _systemProtocols")
        properties, protocols = (json.loads(column or "[]") for column in row) if row else ([], [])

        def source():
            conformances = [ENTITY_PROTOCOLS[p] for p in protocols]
            if "IndexedEntity" not in conformances and "UniqueAppEntity" not in conformances:
                conformances.append("IndexedEntity")
            name = type_name(identifier)
            file = "FileEntity" in conformances
            unique = "UniqueAppEntity" in conformances
            id_type = "FileEntityIdentifier" if file else "String"
            lines = [f"struct {name}: {', '.join(conformances)} {{", f"    static let defaultQuery = {name}Query()"]
            if file:
                lines.append("    static let supportedContentTypes: [UTType] = [.data]")
            if "URLRepresentableEntity" in conformances:
                lines.append('    static var urlRepresentation: URLRepresentation { "https://example.com/\\(.id)" }')
            if identifier not in self.schemas:
                lines.append(f'    static let typeDisplayRepresentation: TypeDisplayRepresentation = "{identifier}"')
            lines.append(f"    var id: {id_type}")
            lines += [f"    var {field(p['name'])}: {self.swift(p['type'])}" for p in properties]
            lines.append(f'    var displayRepresentation: DisplayRepresentation {{ DisplayRepresentation(title: "{identifier}") }}')
            lines.append("}\n")
            if unique:
                lines += [f"struct {name}Query: UniqueAppEntityQuery {{",
                          f"    func uniqueEntity() async throws -> {name} {{ sample() }}", "}"]
            else:
                lines += [f"struct {name}Query: EntityQuery {{",
                          f"    func entities(for identifiers: [{id_type}]) async throws -> [{name}] {{ [] }}", "}"]
            return self.macro("entity", identifier) + "\n".join(lines) + "\n"
        return self.add(identifier, source)

    def intent(self, identifier):
        row = self.db.execute("select _parameters, _systemProtocols, _result from intentSchema where id=?", (identifier,)).fetchone()
        parameters, protocols, result = (json.loads(column) if column else None for column in row)

        def source():
            conformances = [swift for p in protocols or [] for key, swift in INTENT_PROTOCOLS
                            if key in p.get("primitive", {}).get("wrapper", {})] or ["AppIntent"]
            lines = [f"struct {type_name(identifier)}: {', '.join(conformances)} {{"]
            if identifier == "ActivateAssistantIntent":
                lines.append("    static let supportedModes: IntentModes = .foreground")
            lines += [f"    var {field(p['name'])}: {self.swift(p['type'])}" for p in parameters or []]
            returns = f"some ReturnsValue<{self.swift(result)}>" if result else "some IntentResult"
            value = "value: sample()" if result else ""
            lines += [f"    func perform() async throws -> {returns} {{ .result({value}) }}", "}"]
            return self.macro("intent", identifier) + "\n".join(lines) + "\n"
        return self.add(identifier, source)

    def render(self):
        blocks = []
        for identifier in self.order:
            blocks.append(available(self.declarations[identifier]))
        return ("// Generated by schema_probe.py from the build Mac's AppIntentSchemas catalog. Do not edit by hand.\n"
                "import AppIntents\n\n// Xcode 26 compiles the schemas out, and registers this intent alone.\n"
                "struct SchemasProbeIntent: AppIntent {\n    static let title: LocalizedStringResource = \"Schemas\"\n"
                "    func perform() async throws -> some IntentResult { .result() }\n}\n\n#if compiler(>=6.4)\nimport CoreLocation\nimport Foundation\nimport GeoToolbox\n"
                "import LinkPresentation\nimport UniformTypeIdentifiers\n"
                "// Only the device SDK has VisualIntelligence, so regen.py builds this probe for a device.\n"
                "import VisualIntelligence\n\nfunc sample<T>() -> T { fatalError() }\n\n"
                + "\n".join(blocks) + "#endif\n")


def available(source):
    """Marks each top-level type in `source` iOS 27, above its attributes."""
    lines = source.split("\n")
    for index in reversed(range(len(lines))):
        if lines[index].startswith(("struct ", "enum ")):
            start = index
            while start and lines[start - 1].startswith("@"):
                start -= 1
            lines.insert(start, "@available(iOS 27.0, *)")
    return "\n".join(lines)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--catalog", type=Path, default=CATALOG)
    parser.add_argument("--interface", type=Path)
    args = parser.parse_args()
    db = sqlite3.connect(f"file:{args.catalog}?mode=ro", uri=True)
    schemas = sdk_schemas(interface_path(args.interface))
    probe = Probe(db, schemas)
    for kind, _, _, identifier, _ in schemas:
        if kind == "intent":
            probe.intent(identifier)
        elif kind == "entity":
            probe.entity({"id": identifier})
        else:
            cases, = latest(db, "enumSchema", identifier, "_cases")
            probe.enum({"id": identifier, "_cases": json.loads(cases or "[]")})
    OUTPUT.write_text(probe.render())
    print(f"{len(probe.order)} declarations written to {OUTPUT}")


if __name__ == "__main__":
    main()
