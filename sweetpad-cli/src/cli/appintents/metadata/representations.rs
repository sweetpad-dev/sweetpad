use super::schema::{self, Schema, SchemaKind};
use super::{
    RegistrationFormat, Value, argument, array, conforms,
    content_types::{CONTENT_TYPES, constant_index},
    declared_availability, identifier, json, known_protocols, literal, localized, parameters,
    properties, property, text, visibility,
};

/// Entity protocols that register an `{"empty":{}}` entry in `systemProtocolMetadata` (`V2`).
const ENTITY_PROTOCOLS: &[(&str, &str)] = &[
    (
        "FileEntity",
        "com.apple.appintents.entity.PersistentFileIdentifiable",
    ),
    ("IndexedEntity", "com.apple.appintents.entity.Indexed"),
    (
        "OwnershipProvidingEntity",
        "com.apple.appintents.entity.OwnershipProviding",
    ),
    ("SyncableEntity", "com.apple.appintents.entity.Syncable"),
    (
        "URLRepresentableEntity",
        "com.apple.appintents.entity.URLRepresentable",
    ),
    (
        "UniqueAppEntity",
        "com.apple.appintents.entity.SingleEntity",
    ),
];

/// Every `*Entity` protocol in the iOS 27.2 SDK that registration encodes.
const KNOWN_ENTITY_PROTOCOLS: &[&str] = &[
    "AppEntity",
    "FileEntity",
    "IndexedEntity",
    "OwnershipProvidingEntity",
    "SyncableEntity",
    "TransientAppEntity",
    "URLRepresentableEntity",
    "UniqueAppEntity",
    "AssistantSchemaEntity",
    "AssistantEntity",
];

/// Every `*Enum` protocol in the iOS 27.2 SDK that registration encodes.
const KNOWN_ENUM_PROTOCOLS: &[&str] = &[
    "AppEnum",
    "URLRepresentableEnum",
    "AssistantSchemaEnum",
    "AssistantEnum",
];

/// Every `*Query` protocol in the iOS 27.2 SDK that registration encodes.
const KNOWN_QUERY_PROTOCOLS: &[&str] = &[
    "EntityQuery",
    "EnumerableEntityQuery",
    "IndexedEntityQuery",
    "UniqueAppEntityQuery",
    "EntityStringQuery",
    "EntityPropertyQuery",
];

pub(super) fn alias<'a>(value: &'a Value, name: &str) -> Option<&'a str> {
    array(&value["associatedTypeAliases"])
        .iter()
        .find(|a| a["typeAliasName"] == name)
        .map(|a| text(&a["substitutedTypeName"]))
}

fn display(value: &Value) -> Result<Value, String> {
    if value["valueKind"] == "RawLiteral" {
        return Ok(json!({"title":localized(&literal(value)?)}));
    }
    let title = literal(argument(value, "title").ok_or("display representation has no title")?)?;
    let mut result = json!({"title":localized(&title)});
    if let Some(subtitle) = argument(value, "subtitle").filter(|a| a["valueKind"] != "NilLiteral") {
        result["subtitle"] = localized(&literal(subtitle)?);
    }
    if let Some(image) = argument(value, "image").filter(|a| a["valueKind"] != "NilLiteral") {
        if let Some(name) = argument(image, "systemName") {
            result["image"] = json!({"systemImageName":{"_0":literal(name)?}});
            result["imageV2"] = result["image"].clone();
        } else {
            return Err(
                "only system images are supported in App Intents display representations".into(),
            );
        }
    }
    Ok(result)
}

