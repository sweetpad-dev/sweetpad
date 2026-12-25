use super::{
    RegistrationFormat, Value, argument, array, conforms, identifier, json, literal, localized,
    options, schema::Schema, text,
};

pub(super) fn optional(name: &str) -> (&str, bool) {
    name.strip_prefix("Swift.Optional<")
        .and_then(|n| n.strip_suffix('>'))
        .map_or((name, false), |n| (n, true))
}

fn primitive(id: u64) -> Value {
    json!({"primitive":{"wrapper":{"typeIdentifier":id}}})
}
fn array_type(member: Value, capabilities: u8) -> Value {
    let mut value = json!({"array":{"wrapper":{"capabilities":capabilities}}});
    value["array"]["wrapper"]["memberValueType"] = member;
    value
}

/// Framework types that register as an entity another bundle provides: the Swift type, that
/// bundle, the type's content type and the entity's type name.
const SYSTEM_ENTITIES: [(&str, &str, &str, &str); 3] = [
    (
        "GeoToolbox.PlaceDescriptor",
        "com.apple.-GeoToolbox-AppIntents",
        "com.apple.GeoToolbox.PlaceDescriptor",
        "GeoToolbox.PlaceDescriptorEntity",
    ),
    (
        "LinkPresentation.LinkMetadata",
        "com.apple.LinkPresentation.-LinkPresentation-AppIntents",
        "com.apple.LinkPresentation.LinkMetadata",
        "LinkPresentation.LinkMetadataEntity",
    ),
    (
        "VisualIntelligence.SemanticContentDescriptor",
        "com.apple.VisualIntelligence",
        "com.apple.VisualIntelligence.SemanticContentDescriptor",
        "VisualIntelligence.SemanticContentDescriptorEntity",
    ),
];

/// Standard library and Foundation types that register as codable values: the Swift type, its
/// content type and its mangled name.
const CODABLE_VALUES: [(&str, &str, &str); 2] = [
    (
        "Swift.Duration",
        "com.apple.Foundation.Duration",
        "s8DurationV",
    ),
    (
        "Foundation.PersonNameComponents",
        "com.apple.Foundation.PersonNameComponents",
        "10Foundation20PersonNameComponentsV",
    ),
];

pub(super) fn value_type(name: &str, types: &[Value]) -> Result<Value, String> {
    let (name, _) = optional(name);
    // Both use the array representation, with distinct native capability masks.
    for (prefix, capabilities) in [("Swift.Array<", 3), ("Swift.Set<", 0)] {
        if let Some(member) = name.strip_prefix(prefix).and_then(|n| n.strip_suffix('>')) {
            return Ok(array_type(value_type(member, types)?, capabilities));
        }
    }
    let id = match name {
        "Swift.String" => Some(0),
        "Swift.Bool" => Some(1),
        "Swift.Int" | "Swift.Int8" | "Swift.Int16" | "Swift.Int32" | "Swift.Int64"
        | "Swift.UInt" | "Swift.UInt8" | "Swift.UInt16" | "Swift.UInt32" | "Swift.UInt64" => {
            Some(2)
        }
        "Swift.Double" | "Swift.Float" => Some(7),
        "Foundation.Date" | "FoundationEssentials.Date" => Some(8),
        "Foundation.URL" | "FoundationEssentials.URL" => Some(11),
        "Foundation.DateComponents" | "FoundationEssentials.DateComponents" => Some(9),
        "Foundation.AttributedString" | "FoundationEssentials.AttributedString" => Some(12),
        "CoreLocation.CLPlacemark" => Some(10),
        _ => None,
    };
    if let Some(id) = id {
        return Ok(primitive(id));
    }
    match name {
        "AppIntents.IntentFile" => return Ok(json!({"intents":{"wrapper":{"typeIdentifier":12}}})),
        "AppIntents.IntentPerson" => {
            return Ok(json!({"intents":{"wrapper":{"typeIdentifier":3}}}));
        }
        "AppIntents.IntentPaymentMethod" => {
            return Ok(json!({"intents":{"wrapper":{"typeIdentifier":13}}}));
        }
        "AppIntents.IntentCurrencyAmount" => {
            return Ok(json!({"intents":{"wrapper":{"typeIdentifier":14}}}));
        }
        "Foundation.Calendar.RecurrenceRule" | "FoundationEssentials.Calendar.RecurrenceRule" => {
            return Ok(json!({"foundation":{"wrapper":{"typeIdentifier":0}}}));
        }
        _ => {}
    }
    if let Some(measurement) = options::measurement_type(name) {
        return Ok(measurement);
    }
    if let Some((_, content_type, mangled)) =
        CODABLE_VALUES.iter().find(|(swift, ..)| *swift == name)
    {
        // Xcode registers these iOS 26 types with that availability on every platform.
        let since = json!({"introducedVersion":"26.0"});
        return Ok(json!({"entity":{"wrapper":{"codable":{
            "availabilityAnnotations":{"LNPlatformNameIOS":since,"LNPlatformNameMACOS":since,
                "LNPlatformNameTVOS":since,"LNPlatformNameVISIONOS":since,"LNPlatformNameWATCHOS":since},
            "contentTypeIdentifier":content_type,"mangledTypeName":mangled,
        },"typeName":name}}}));
    }
    if let Some((_, bundle, content_type, type_name)) =
        SYSTEM_ENTITIES.iter().find(|(swift, ..)| *swift == name)
    {
        return Ok(json!({"entity":{"wrapper":{
            "system":{"bundleIdentifier":bundle,"contentTypeIdentifier":content_type},
            "typeName":type_name,
        }}}));
    }
    if name == "AppIntents.StringSearchCriteria" {
        return Ok(json!({"searchCriteria":{"wrapper":{"typeIdentifier":0}}}));
    }
    if let Some(value) = types.iter().find(|t| t["typeName"] == name) {
        if conforms(value, "AppUnionValue") {
            return super::representations::union_type(value, types);
        }
        if conforms(value, "AppEnum") {
            return Ok(json!({"linkEnumeration":{"wrapper":{"identifier":identifier(value)}}}));
        }
        if conforms(value, "AppEntity") {
            return Ok(json!({"entity":{"wrapper":{"typeName":identifier(value)}}}));
        }
    }
    Err(format!("unsupported App Intents value type '{name}'"))
}