pub(super) fn enumeration(value: &Value, format: RegistrationFormat) -> Result<Value, String> {
    known_protocols(value, "Enum", KNOWN_ENUM_PROTOCOLS, "enum")?;
    let cases = property(value, "caseDisplayRepresentations")
        .ok_or("AppEnum has no constant caseDisplayRepresentations")?;
    if cases["valueKind"] != "Dictionary" {
        return Err("AppEnum caseDisplayRepresentations must be a constant dictionary".into());
    }
    // Xcode identifies each case by its raw value, and lists the cases in declaration order.
    let declared = array(&value["cases"]);
    let mut entries = Vec::new();
    for entry in array(&cases["value"]) {
        let case = text(&entry["key"]["value"]["name"]);
        let position = declared
            .iter()
            .position(|c| c["name"] == case)
            .ok_or_else(|| format!("AppEnum case '{case}' is not declared"))?;
        let raw = declared[position]["rawValue"]
            .as_str()
            .ok_or_else(|| format!("AppEnum case '{case}' has no raw value"))?;
        entries.push((
            position,
            json!({"displayRepresentation":display(&entry["value"])?,"identifier":raw}),
        ));
    }
    entries.sort_by_key(|(position, _)| *position);
    let entries: Vec<Value> = entries.into_iter().map(|(_, entry)| entry).collect();
    let schema = schema::adopted(value, SchemaKind::Enum)?;
    let (title, names) = schema_title(value, schema.is_some(), "AppEnum")?;
    let mut result = json!({
        "assistantDefinedSchemas":schema.map_or(json!([]), |s| s.definition(format)),"availabilityAnnotations":declared_availability(value),"cases":entries,
        "displayTypeName":localized(&title),"effectiveBundleIdentifiers":[],
        "fullyQualifiedTypeName":value["typeName"],"identifier":identifier(value),"isSystem":false,
        "mangledTypeName":value["mangledTypeName"],"mangledTypeNameByBundleIdentifier":{},
        "visibilityMetadata":visibility(),
    });
    if format == RegistrationFormat::Current {
        result["systemProtocolMetadata"] = json!([]);
    }
    extend(&mut result, names);
    Ok(result)
}

pub(super) fn entity(value: &Value, format: RegistrationFormat) -> Result<Value, String> {
    known_protocols(value, "Entity", KNOWN_ENTITY_PROTOCOLS, "entity")?;
    let schema = schema::adopted(value, SchemaKind::Entity)?;
    let (title, names) = schema_title(value, schema.is_some(), "AppEntity")?;
    // A transient entity has no query: its DefaultQuery is the SDK's private placeholder.
    let transient = conforms(value, "TransientAppEntity");
    let mut protocols = Vec::new();
    let mut protocols_v2 = Vec::new();
    for (swift_protocol, protocol) in ENTITY_PROTOCOLS {
        if !conforms(value, swift_protocol) {
            continue;
        }
        protocols.extend([json!(protocol), json!({"empty":{}})]);
        // Only the V2 list carries a file entity's content types.
        let v2 = if *swift_protocol == "FileEntity" {
            json!({"persistentFileIdentifiableEntity":{"supportedContentTypes":file_content_types(value, format)?}})
        } else {
            json!({"empty":{}})
        };
        protocols_v2.extend([json!(protocol), v2]);
    }
    if schema.is_some() {
        // Current Xcode lists the assistant protocol first.
        let assistant = [
            json!("com.apple.appintents.entity.AssistantEntity"),
            json!({"empty":{}}),
        ];
        protocols.splice(0..0, assistant.clone());
        protocols_v2.splice(0..0, assistant);
    }
    let mut result = json!({
        "assistantDefinedSchemas":schema.map_or(json!([]), |s| s.definition(format)),"availabilityAnnotations":declared_availability(value),"displayTypeName":localized(&title),
        "effectiveBundleIdentifiers":[],
        "fullyQualifiedTypeName":value["typeName"],"mangledTypeName":value["mangledTypeName"],
        "mangledTypeNameByBundleIdentifier":{},"properties":[],"requiredCapabilities":[],
        "systemProtocolMetadata":protocols,"systemProtocolMetadataV2":protocols_v2,"transient":transient,
        "typeName":identifier(value),"visibilityMetadata":visibility(),
    });
    extend(&mut result, names);
    if format == RegistrationFormat::Current {
        result["entitySyncMetadata"] =
            json!({"entitySyncType":u8::from(conforms(value, "SyncableEntity"))});
        result["typeSpecificMetadata"] = json!([]);
    }
    if !transient && let Some(query) = alias(value, "DefaultQuery") {
        result["defaultQueryIdentifier"] = json!(query);
    }
    // @Property, @ComputedProperty and @DeferredProperty each store an EntityProperty in `_name`,
    // in declaration order.
    result["properties"] = Value::Array(
        properties(value)
            .iter()
            .filter(|p| {
                text(&p["label"]).starts_with('_')
                    && text(&p["type"]).starts_with("AppIntents.EntityProperty<")
            })
            .cloned()
            .collect(),
    );
    Ok(result)
}

/// A type's display name, and the other names a `TypeDisplayRepresentation` initializer
/// registers. A schema type without one registers an empty name.
fn schema_title(
    value: &Value,
    schema: bool,
    kind: &str,
) -> Result<(String, serde_json::Map<String, Value>), String> {
    match property(value, "typeDisplayRepresentation") {
        Some(title) => type_names(title),
        None if schema => Ok((String::new(), serde_json::Map::new())),
        None => Err(format!("{kind} has no typeDisplayRepresentation")),
    }
}

fn extend(result: &mut Value, names: serde_json::Map<String, Value>) {
    if let Some(object) = result.as_object_mut() {
        object.extend(names);
    }
}

/// A defaulted `numericFormat` and an explicit `numericFormat: nil` capture the same, but Xcode
/// rejects the explicit one and registers the name for the default, so it reads the source.
/// This drops the defaulted argument before extraction.
pub(in crate::cli::appintents) fn resolve_type_names(
    types: &mut [Value],
    sources: &[std::path::PathBuf],
) -> Result<(), String> {
    for value in types {
        let id = identifier(value).to_owned();
        let Some(property) = value["properties"].as_array_mut().and_then(|properties| {
            properties
                .iter_mut()
                .find(|p| p["label"] == "typeDisplayRepresentation" && p["isStatic"] == "true")
        }) else {
            continue;
        };
        let Some(arguments) = property["value"]["arguments"].as_array() else {
            continue;
        };
        let defaulted = arguments
            .iter()
            .any(|a| a["label"] == "numericFormat" && a["valueKind"] == "NilLiteral");
        if property["value"]["type"] != "AppIntents.TypeDisplayRepresentation" || !defaulted {
            continue;
        }
        let line = property["line"]
            .as_u64()
            .and_then(|l| usize::try_from(l).ok());
        let source = schema::source_text(property, sources);
        let written = source
            .as_deref()
            .zip(line)
            .and_then(|(source, line)| initializer_text(source, line))
            .ok_or_else(|| {
                format!(
                    "'{id}' leaves its TypeDisplayRepresentation's numericFormat nil, which Xcode reads from its source, and '{}' can't be read",
                    text(&property["file"])
                )
            })?;
        if !written.contains("numericFormat")
            && let Some(arguments) = property["value"]["arguments"].as_array_mut()
        {
            arguments.retain(|a| a["label"] != "numericFormat");
        }
    }
    Ok(())
}

/// The parenthesized arguments of the first call that starts on the 1-based `line`, with string
/// literals skipped when matching parentheses.
fn initializer_text(source: &str, line: usize) -> Option<String> {
    let start: usize = source
        .split_inclusive('\n')
        .take(line.checked_sub(1)?)
        .map(str::len)
        .sum();
    let rest = source.get(start..)?;
    let open = rest.find('(')?;
    let mut depth = 0;
    let mut quoted = false;
    let mut escaped = false;
    for (index, c) in rest[open..].char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            '(' if !quoted => depth += 1,
            ')' if !quoted => {
                depth -= 1;
                if depth == 0 {
                    return Some(rest[open..=open + index].to_owned());
                }
            }
            _ => {}
        }
    }
    None
}