fn name_is_set(name: &str) -> bool {
    optional(name).0.starts_with("Swift.Set<")
}

/// An app entity value the system can look up: transient, system and codable values have no
/// query.
fn queryable(kind: &Value, types: &[Value]) -> bool {
    let Some(entity) = kind.pointer("/entity/wrapper/typeName") else {
        return false;
    };
    if kind.pointer("/entity/wrapper/system").is_some()
        || kind.pointer("/entity/wrapper/codable").is_some()
    {
        return false;
    }
    !types
        .iter()
        .any(|t| identifier(t) == entity && conforms(t, "TransientAppEntity"))
}

/// How the system offers values: 0 for none, 2 when the parameter's query also searches by
/// string, and 1 otherwise.
fn dynamic_options(kind: &Value, arguments: &[Value], types: &[Value]) -> u8 {
    if !queryable(kind, types) {
        return 0;
    }
    let declared = |name: &str| types.iter().find(|t| t["typeName"] == name);
    let query = match arguments
        .iter()
        .find(|a| a["label"] == "query" && a["valueKind"] == "InitCall")
    {
        Some(query) => declared(text(&query["value"]["type"])),
        None => types
            .iter()
            .find(|t| Some(identifier(t)) == kind["entity"]["wrapper"]["typeName"].as_str())
            .and_then(|entity| super::alias(entity, "DefaultQuery"))
            .and_then(declared),
    };
    if query.is_some_and(|q| conforms(q, "EntityStringQuery")) {
        2
    } else {
        1
    }
}

fn element_type(kind: &Value) -> &Value {
    kind.pointer("/array/wrapper/memberValueType")
        .unwrap_or(kind)
}

/// A parameter's title. A schema intent's parameters take theirs from the schema.
fn parameter_title(
    value: &Value,
    arguments: &[Value],
    schema: bool,
) -> Result<Option<String>, String> {
    match arguments
        .iter()
        .find(|a| a["label"] == "title")
        .or_else(|| argument(value, "title"))
    {
        Some(title) => literal(title).map(Some),
        None if schema => Ok(None),
        None => Err("parameter has no constant title".into()),
    }
}

pub(super) fn parameter(
    value: &Value,
    types: &[Value],
    format: RegistrationFormat,
    schema: Option<&Schema>,
) -> Result<Value, String> {
    let wrapper = array(&value["propertyWrappers"])
        .iter()
        .find(|w| text(&w["type"]).ends_with(".IntentParameter"))
        .ok_or("no IntentParameter wrapper")?;
    let arguments = array(&wrapper["arguments"]);
    check_options(arguments)?;
    let (arguments, title, default) =
        if format == RegistrationFormat::Xcode26 && value["label"] == "parameterSummary" {
            // Xcode 26 infers this instance parameter from its name and type. Its
            // wrapper options are lost when the name matches the AppIntent requirement.
            (&[][..], Some("Parameter Summary".to_owned()), None)
        } else {
            let title = parameter_title(value, arguments, schema.is_some())?;
            let default = argument(value, "default").filter(|v| v["valueKind"] != "NilLiteral");
            (arguments, title, default)
        };
    let (name, is_optional) = optional(text(&value["type"]));
    let kind = value_type(name, types)?;
    let connection = input_connection_behavior(arguments)?;
    for dialog in arguments.iter().filter(|a| {
        matches!(
            text(&a["label"]),
            "requestValueDialog" | "requestDisambiguationDialog"
        ) && a["valueKind"] != "NilLiteral"
    }) {
        // The dialog is compiled into the intent's runtime implementation.
        // Native registration contains no dialog field for this option.
        literal(dialog)?;
    }
    let default = default
        .map(|d| default_value(d, &kind, types))
        .transpose()?;
    let mut parameter = json!({
        "capabilities":default.as_ref().map_or(0, DefaultValue::capabilities),"dynamicOptionsSupport":dynamic_options(element_type(&kind), arguments, types),
        "inputConnectionBehavior":connection,"isInput":connection == 2,"isOptional":is_optional,
        "name":value["label"],"resolvableInputTypes":resolvable_inputs(&kind, arguments, types)?,
        "typeSpecificMetadata":[],"valueType":kind,
    });
    if let Some(title) = title {
        parameter["title"] = localized(&title);
    }
    if let Some(default) = default {
        parameter["typeSpecificMetadata"] = json!(default.metadata());
    }
    schema_default(&mut parameter, value, schema)?;
    if let Some(description) = arguments
        .iter()
        .find(|a| a["label"] == "description" && a["valueKind"] != "NilLiteral")
    {
        parameter["parameterDescription"] = localized(&literal(description)?);
    }
    input_options(arguments, &mut parameter)?;
    if options::encode(arguments, &kind, &mut parameter)? {
        parameter["capabilities"] = json!(1);
    }
    lookup_options(arguments, &kind, types, &mut parameter)?;
    if let Some(content_types) = arguments
        .iter()
        .find(|a| a["label"] == "supportedContentTypes")
    {
        let file_type = kind
            .get("intents")
            .or_else(|| kind["array"]["wrapper"]["memberValueType"].get("intents"));
        if file_type.is_none() || content_types["valueKind"] != "Array" {
            return Err("supportedContentTypes requires a constant array for IntentFile".into());
        }
        let mut identifiers = Vec::new();
        for value in array(&content_types["value"]) {
            if value["valueKind"] != "MemberReference"
                || value["value"]["baseType"] != "UniformTypeIdentifiers.UTType"
            {
                return Err("unsupported content type expression".into());
            }
            let member = text(&value["value"]["memberLabel"]);
            let id = super::content_types::identifier(member, format)
                .ok_or_else(|| format!("unsupported content type '{member}'"))?;
            identifiers.push(json!({"string":{"wrapper":id}}));
        }
        parameter["typeSpecificMetadata"]
            .as_array_mut()
            .unwrap()
            .extend([
                json!("LNValueTypeMetadataKeyFileSupportedTypes"),
                json!({"array":{"elements":identifiers}}),
            ]);
    }
    Ok(parameter)
}