/// A string literal registers only the name. The initializer registers its numeric format, with
/// `${int}`-style placeholders, and its synonyms; with neither given, the name doubles as the
/// numeric format.
pub(super) fn type_names(
    value: &Value,
) -> Result<(String, serde_json::Map<String, Value>), String> {
    let mut names = serde_json::Map::new();
    if value["valueKind"] != "InitCall"
        || value["value"]["type"] != "AppIntents.TypeDisplayRepresentation"
    {
        return Ok((literal(value)?, names));
    }
    let mut name = None;
    let mut numeric = None;
    let mut synonyms = None;
    for argument in array(&value["value"]["arguments"]) {
        match text(&argument["label"]) {
            "name" => name = Some(literal(argument)?),
            "numericFormat" => numeric = Some(numeric_format(argument)?),
            "synonyms" if argument["valueKind"] == "Array" => {
                let list = array(&argument["value"])
                    .iter()
                    .map(|s| literal(s).map(|s| localized(&s)))
                    .collect::<Result<Vec<_>, _>>()?;
                synonyms = Some(list);
            }
            label => {
                return Err(format!(
                    "unsupported TypeDisplayRepresentation argument '{label}'"
                ));
            }
        }
    }
    let name = name.ok_or("a TypeDisplayRepresentation has no name")?;
    match (numeric, synonyms.is_some()) {
        (Some(format), _) => {
            names.insert("numericFormatTypeName".into(), localized(&format));
        }
        (None, false) => {
            names.insert("numericFormatTypeName".into(), localized(&name));
        }
        (None, true) => {}
    }
    if let Some(synonyms) = synonyms {
        names.insert("synonyms".into(), Value::Array(synonyms));
    }
    Ok((name, names))
}

/// Constant text whose `\(placeholder:)` interpolations Xcode writes as `${int}`, `${uint}`,
/// `${float}`, `${double}` or `${object}`.
fn numeric_format(value: &Value) -> Result<String, String> {
    if value["valueKind"] == "RawLiteral" {
        return literal(value);
    }
    let invalid = || {
        "Unable to get a static value for parameter 'numericFormat', it must be initialized directly with a String literal".to_string()
    };
    if value["valueKind"] != "InterpolatedStringLiteral" {
        return Err(invalid());
    }
    let mut format = String::new();
    for segment in array(&value["value"]["segments"]) {
        match (text(&segment["valueKind"]), text(&segment["value"]["name"])) {
            ("RawLiteral", _) => format.push_str(text(&segment["value"])),
            ("Enum", placeholder @ ("int" | "uint" | "float" | "double" | "object")) => {
                format.push_str("${");
                format.push_str(placeholder);
                format.push('}');
            }
            _ => return Err(invalid()),
        }
    }
    Ok(format)
}

fn file_content_types(value: &Value, format: RegistrationFormat) -> Result<Vec<Value>, String> {
    let id = identifier(value);
    let declared = property(value, "supportedContentTypes")
        .filter(|p| p["valueKind"] == "Array")
        .ok_or_else(|| format!("FileEntity '{id}' has no constant supportedContentTypes"))?;
    let mut result = Vec::new();
    for item in array(&declared["value"]) {
        if item["valueKind"] == "MemberReference"
            && item["value"]["baseType"] == "UniformTypeIdentifiers.UTType"
        {
            let member = text(&item["value"]["memberLabel"]);
            // Each Xcode fails the build on some of the constants.
            let position = CONTENT_TYPES.iter().position(|row| {
                row.0 == member
                    && match format {
                        RegistrationFormat::Xcode26 => row.3,
                        RegistrationFormat::Current => row.4,
                    }
            });
            let (Some(position), Some(index)) =
                (position, position.and_then(|p| constant_index(p, format)))
            else {
                return Err(format!(
                    "unsupported content type 'UTType.{member}' in entity '{id}'"
                ));
            };
            let uti = CONTENT_TYPES[position].1;
            result.push(json!({"constantIndex":index,"identifier":uti}));
        } else if item["valueKind"] == "InitCall" {
            result.push(initialized_content_type(item, id, format)?);
        } else {
            return Err(format!(
                "supportedContentTypes in entity '{id}' must list UTType constants or initializers"
            ));
        }
    }
    Ok(result)
}

/// The `UTType` initializers whose first argument is the string Xcode registers.
const CONTENT_TYPE_STRINGS: &[&str] = &[
    "",
    "identifier",
    "importedAs",
    "exportedAs",
    "filenameExtension",
    "mimeType",
    "tag",
];