/// How the parameter's values are offered: a query (capability 4), an options provider
/// (capability 8, with dynamic options), a collection size, or a subset of an enum's cases.
fn lookup_options(
    arguments: &[Value],
    kind: &Value,
    types: &[Value],
    parameter: &mut Value,
) -> Result<(), String> {
    let given = |label: &str| {
        arguments
            .iter()
            .find(|a| a["label"] == label && a["valueKind"] != "NilLiteral")
    };
    let mut capabilities = parameter["capabilities"].as_u64().unwrap_or(0);
    if let Some(query) = given("query") {
        let name = text(&query["value"]["type"]);
        let known = types
            .iter()
            .any(|t| t["typeName"] == name && conforms(t, "EntityQuery"));
        if query["valueKind"] != "InitCall" || !known {
            return Err("query must construct an EntityQuery declared in this module".into());
        }
        parameter["queryIdentifier"] = json!(name);
        capabilities |= 4;
    }
    if let Some(provider) = given("optionsProvider") {
        let name = text(&provider["value"]["type"]);
        let known = types
            .iter()
            .any(|t| t["typeName"] == name && conforms(t, "DynamicOptionsProvider"));
        if provider["valueKind"] != "InitCall" || !known {
            return Err(
                "optionsProvider must construct a DynamicOptionsProvider declared in this module"
                    .into(),
            );
        }
        parameter["dynamicOptionsSupport"] = json!(1);
        capabilities |= 8;
    }
    parameter["capabilities"] = json!(capabilities);
    let mut metadata = Vec::new();
    if let Some(size) = given("size") {
        metadata.extend([
            json!("LNValueTypeMetadataKeyCollectionSizes"),
            collection_sizes(size)?,
        ]);
    }
    if let Some(values) = given("supportedValues") {
        if kind.get("linkEnumeration").is_none() || values["valueKind"] != "Array" {
            return Err("supportedValues must be a constant array of enum cases".into());
        }
        let elements = array(&values["value"])
            .iter()
            .map(|v| {
                if v["valueKind"] != "Enum" {
                    return Err("supportedValues must be a constant array of enum cases".into());
                }
                Ok(json!({"string":{"wrapper":case_identifier(kind, v, types)?}}))
            })
            .collect::<Result<Vec<_>, String>>()?;
        metadata.extend([
            json!("LNValueTypeMetadataKeyLinkEnumerationSupportedValues"),
            json!({"array":{"elements":elements}}),
        ]);
    }
    parameter["typeSpecificMetadata"]
        .as_array_mut()
        .unwrap()
        .extend(metadata);
    Ok(())
}

/// `IntentCollectionSize`: a literal is an exact size, and a dictionary sizes each widget family.
fn collection_sizes(size: &Value) -> Result<Value, String> {
    let error = || "size must be a constant IntentCollectionSize".to_string();
    let bounds = |value: &Value| -> Result<Value, String> {
        let number = |v: &Value| literal(v).ok().and_then(|n| n.parse::<i64>().ok());
        let (min, max) = match text(&value["valueKind"]) {
            "RawLiteral" => {
                let exact = number(value).ok_or_else(error)?;
                (exact, exact)
            }
            "InitCall" => match (
                argument(value, "min"),
                argument(value, "max"),
                argument(value, "exactly"),
            ) {
                (Some(min), Some(max), None) => (
                    number(min).ok_or_else(error)?,
                    number(max).ok_or_else(error)?,
                ),
                (None, None, Some(exact)) => {
                    let exact = number(exact).ok_or_else(error)?;
                    (exact, exact)
                }
                _ => return Err(error()),
            },
            _ => return Err(error()),
        };
        Ok(json!({"max":max,"min":min}))
    };
    let mut sizes = serde_json::Map::new();
    if size["valueKind"] == "Dictionary" {
        for entry in array(&size["value"]) {
            if entry["key"]["valueKind"] != "Enum" {
                return Err(error());
            }
            sizes.insert(
                text(&entry["key"]["value"]["name"]).to_string(),
                bounds(&entry["value"])?,
            );
        }
    } else {
        sizes.insert("*".to_string(), bounds(size)?);
    }
    Ok(json!({"collectionSizes":{"sizes":sizes}}))
}

/// Xcode reads a schema parameter's default from the catalog. It registers an empty list's
/// value, and only marks a Boolean as having one.
fn schema_default(
    parameter: &mut Value,
    value: &Value,
    schema: Option<&Schema>,
) -> Result<(), String> {
    let name = text(&value["label"]);
    let Some(default) = schema.and_then(|s| s.default(name)) else {
        return Ok(());
    };
    parameter["capabilities"] = json!(1);
    match default {
        "[]" => {
            let list = if name_is_set(text(&value["type"])) {
                "set"
            } else {
                "array"
            };
            let mut empty = json!({});
            empty[list] = json!({"elements":[]});
            parameter["typeSpecificMetadata"] =
                json!(["LNValueTypeSpecificMetadataKeyDefaultValue", empty]);
        }
        "false" | "true" => {}
        other => return Err(format!("unsupported schema default '{other}' for '{name}'")),
    }
    Ok(())
}

fn input_connection_behavior(arguments: &[Value]) -> Result<u8, String> {
    let behavior = arguments
        .iter()
        .find(|a| a["label"] == "inputConnectionBehavior");
    match behavior.map(|v| text(&v["value"]["name"])) {
        None | Some("default") => Ok(0),
        Some("never") => Ok(1),
        Some("connectToPreviousIntentResult") => Ok(2),
        Some(name) => Err(format!("unsupported inputConnectionBehavior '{name}'")),
    }
}

/// `String.IntentInputOptions`, in the order of each option's metadata value.
const KEYBOARD_TYPES: [&str; 5] = [
    "asciiCapable",
    "numbersAndPunctuation",
    "URL",
    "numberPad",
    "default",
];
const CAPITALIZATION_TYPES: [&str; 4] = ["none", "words", "sentences", "allCharacters"];

/// Xcode writes one key per `String.IntentInputOptions` argument the source passes.
/// Arguments left at their defaults are captured as `Runtime` and omitted.
fn input_options(arguments: &[Value], parameter: &mut Value) -> Result<(), String> {
    let Some(options) = arguments
        .iter()
        .find(|a| a["label"] == "inputOptions" && a["valueKind"] != "NilLiteral")
    else {
        return Ok(());
    };
    if element_type(&parameter["valueType"])["primitive"]["wrapper"]["typeIdentifier"] != 0 {
        return Err("inputOptions requires a String parameter".into());
    }
    if options["valueKind"] != "InitCall"
        || options["value"]["type"] != "Swift.String.IntentInputOptions"
    {
        return Err("inputOptions must be a constant String.IntentInputOptions initializer".into());
    }
    let mut metadata = Vec::new();
    for option in array(&options["value"]["arguments"]) {
        let label = text(&option["label"]);
        let (key, cases): (&str, &[&str]) = match label {
            "keyboardType" => ("KeyboardType", &KEYBOARD_TYPES),
            "capitalizationType" => ("CapitalizationType", &CAPITALIZATION_TYPES),
            "multiline" => ("Multiline", &["false", "true"]),
            "autocorrect" => ("Autocorrect", &["false", "true"]),
            "smartQuotes" => ("SmartQuotes", &["false", "true"]),
            "smartDashes" => ("SmartDashes", &["false", "true"]),
            _ => return Err(format!("unsupported inputOptions argument '{label}'")),
        };
        if option["valueKind"] == "Runtime" {
            continue;
        }
        let (expected, name) = if label.ends_with("Type") {
            ("Enum", text(&option["value"]["name"]))
        } else {
            ("RawLiteral", text(&option["value"]))
        };
        let value = cases
            .iter()
            .position(|c| *c == name)
            .filter(|_| option["valueKind"] == expected)
            .ok_or_else(|| format!("unsupported inputOptions {label} '{name}'"))?;
        metadata.extend([
            json!(format!("LNValueTypeMetadataKeyString{key}")),
            json!({"int":{"wrapper":value}}),
        ]);
    }
    parameter["typeSpecificMetadata"]
        .as_array_mut()
        .unwrap()
        .extend(metadata);
    Ok(())
}

fn resolvers(kind: &Value) -> Vec<Value> {
    // A file, or a measurement of the first seven unit types (length through duration),
    // resolves only from its own type. Later unit types resolve from nothing.
    let unit_type = kind["measurement"]["wrapper"]["unitType"].as_u64();
    if unit_type.is_some_and(|t| t > 7) {
        return Vec::new();
    }
    if unit_type.is_some() || kind["intents"]["wrapper"]["typeIdentifier"] == 12 {
        return vec![json!({"kindValue":0,"valueType":kind})];
    }
    let ids: &[u64] = match kind["primitive"]["wrapper"]["typeIdentifier"].as_u64() {
        Some(0) => &[2, 0],
        Some(1) => &[1],
        Some(2 | 7) => &[2, 7, 0],
        Some(8) => &[8],
        Some(9) => &[9],
        Some(10) => &[10],
        Some(11) => &[0, 11],
        Some(12) => &[0, 12],
        _ => &[],
    };
    let mut types: Vec<Value> = ids
        .iter()
        .map(|id| json!({"kindValue":0,"valueType":primitive(*id)}))
        .collect();
    if kind["primitive"]["wrapper"]["typeIdentifier"] == 0 {
        types.push(json!({"kindValue":0,"valueType":array_type(primitive(2), 3)}));
    }
    types
}