/// Xcode registers a `UTType` initializer by its first string, even one that is not an identifier:
/// `UTType(filenameExtension: "md")` registers `"md"`. A string naming a constant the build Mac
/// knows registers as that constant, including the constants that Xcode fails the build on.
fn initialized_content_type(
    item: &Value,
    id: &str,
    format: RegistrationFormat,
) -> Result<Value, String> {
    let string = array(&item["value"]["arguments"])
        .first()
        .filter(|a| {
            text(&item["value"]["type"]).contains("UniformTypeIdentifiers.UTType")
                && CONTENT_TYPE_STRINGS.contains(&text(&a["label"]))
                && a["valueKind"] == "RawLiteral"
        })
        .map(|a| text(&a["value"]))
        .ok_or_else(|| {
            format!("UTType initializers in entity '{id}' must take a string literal")
        })?;
    let position = CONTENT_TYPES.iter().position(|row| row.1 == string);
    Ok(match position.and_then(|p| constant_index(p, format)) {
        Some(index) => json!({"constantIndex":index,"identifier":string}),
        None => json!(string),
    })
}

pub(super) fn entity_properties(
    value: &Value,
    types: &[Value],
    schema: Option<&Schema>,
) -> Result<Vec<Value>, String> {
    let mut result = Vec::new();
    for property in array(value) {
        let storage = text(&property["label"]);
        let identifier = argument(property, "identifier")
            .map(literal)
            .transpose()?
            .unwrap_or_else(|| storage.trim_start_matches('_').to_owned());
        // An untitled property takes its title from its name, as a union case does.
        let title = match argument(property, "title") {
            Some(title) => literal(title)?,
            // A schema entity's properties take their titles from the schema.
            None if schema.is_some() => String::new(),
            None => union_case_title(&identifier).ok_or_else(|| {
                format!("entity property '{identifier}' needs a title this extractor cannot derive")
            })?,
        };
        let wrapped = text(&property["type"])
            .strip_prefix("AppIntents.EntityProperty<")
            .and_then(|t| t.strip_suffix('>'))
            .unwrap_or_default();
        let (name, optional) = parameters::optional(wrapped);
        let mut entry = json!({
            "capabilities":0,"identifier":identifier,"isOptional":optional,
            "title":localized(&title),"valueType":parameters::value_type(name, types)?,
        });
        if let Some(key) = schema.and_then(|s| s.spotlight_key(&identifier)) {
            entry["spotlightAttributeKey"] = json!(key);
        }
        for given in array(&property["value"]["arguments"]) {
            match text(&given["label"]) {
                "identifier" | "title" | "getter" => {}
                // A deferred property is fetched on demand.
                "asyncGetter" => entry["capabilities"] = json!(2),
                "indexingKey" => {
                    entry["spotlightAttributeKey"] = json!(spotlight_key(given, &identifier)?);
                }
                "customIndexingKey" => {
                    let key = argument(given, "keyName")
                        .filter(|_| given["valueKind"] == "InitCall")
                        .map(literal)
                        .transpose()?
                        .ok_or_else(|| {
                            format!(
                                "entity property '{identifier}' needs a constant customIndexingKey"
                            )
                        })?;
                    entry["spotlightCustomAttributeKey"] = json!(key);
                }
                label => {
                    return Err(format!(
                        "unsupported entity property argument '{label}' in property '{identifier}'"
                    ));
                }
            }
        }
        result.push(entry);
    }
    Ok(result)
}

/// The `CSSearchableItemAttributeSet` member an `indexingKey` key path names.
fn spotlight_key(key: &Value, identifier: &str) -> Result<String, String> {
    let path = &key["value"];
    match array(&path["components"]) {
        [component]
            if key["valueKind"] == "KeyPath"
                && path["rootType"] == "CoreSpotlight.CSSearchableItemAttributeSet" =>
        {
            Ok(text(&component["label"]).to_owned())
        }
        _ => Err(format!(
            "entity property '{identifier}' needs an indexingKey naming one CSSearchableItemAttributeSet member"
        )),
    }
}

pub(super) fn query(value: &Value, types: &[Value]) -> Result<Value, String> {
    known_protocols(value, "Query", KNOWN_QUERY_PROTOCOLS, "query")?;
    // Enumerable (including unique-entity), string, property and Spotlight-indexed queries
    // each add a capability bit.
    let capabilities = [
        ("EnumerableEntityQuery", 0x1),
        ("EntityStringQuery", 0x4),
        ("EntityPropertyQuery", 0x8),
        ("IndexedEntityQuery", 0x100),
    ]
    .iter()
    .filter(|(protocol, _)| conforms(value, protocol))
    .fold(0x42_u16, |bits, (_, bit)| bits | bit);
    let entity = alias(value, "Entity").ok_or("EntityQuery has no Entity associated type")?;
    let entity_name = entity.split_once('.').map_or(entity, |(_, n)| n);
    let default = types.iter().any(|t| {
        conforms(t, "AppEntity") && alias(t, "DefaultQuery") == Some(text(&value["typeName"]))
    });
    let mut query = json!({
        "availabilityAnnotations":declared_availability(value),"capabilities":capabilities,"defaultQueryForEntity":default,
        "effectiveBundleIdentifiers":[],"entityType":entity_name,"fullyQualifiedIdentifier":value["typeName"],
        "identifier":identifier(value),"mangledTypeName":value["mangledTypeName"],"mangledTypeNameByBundleIdentifier":{},
        "parameters":[],"queryType":identifier(value),"resultValueType":{"entity":{"wrapper":{"typeName":entity_name}}},
        "sortingOptions":[],"visibilityMetadata":visibility(),
    });
    if conforms(value, "EntityPropertyQuery") {
        let declaration = types
            .iter()
            .find(|t| t["typeName"] == entity)
            .ok_or_else(|| {
                format!("property query entity '{entity}' is not declared in this module")
            })?;
        let (filters, sorts) = super::queries::property_query(value, declaration, types)?;
        query["parameters"] = json!(filters);
        query["sortingOptions"] = json!(sorts);
    }
    if let Some(description) = properties(value)
        .iter()
        .find(|p| p["label"] == "findIntentDescription" && p["isStatic"] == "true")
        .filter(|p| p["valueKind"] != "NilLiteral")
    {
        query["descriptionMetadata"] = super::queries::description_metadata(description)?;
    }
    Ok(query)
}

/// The hidden `…Cases` enum `@UnionValue` generates, which Xcode registers as an enum titled
/// from the union's case names.
pub(super) fn union_cases(
    value: &Value,
    types: &[Value],
    format: RegistrationFormat,
) -> Result<Value, String> {
    let name = alias(value, "UnionValue").ok_or("@UnionValue cases name no union type")?;
    let union = types
        .iter()
        .find(|t| t["typeName"] == name)
        .ok_or_else(|| format!("@UnionValue type '{name}' is not declared in this module"))?;
    let union_id = identifier(union);
    // Xcode 26 has no IntentParameter initializer for a union.
    if format == RegistrationFormat::Xcode26 {
        return Err(format!("@UnionValue type '{union_id}' needs Xcode 27"));
    }
    let declared = match property(union, "caseDisplayRepresentations") {
        Some(cases) if cases["valueKind"] == "Dictionary" => Some(array(&cases["value"])),
        Some(_) => {
            return Err(format!(
                "@UnionValue type '{union_id}' caseDisplayRepresentations must be a constant dictionary"
            ));
        }
        None => None,
    };
    let id = last_component(text(&value["typeName"]));
    let mut cases = Vec::new();
    for case in array(&value["cases"]) {
        let case = text(&case["name"]);
        let representation = if let Some(entries) = declared {
            let entry = entries
                    .iter()
                    .find(|e| e["key"]["valueKind"] == "Enum" && e["key"]["value"]["name"] == case)
                    .ok_or_else(|| {
                        format!("@UnionValue case '{case}' in '{union_id}' has no caseDisplayRepresentations entry")
                    })?;
            display(&entry["value"])?
        } else {
            let title = union_case_title(case).ok_or_else(|| {
                    format!("@UnionValue case '{case}' in '{union_id}' needs a title this extractor cannot derive")
                })?;
            json!({"title":localized(&title)})
        };
        cases.push(json!({"displayRepresentation":representation,"identifier":case}));
    }
    let title = match property(union, "typeDisplayRepresentation") {
        Some(title) => match type_names(title)? {
            (title, names) if names.is_empty() => title,
            _ => {
                return Err(format!(
                    "@UnionValue type '{union_id}' needs a plain string typeDisplayRepresentation; its initializer is not supported yet"
                ));
            }
        },
        None => id.to_owned(),
    };
    Ok(json!({
        "assistantDefinedSchemas":[],"availabilityAnnotations":declared_availability(value),"cases":cases,
        "displayTypeName":localized(&title),"effectiveBundleIdentifiers":[],
        "fullyQualifiedTypeName":value["typeName"],"identifier":id,"isSystem":false,
        "mangledTypeName":value["mangledTypeName"],"mangledTypeNameByBundleIdentifier":{},
        "systemProtocolMetadata":[],"visibilityMetadata":visibility(),
    }))
}