/// Stops on a `@Parameter` option the extractor doesn't register as Xcode does.
fn check_options(arguments: &[Value]) -> Result<(), String> {
    if let Some(argument) = arguments.iter().find(|a| {
        let label = text(&a["label"]);
        !matches!(
            label,
            "title"
                | "description"
                | "default"
                | "requestValueDialog"
                | "supportedContentTypes"
                | "inputConnectionBehavior"
                | "inputOptions"
                | "requestDisambiguationDialog"
                | "query"
                | "optionsProvider"
                | "size"
                | "supportedValues"
                | "resolvers"
        ) && !options::LABELS.contains(&label)
    }) {
        return Err(format!(
            "unsupported App Intents parameter option '{}'",
            text(&argument["label"])
        ));
    }
    Ok(())
}

/// What the parameter resolves from: its own input types, and those of each custom resolver's
/// `Input`. Apple's resolvers resolve from types the parameter already accepts.
fn resolvable_inputs(
    kind: &Value,
    arguments: &[Value],
    types: &[Value],
) -> Result<Vec<Value>, String> {
    let mut inputs = resolvers(kind);
    let Some(specification) = arguments.iter().find(|a| a["label"] == "resolvers") else {
        return Ok(inputs);
    };
    let invalid = || "resolvers must construct resolvers declared in this module".to_string();
    if specification["valueKind"] != "Builder" {
        return Err(invalid());
    }
    for member in array(&specification["value"]["members"]) {
        let element = &member["element"];
        // The builder closes with an empty expression.
        if element.as_object().is_some_and(serde_json::Map::is_empty) {
            continue;
        }
        let name = text(&element["value"]["type"]);
        if element["valueKind"] != "InitCall" {
            return Err(invalid());
        }
        if matches!(
            name,
            "AppIntents.IntFromStringResolver" | "AppIntents.IntFromDoubleResolver"
        ) {
            continue;
        }
        let input = types
            .iter()
            .find(|t| t["typeName"] == name && conforms(t, "Resolver"))
            .and_then(|t| super::alias(t, "Input"))
            .ok_or_else(invalid)?;
        for input in resolvers(&value_type(optional(input).0, types)?) {
            if !inputs.contains(&input) {
                inputs.push(input);
            }
        }
    }
    Ok(inputs)
}

/// A parameter default. Xcode registers a constant it can read, and marks one it can't, such as
/// an initializer call, with capability 2.
enum DefaultValue {
    Constant(Vec<Value>),
    /// A runtime default, with the value Xcode still records for some, such as a URL.
    Runtime(Vec<Value>),
}

impl DefaultValue {
    fn capabilities(&self) -> u8 {
        match self {
            Self::Constant(_) => 1,
            Self::Runtime(_) => 2,
        }
    }

    fn metadata(self) -> Vec<Value> {
        match self {
            Self::Constant(metadata) | Self::Runtime(metadata) => metadata,
        }
    }
}