/// A union parameter's value type: the `…Cases` enum and each case's associated value type.
pub(super) fn union_type(value: &Value, types: &[Value]) -> Result<Value, String> {
    let id = identifier(value);
    let cases =
        alias(value, "Cases").ok_or_else(|| format!("@UnionValue type '{id}' has no Cases"))?;
    let mut members = Vec::new();
    for case in array(&value["cases"]) {
        let [member] = array(&case["parameters"]) else {
            return Err(format!(
                "@UnionValue case '{}' in '{id}' must carry one value",
                text(&case["name"])
            ));
        };
        let member = parameters::value_type(text(&member["type"]), types)?;
        // The member kinds compared against Xcode.
        if ![
            "entity",
            "linkEnumeration",
            "primitive",
            "intents",
            "measurement",
            "array",
        ]
        .iter()
        .any(|kind| member.get(kind).is_some())
        {
            return Err(format!(
                "unsupported @UnionValue member in '{id}': {member}"
            ));
        }
        members.push(member);
    }
    Ok(
        json!({"alternative":{"wrapper":{"appEnumIdentifier":last_component(cases),"memberValueTypes":members}}}),
    )
}

fn last_component(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

/// Xcode titles a union case by splitting its name into words: at underscores, where a lowercase
/// letter meets an uppercase letter or digit, where a digit meets a letter, and before the last
/// capital of an acronym, then capitalizing each word: `iOSApp` is "I OS App" and `albumV2` is
/// "Album V2". A leading or trailing underscore or a non-ASCII name titles differently.
pub(super) fn union_case_title(name: &str) -> Option<String> {
    if name.starts_with('_')
        || name.ends_with('_')
        || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return None;
    }
    let mut words = Vec::new();
    for part in name.split('_').filter(|part| !part.is_empty()) {
        let chars: Vec<char> = part.chars().collect();
        let mut word = String::new();
        for (i, &c) in chars.iter().enumerate() {
            if let Some(&previous) = i.checked_sub(1).and_then(|i| chars.get(i)) {
                let acronym_end = previous.is_ascii_uppercase()
                    && c.is_ascii_uppercase()
                    && chars
                        .get(i + 1)
                        .is_some_and(|next| !next.is_ascii_uppercase());
                if (previous.is_ascii_lowercase() && !c.is_ascii_lowercase())
                    || (previous.is_ascii_digit() && c.is_ascii_alphabetic())
                    || acronym_end
                {
                    words.push(std::mem::take(&mut word));
                }
            }
            word.push(c);
        }
        words.push(word);
    }
    Some(
        words
            .iter()
            .map(|word| {
                let mut chars = word.chars();
                chars.next().map_or_else(String::new, |first| {
                    first.to_ascii_uppercase().to_string() + chars.as_str()
                })
            })
            .collect::<Vec<_>>()
            .join(" "),
    )
}