fn default_value(value: &Value, kind: &Value, types: &[Value]) -> Result<DefaultValue, String> {
    let key = json!("LNValueTypeSpecificMetadataKeyDefaultValue");
    if kind.get("linkEnumeration").is_some() && value["valueKind"] == "Enum" {
        return Ok(DefaultValue::Constant(vec![
            key,
            json!({"string":{"wrapper":case_identifier(kind, value, types)?}}),
        ]));
    }
    if kind["intents"]["wrapper"]["typeIdentifier"] == 14 && value["valueKind"] == "InitCall" {
        return Ok(DefaultValue::Runtime(Vec::new()));
    }
    if kind.pointer("/entity/wrapper/typeName") == Some(&json!("Swift.Duration")) {
        return duration_default(value, key);
    }
    let primitive = kind["primitive"]["wrapper"]["typeIdentifier"].as_u64();
    if value["valueKind"] == "InitCall" {
        // Xcode reads no date or date components initializer, and keeps `URL(string:)`'s string.
        return match (primitive, argument(value, "string")) {
            (Some(8 | 9), _) => Ok(DefaultValue::Runtime(Vec::new())),
            (Some(11), Some(url)) if array(&value["value"]["arguments"]).len() == 1 => {
                Ok(DefaultValue::Runtime(vec![
                    key,
                    json!({"url":{"wrapper":literal(url)?}}),
                ]))
            }
            _ => Err("unsupported App Intents parameter default".into()),
        };
    }
    if value["valueKind"] == "Array" {
        let member = element_type(kind);
        // `URL(string:)` elements are runtime values, and Xcode keeps their strings, as one URL
        // for a single element.
        if member["primitive"]["wrapper"]["typeIdentifier"] == 11 {
            let urls = array(&value["value"])
                .iter()
                .map(|item| {
                    match (
                        item["valueKind"].as_str(),
                        array(&item["value"]["arguments"]),
                    ) {
                        (Some("InitCall"), [url]) if url["label"] == "string" => {
                            Ok(json!({"url":{"wrapper":literal(url)?}}))
                        }
                        _ => Err("unsupported App Intents parameter default".to_string()),
                    }
                })
                .collect::<Result<Vec<_>, _>>()?;
            return Ok(DefaultValue::Runtime(match urls.as_slice() {
                [url] => vec![key, url.clone()],
                _ => vec![key, json!({"array":{"elements":urls}})],
            }));
        }
        let elements = array(&value["value"])
            .iter()
            .map(|item| {
                if member.get("linkEnumeration").is_some() && item["valueKind"] == "Enum" {
                    return Ok(json!({"string":{"wrapper":case_identifier(member, item, types)?}}));
                }
                scalar(&literal(item)?, member)
            })
            .collect::<Result<Vec<_>, _>>()?;
        return Ok(DefaultValue::Constant(vec![
            key,
            json!({"array":{"elements":elements}}),
        ]));
    }
    Ok(DefaultValue::Constant(vec![
        key,
        scalar(&literal(value)?, kind)?,
    ]))
}

/// The identifier Xcode registers for a case of an enum this module declares: its raw value,
/// which the compiler records for every case.
fn case_identifier(kind: &Value, case: &Value, types: &[Value]) -> Result<String, String> {
    let id = &kind["linkEnumeration"]["wrapper"]["identifier"];
    let name = text(&case["value"]["name"]);
    types
        .iter()
        .filter(|t| t["dependency"] != true && conforms(t, "AppEnum"))
        .find(|t| super::identifier(t) == *id)
        .and_then(|t| array(&t["cases"]).iter().find(|c| c["name"] == name))
        .and_then(|c| c["rawValue"].as_str())
        .map(str::to_owned)
        .ok_or_else(|| format!("enum case '{name}' has no raw value declared in this module"))
}

fn scalar(value: &str, kind: &Value) -> Result<Value, String> {
    Ok(
        match kind["primitive"]["wrapper"]["typeIdentifier"].as_u64() {
            Some(0) => json!({"string":{"wrapper":value}}),
            Some(1) => {
                json!({"int":{"wrapper":u8::from(value.parse::<bool>().map_err(|e|e.to_string())?)}})
            }
            Some(2) => json!({"int":{"wrapper":value.parse::<i64>().map_err(|e|e.to_string())?}}),
            Some(7) => json!({"double":{"wrapper":options::number(
                value.parse::<f64>().map_err(|e| e.to_string())?
            )}}),
            _ => return Err("unsupported App Intents parameter default".into()),
        },
    )
}

/// Xcode reads `.seconds`, `.milliseconds` and `.microseconds` with a literal, and registers
/// the unit with the amount. It reads no other `Duration` default.
fn duration_default(value: &Value, key: Value) -> Result<DefaultValue, String> {
    let unit = text(&value["value"]["memberLabel"]);
    if value["valueKind"] != "StaticFunctionCall" || value["value"]["type"] != "Swift.Duration" {
        return Err("unsupported Duration parameter default".into());
    }
    if unit == "nanoseconds" {
        return Ok(DefaultValue::Runtime(Vec::new()));
    }
    let [amount] = array(&value["value"]["arguments"]) else {
        return Err("unsupported Duration parameter default".into());
    };
    if !matches!(unit, "seconds" | "milliseconds" | "microseconds") {
        return Err(format!("unsupported Duration parameter default '.{unit}'"));
    }
    let amount = literal(amount)?
        .parse::<f64>()
        .map_err(|_| "a Duration default needs a literal amount".to_string())?;
    Ok(DefaultValue::Constant(vec![
        json!("LNValueTypeMetadataKeyMeasurementUnitType"),
        json!({"string":{"wrapper":unit}}),
        key,
        json!({"double":{"wrapper":options::number(amount)}}),
    ]))
}
