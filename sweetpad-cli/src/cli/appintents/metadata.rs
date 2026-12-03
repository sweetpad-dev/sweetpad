//! The registration schema, checked against Xcode's constant-value captures.

use serde_json::{Value, json};
use std::fmt::Write as _;

mod case_title;
mod content_types;
mod options;
mod parameters;
mod queries;
mod representations;
mod schema;
pub(super) use representations::resolve_type_names;
pub(super) use schema::resolve_assistant_schemas;
mod schemas;
mod summary;
use representations::{alias, entity, enumeration, query};
use schema::SchemaKind;

fn array(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}
fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}
fn properties(value: &Value) -> &[Value] {
    array(&value["properties"])
}
fn property<'a>(value: &'a Value, name: &str) -> Option<&'a Value> {
    properties(value).iter().find(|p| p["label"] == name)
}
/// A type-level requirement, which an instance member of the same name (a parameter) never shadows.
fn static_property<'a>(value: &'a Value, name: &str) -> Option<&'a Value> {
    properties(value)
        .iter()
        .find(|p| p["label"] == name && p["isStatic"] == "true")
}
fn conforms(value: &Value, name: &str) -> bool {
    array(&value["conformances"])
        .iter()
        .any(|c| text(c).rsplit('.').next() == Some(name))
        || array(&value["allConformances"])
            .iter()
            .any(|c| text(&c["protocolName"]).rsplit('.').next() == Some(name))
}
fn identifier(value: &Value) -> &str {
    text(&value["typeName"])
        .split_once('.')
        .map_or(text(&value["typeName"]), |(_, n)| n)
}
fn availability() -> Value {
    json!({"LNPlatformNameWildcard":{"introducedVersion":"*"}})
}
fn declared_availability(value: &Value) -> Value {
    let mut annotations = availability();
    for attribute in array(&value["availabilityAttributes"]) {
        let platform = match text(&attribute["platform"]) {
            "iOS" => "LNPlatformNameIOS",
            "macOS" => "LNPlatformNameMACOS",
            "tvOS" => "LNPlatformNameTVOS",
            "watchOS" => "LNPlatformNameWATCHOS",
            "visionOS" => "LNPlatformNameVISIONOS",
            // Xcode has no separate registration entry for macCatalyst.
            _ => continue,
        };
        for key in ["introducedVersion", "deprecatedVersion", "obsoletedVersion"] {
            if let Some(version) = attribute[key].as_str() {
                annotations[platform][key] = json!(version);
            }
        }
        if attribute["isDeprecated"] == true {
            annotations[platform]["deprecatedVersion"] = json!("*");
        }
        if attribute["isUnavailable"] == true {
            annotations[platform]["obsoletedVersion"] = json!("*");
        }
    }
    annotations
}
fn visibility() -> Value {
    json!({"assistantOnly":false,"isDiscoverable":true})
}
fn localized(key: &str) -> Value {
    json!({"alternatives":[],"key":key})
}

/// A constant string, including a resource or display representation initializer.
fn literal(value: &Value) -> Result<String, String> {
    if value["valueKind"] == "RawLiteral" {
        return Ok(text(&value["value"]).to_string());
    }
    if value["valueKind"] == "InitCall" {
        let arguments = array(&value["value"]["arguments"]);
        let argument = arguments
            .iter()
            .find(|a| {
                matches!(
                    text(&a["label"]),
                    "title" | "name" | "key" | "stringLiteral" | "description"
                )
            })
            .or_else(|| arguments.first())
            .ok_or("a localized initializer has no literal")?;
        return literal(argument);
    }
    Err(format!(
        "expected a constant localized string, got {}",
        text(&value["valueKind"])
    ))
}

fn boolean(value: &Value, name: &str, default: bool) -> Result<bool, String> {
    let Some(property) = property(value, name) else {
        return Ok(default);
    };
    match text(&property["value"]) {
        "true" | "1" => Ok(true),
        "false" | "0" => Ok(false),
        _ => Err(format!("{name} must be a constant boolean")),
    }
}

/// Rejects an `AppIntents` protocol named `*{suffix}` that registration has no encoding for,
/// so a protocol from a newer SDK fails the build instead of registering incomplete metadata.
fn known_protocols(value: &Value, suffix: &str, known: &[&str], kind: &str) -> Result<(), String> {
    let names = array(&value["conformances"]).iter().map(text).chain(
        array(&value["allConformances"])
            .iter()
            .map(|c| text(&c["protocolName"])),
    );
    for name in names.filter_map(|n| n.strip_prefix("AppIntents.")) {
        if name.ends_with(suffix) && !known.contains(&name) {
            return Err(format!(
                "unsupported App Intents protocol '{name}' in {kind} '{}'",
                identifier(value)
            ));
        }
    }
    Ok(())
}

fn argument<'a>(value: &'a Value, label: &str) -> Option<&'a Value> {
    array(&value["value"]["arguments"])
        .iter()
        .find(|a| a["label"] == label)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RegistrationFormat {
    Xcode26,
    Current,
}

fn resolved_entity(
    value: &Value,
    types: &[Value],
    format: RegistrationFormat,
) -> Result<Value, String> {
    let mut entity = entity(value, format)?;
    entity["properties"] = json!(representations::entity_properties(
        &entity["properties"],
        types,
        schema::adopted(value, SchemaKind::Entity)?,
    )?);
    Ok(entity)
}

fn associated_type<'a>(value: &'a Value, name: &str) -> Option<&'a str> {
    array(&value["associatedTypeAliases"])
        .iter()
        .find(|a| a["typeAliasName"] == name)
        .map(|a| text(&a["substitutedTypeName"]))
}

/// The mangled names of the packages the target's `AppIntentsPackage` includes, or `None` when
/// the target declares no package.
pub(super) fn package_includes(types: &[Value]) -> Result<Option<Vec<String>>, String> {
    let Some(package) = types.iter().find(|t| conforms(t, "AppIntentsPackage")) else {
        return Ok(None);
    };
    let Some(included) = property(package, "includedPackages") else {
        return Ok(Some(Vec::new()));
    };
    let invalid = || {
        format!(
            "includedPackages of '{}' must be a constant list of package types",
            identifier(package)
        )
    };
    if included["valueKind"] != "Array" {
        return Err(invalid());
    }
    array(&included["value"])
        .iter()
        .map(|item| {
            item["value"]["mangledName"]
                .as_str()
                .filter(|_| item["valueKind"] == "Type")
                .map(str::to_owned)
                .ok_or_else(invalid)
        })
        .collect::<Result<_, _>>()
        .map(Some)
}

/// Declarations that stand in for a dependency's enums, entities and queries, so this target's
/// parameters can use them. Extraction doesn't register them again.
pub(super) fn dependency_types(registration: &Value) -> Vec<Value> {
    let mut types = Vec::new();
    for value in array(&registration["enums"]) {
        types.push(json!({
            "typeName":value["fullyQualifiedTypeName"],"dependency":true,
            "conformances":["AppIntents.AppEnum"],"associatedTypeAliases":[],"properties":[],
        }));
    }
    for value in registration["entities"]
        .as_object()
        .into_iter()
        .flat_map(|e| e.values())
    {
        let mut conformances = vec!["AppIntents.AppEntity"];
        if value["transient"] == true {
            conformances.push("AppIntents.TransientAppEntity");
        }
        let query = registration["queries"]
            .as_object()
            .into_iter()
            .flat_map(|q| q.values())
            .find(|q| q["defaultQueryForEntity"] == true && q["entityType"] == value["typeName"]);
        let aliases: Vec<Value> = query
            .map(|q| json!({"typeAliasName":"DefaultQuery","substitutedTypeName":q["fullyQualifiedIdentifier"]}))
            .into_iter()
            .collect();
        types.push(json!({
            "typeName":value["fullyQualifiedTypeName"],"dependency":true,
            "conformances":conformances,"associatedTypeAliases":aliases,"properties":[],
        }));
    }
    for value in registration["queries"]
        .as_object()
        .into_iter()
        .flat_map(|q| q.values())
    {
        let mut conformances = vec!["AppIntents.EntityQuery"];
        if value["capabilities"].as_u64().is_some_and(|c| c & 0x4 != 0) {
            conformances.push("AppIntents.EntityStringQuery");
        }
        types.push(json!({
            "typeName":value["fullyQualifiedIdentifier"],"dependency":true,
            "conformances":conformances,"associatedTypeAliases":[],"properties":[],
        }));
    }
    types
}

/// Adds a statically linked dependency's registration, which Xcode registers in the product
/// that links it. Enums are listed by identifier once a dependency adds any.
pub(super) fn merge_static(
    metadata: &mut Value,
    dependency: &Value,
    path: &str,
) -> Result<(), String> {
    for (key, value) in dependency.as_object().into_iter().flatten() {
        let empty = value.as_array().is_some_and(Vec::is_empty)
            || value.as_object().is_some_and(serde_json::Map::is_empty);
        if matches!(key.as_str(), "actions" | "entities" | "queries" | "enums")
            || matches!(key.as_str(), "generator" | "version" | "shortcutTileColor")
            || empty
        {
            continue;
        }
        return Err(format!(
            "{path}: '{key}' in a statically linked dependency's App Intents metadata is not supported yet"
        ));
    }
    for key in ["actions", "entities", "queries"] {
        for (name, value) in dependency[key].as_object().into_iter().flatten() {
            match metadata[key].get(name) {
                Some(existing) if existing != value => {
                    return Err(format!(
                        "{path}: '{name}' is registered by this target and by a statically linked dependency"
                    ));
                }
                Some(_) => {}
                None => metadata[key][name] = value.clone(),
            }
        }
    }
    let enums = metadata["enums"].as_array_mut().ok_or("no enums")?;
    for value in array(&dependency["enums"]) {
        match enums
            .iter()
            .find(|e| e["identifier"] == value["identifier"])
        {
            Some(existing) if existing != value => {
                return Err(format!(
                    "{path}: '{}' is registered by this target and by a statically linked dependency",
                    text(&value["identifier"])
                ));
            }
            Some(_) => {}
            None => enums.push(value.clone()),
        }
    }
    enums.sort_by(|a, b| text(&a["identifier"]).cmp(text(&b["identifier"])));
    Ok(())
}

pub(super) fn extract(types: &[Value], xcode_build: &str) -> Result<Value, String> {
    // Swift Build supplies XCODE_PRODUCT_BUILD_VERSION. Xcode 26 uses the 17-series builds.
    let format = match xcode_build.as_bytes() {
        [b'1', b'7', b'A'..=b'Z', ..] => RegistrationFormat::Xcode26,
        _ => RegistrationFormat::Current,
    };
    if types
        .iter()
        .filter(|t| conforms(t, "AppShortcutsProvider"))
        .count()
        > 1
    {
        return Err("an app must have a single AppShortcutsProvider".into());
    }
    if types
        .iter()
        .any(|t| conforms(t, "_AssistantIntentsProvider"))
    {
        return Err("assistant schema metadata is not supported yet".into());
    }
    let mut result = json!({"actions":{},"assistantEntities":[],"assistantIntentNegativePhrases":[],"assistantIntents":[],"autoShortcuts":[],"entities":{},"enums":[],"generator":{"name":"sweetpad","version":env!("CARGO_PKG_VERSION")},"negativePhrases":[],"queries":{},"shortcutTileColor":14,"version":1});
    for value in types {
        // Swift emits Never's imported conformances when a source extends it.
        // This uninhabited type is a protocol placeholder, not an app action.
        if value["typeName"] == "Swift.Never" || value["dependency"] == true {
            continue;
        }
        let id = identifier(value);
        // A union registers through its generated cases enum and the parameters that use it.
        if conforms(value, "AppUnionValueCasesProviding") {
            result["enums"]
                .as_array_mut()
                .unwrap()
                .push(representations::union_cases(value, types, format)?);
            continue;
        }
        if conforms(value, "AppUnionValue") {
            continue;
        }
        if conforms(value, "AppEnum") {
            result["enums"]
                .as_array_mut()
                .unwrap()
                .push(enumeration(value, format)?);
        }
        if conforms(value, "AppEntity") {
            result["entities"][id] = resolved_entity(value, types, format)?;
        }
        if conforms(value, "EntityQuery") {
            result["queries"][id] = query(value, types)?;
        }
        if conforms(value, "AppIntent") || conforms(value, "WidgetConfigurationIntent") {
            let action = action(value, types, format)?;
            let key = text(&action["identifier"]).to_owned();
            result["actions"][key] = action;
        }
        if conforms(value, "AppShortcutsProvider") {
            result["autoShortcutProviderMangledName"] = value["mangledTypeName"].clone();
            result["autoShortcuts"] = shortcuts(value, types)?;
            if let Some(color) = property(value, "shortcutTileColor") {
                let name = text(&color["value"]["name"]);
                let index = TILE_COLORS
                    .iter()
                    .position(|c| *c == name)
                    .filter(|_| color["valueKind"] == "Enum")
                    .ok_or_else(|| format!("unsupported shortcutTileColor '{name}'"))?;
                result["shortcutTileColor"] = json!(index);
            }
            if let Some(negatives) = property(value, "negativePhrases") {
                let phrases = argument(negatives, "phrases")
                    .filter(|_| negatives["value"]["type"] == "AppIntents.NegativeAppShortcutPhrases")
                    .filter(|p| p["valueKind"] == "Array")
                    .ok_or("negativePhrases must construct NegativeAppShortcutPhrases from constant phrases")?;
                result["negativePhrases"] = array(&phrases["value"])
                    .iter()
                    .map(|p| phrase(p, &[]).map(|p| json!({"phrase":localized(&p)})))
                    .collect::<Result<Vec<_>, _>>()?
                    .into();
            }
        }
    }
    Ok(result)
}

/// One entry per shortcut, keyed by its first phrase, with the intent's title and each of its
/// entity and enum parameters: the type it names, and that type's titles.
pub(super) fn strings_data(types: &[Value], metadata: &Value) -> Option<Value> {
    let provider = types.iter().find(|t| conforms(t, "AppShortcutsProvider"))?;
    let property = property(provider, "appShortcuts")?;
    let mut entries = Vec::new();
    for (index, shortcut) in array(&metadata["autoShortcuts"]).iter().enumerate() {
        let phrases: Vec<&Value> = array(&shortcut["phraseTemplates"])
            .iter()
            .map(|p| &p["key"])
            .collect();
        let action = &metadata["actions"][text(&shortcut["actionIdentifier"])];
        let (kinds, titles) = phrase_parameters(action, metadata);
        entries.push(json!({
            "appShortcutMetadata":[{"actionIdentifier":shortcut["actionIdentifier"],"index":index,"parameterDisplayRepresentations":titles,"parameterTypes":kinds,"title":action["title"]["key"]}],
            "key":phrases.first(),"location":{"startingColumn":0,"startingLine":property["line"]},"values":phrases,
        }));
    }
    let negatives: Vec<&Value> = array(&metadata["negativePhrases"])
        .iter()
        .map(|p| &p["phrase"]["key"])
        .collect();
    if let Some(first) = negatives.first() {
        entries.push(json!({
            "appShortcutMetadata":[{"actionIdentifier":"","index":-1,"parameterDisplayRepresentations":{},"parameterTypes":{}}],
            "key":first,"values":negatives,
        }));
    }
    Some(json!({"source":property["file"],"tables":{"AppShortcuts":entries},"version":2}))
}

/// The type each entity or enum parameter of a registered action names, and the titles a
/// phrase can say for that type: an entity's type name, or an enum's case titles.
pub(super) fn phrase_parameters(
    action: &Value,
    metadata: &Value,
) -> (
    serde_json::Map<String, Value>,
    serde_json::Map<String, Value>,
) {
    let mut kinds = serde_json::Map::new();
    let mut titles = serde_json::Map::new();
    for parameter in array(&action["parameters"]) {
        let kind = &parameter["valueType"];
        let (id, names) = if let Some(id) = kind.pointer("/linkEnumeration/wrapper/identifier") {
            let cases = array(&metadata["enums"])
                .iter()
                .find(|e| e["identifier"] == *id)
                .map(|e| array(&e["cases"]))
                .unwrap_or_default();
            let names: Vec<Value> = cases
                .iter()
                .map(|c| c["displayRepresentation"]["title"]["key"].clone())
                .collect();
            (id, names)
        } else if let Some(id) = kind.pointer("/entity/wrapper/typeName") {
            let name = &metadata["entities"][text(id)]["displayTypeName"]["key"];
            (id, vec![name.clone()])
        } else {
            continue;
        };
        kinds.insert(text(&parameter["name"]).to_owned(), id.clone());
        titles.insert(text(id).to_owned(), Value::Array(names));
    }
    (kinds, titles)
}

/// A migrated SiriKit intent's constant class name. Xcode registers a migrated intent with a
/// computed class name like any other intent, under its type name.
fn custom_intent_class_name(value: &Value) -> Option<String> {
    conforms(value, "CustomIntentMigratedAppIntent")
        .then(|| static_property(value, "intentClassName"))
        .flatten()
        .and_then(|class_name| literal(class_name).ok())
}

/// The registered identifier. A migrated SiriKit intent keeps its custom intent class name.
fn action_identifier(value: &Value) -> String {
    custom_intent_class_name(value).unwrap_or_else(|| identifier(value).to_owned())
}

fn authentication_policy(value: &Value, id: &str) -> Result<u8, String> {
    let Some(policy) = static_property(value, "authenticationPolicy") else {
        return Ok(0);
    };
    match text(&policy["value"]["name"]) {
        "alwaysAllowed" => Ok(0),
        "requiresAuthentication" => Ok(1),
        "requiresLocalDeviceAuthentication" => Ok(2),
        name => Err(format!(
            "unsupported authenticationPolicy '{name}' in intent '{id}'"
        )),
    }
}

fn action(value: &Value, types: &[Value], format: RegistrationFormat) -> Result<Value, String> {
    let id = identifier(value);
    let known: Vec<&str> = EMPTY_SYSTEM_PROTOCOLS
        .iter()
        .map(|(swift_protocol, _)| *swift_protocol)
        .chain(KNOWN_INTENT_PROTOCOLS.iter().copied())
        .collect();
    known_protocols(value, "Intent", &known, "intent")?;
    let widget = conforms(value, "WidgetConfigurationIntent");
    // Widget and control configuration intents stay out of the top-level action list unless
    // they implement `perform()`.
    let configuration = (widget || conforms(value, "ControlConfigurationIntent"))
        && alias(value, "PerformResult").is_none_or(|result| result == "Swift.Never");
    let snippet = conforms(value, "SnippetIntent");
    let modes = explicit_modes(value, id)?;
    let open = match modes {
        Some(mask) => mask & 0b0110 != 0,
        None => open_app_when_run(value, id)?,
    };
    let (flags, output) = action_result(value, types)?;
    // Native registration hides a snippet without an output value unless the author opts in.
    let discoverable = boolean(value, "isDiscoverable", !snippet || output.is_some())?;
    let authentication = authentication_policy(value, id)?;
    let schema = schema::adopted(value, SchemaKind::Intent)?;
    // A schema intent takes its title from the schema, and registers none of its own.
    let title = match static_property(value, "title") {
        Some(title) => Some(literal(title)?),
        None if schema.is_some() => None,
        None => return Err(format!("intent '{id}' has no constant title")),
    };
    let mut action = json!({
        "assistantDefinedSchemaTraits":[],"assistantDefinedSchemas":[],"authenticationPolicy":authentication,
        "availabilityAnnotations":declared_availability(value),"effectiveBundleIdentifiers":[],
        "fullyQualifiedTypeName":value["typeName"],"identifier":action_identifier(value),"isAuthPolExplicit":static_property(value,"authenticationPolicy").is_some(),
        "mangledTypeName":value["mangledTypeName"],
        "mangledTypeNameByBundleIdentifier":{},"mangledTypeNameByBundleIdentifierV2":{},
        "mangledTypeNameV2":value["mangledTypeName"],"openAppWhenRun":open,
        "isDiscoverable":discoverable && !configuration,"outputFlags":flags,"parameters":[],"presentationStyle":0,
        "requiredCapabilities":[],"supportedModes":modes.unwrap_or_else(|| supported_modes(value, open)),
        "systemProtocolMetadata":[],"systemProtocolMetadataV2":[],"systemProtocols":[],
        "typeSpecificMetadata":[],"visibilityMetadata":visibility(),
    });
    if let Some(title) = title {
        action["title"] = localized(&title);
    }
    action["visibilityMetadata"]["isDiscoverable"] = json!(discoverable);
    if let Some(class_name) = custom_intent_class_name(value) {
        action["customIntentClassName"] = json!(class_name);
    }
    if conforms(value, "DeprecatedAppIntent") {
        action["deprecationMetadata"] = deprecation(value, types, id)?;
    }
    for (protocol, metadata) in system_protocols(value, modes, id)? {
        action["systemProtocolMetadata"]
            .as_array_mut()
            .unwrap()
            .extend([json!(protocol), metadata]);
        action["systemProtocols"]
            .as_array_mut()
            .unwrap()
            .push(json!(protocol));
    }
    if let Some(schema) = schema {
        schema.register_intent(&mut action, format);
    }
    action["systemProtocolMetadataV2"] = action["systemProtocolMetadata"].clone();
    if let Some(entity_metadata) = entity_action_metadata(value, types, format, id)? {
        action["typeSpecificMetadata"]
            .as_array_mut()
            .unwrap()
            .extend(entity_metadata);
    }
    if let Some(description) = static_property(value, "description") {
        action["descriptionMetadata"] = queries::description_metadata(description)?;
    }
    for parameter in properties(value).iter().filter(|p| {
        array(&p["propertyWrappers"])
            .iter()
            .any(|w| text(&w["type"]).ends_with(".IntentParameter"))
    }) {
        action["parameters"]
            .as_array_mut()
            .unwrap()
            .push(parameters::parameter(parameter, types, format, schema)?);
    }
    if let Some(schema) = schema {
        schema.register_traits(&mut action, id)?;
    }
    if let Some(summary) = summary::action_summary(value, id, array(&action["parameters"]))? {
        action["actionConfiguration"] = summary;
    }
    if let Some(output) = output {
        action["outputType"] = output;
    }
    Ok(action)
}

/// Protocols that emit `systemProtocols` and `systemProtocolMetadata` (`V2`) entries
/// with an empty payload (`{"empty":{}}`).
const EMPTY_SYSTEM_PROTOCOLS: &[(&str, &str)] = &[
    (
        "CancellableIntent",
        "com.apple.link.systemProtocol.Cancellable",
    ),
    (
        "ControlConfigurationIntent",
        "com.apple.link.systemProtocol.ControlConfiguration",
    ),
    (
        "ForegroundContinuableIntent",
        "com.apple.link.systemProtocol.ForegroundContinuable",
    ),
    (
        "LongRunningIntent",
        "com.apple.link.systemProtocol.LongRunning",
    ),
    (
        "ProgressReportingIntent",
        "com.apple.link.systemProtocol.ProgressReporting",
    ),
    (
        "SetFocusFilterIntent",
        "com.apple.link.systemProtocol.FocusConfiguration",
    ),
    ("SetValueIntent", "com.apple.link.systemProtocol.SetValue"),
    (
        "URLRepresentableIntent",
        "com.apple.link.systemProtocol.URLRepresentable",
    ),
    (
        "WidgetConfigurationIntent",
        "com.apple.link.systemProtocol.WidgetConfiguration",
    ),
    ("SnippetIntent", "com.apple.link.systemProtocol.Snippet"),
    (
        "AudioPlaybackIntent",
        "com.apple.link.systemProtocol.AudioStarting",
    ),
    (
        "AudioStartingIntent",
        "com.apple.link.systemProtocol.AudioStarting",
    ),
    (
        "AudioRecordingIntent",
        "com.apple.link.systemProtocol.AudioRecording",
    ),
    (
        "CameraCaptureIntent",
        "com.apple.link.systemProtocol.CameraCapture",
    ),
    ("DeleteIntent", "com.apple.link.systemProtocol.DeleteEntity"),
    (
        "LiveActivityIntent",
        "com.apple.link.systemProtocol.SessionStarting",
    ),
    (
        "LiveActivityStartingIntent",
        "com.apple.link.systemProtocol.SessionStarting",
    ),
    ("OpenIntent", "com.apple.link.systemProtocol.OpenEntity"),
    (
        "PauseWorkoutIntent",
        "com.apple.link.systemProtocol.PauseWorkout",
    ),
    (
        "PushToTalkTransmissionIntent",
        "com.apple.link.systemProtocol.PushToTalkTransmission",
    ),
    (
        "ResumeWorkoutIntent",
        "com.apple.link.systemProtocol.ResumeWorkout",
    ),
    ("StartDiveIntent", "com.apple.link.systemProtocol.StartDive"),
    (
        "StartWorkoutIntent",
        "com.apple.link.systemProtocol.StartWorkout",
    ),
    ("UndoableIntent", "com.apple.link.systemProtocol.Undoable"),
];

/// Every `*Intent` protocol in the iOS 27.2 SDK that registration encodes. The ones outside
/// the system protocol tables register nothing beyond their own fields.
const KNOWN_INTENT_PROTOCOLS: &[&str] = &[
    "AppIntent",
    "SystemIntent",
    "PlayVideoIntent",
    "ShowInAppSearchResultsIntent",
    "CustomIntentMigratedAppIntent",
    "DeprecatedAppIntent",
    "PredictableIntent",
    "TargetContentProvidingIntent",
    "AssistantSchemaIntent",
    "AssistantIntent",
];

const OPEN_APP_PROTOCOLS: [&str; 4] = [
    "CameraCaptureIntent",
    "PlayVideoIntent",
    "ShowInAppSearchResultsIntent",
    "StartWorkoutIntent",
];

fn open_app_when_run(value: &Value, id: &str) -> Result<bool, String> {
    let requires_open_app = OPEN_APP_PROTOCOLS
        .into_iter()
        .find(|protocol| conforms(value, protocol));
    let default_open = requires_open_app.is_some() || conforms(value, "OpenIntent");
    let open = boolean(value, "openAppWhenRun", default_open)?;
    if let Some(protocol) = requires_open_app
        && !open
    {
        return Err(format!(
            "'{protocol}' requires openAppWhenRun to be true in intent '{id}'"
        ));
    }
    Ok(open)
}

/// An explicit `supportedModes` as Xcode registers it: background is 1, foreground and
/// `.foreground(.immediate)` are 2, `.foreground(.deferred)` is 4 and `.foreground(.dynamic)` is 8.
/// An intent with an immediate or deferred foreground mode opens the app when run.
fn explicit_modes(value: &Value, id: &str) -> Result<Option<u8>, String> {
    let Some(modes) = static_property(value, "supportedModes") else {
        return Ok(None);
    };
    let combined = static_property(value, "openAppWhenRun").is_some()
        || conforms(value, "ForegroundContinuableIntent")
        || conforms(value, "OpenIntent")
        || OPEN_APP_PROTOCOLS.iter().any(|p| conforms(value, p));
    if combined {
        return Err(format!(
            "intent '{id}' combines supportedModes with a protocol or openAppWhenRun that also sets its modes"
        ));
    }
    let items: Vec<&Value> = if modes["valueKind"] == "Array" {
        array(&modes["value"]).iter().collect()
    } else {
        vec![modes]
    };
    items
        .into_iter()
        .try_fold(0, |mask, item| {
            intent_mode(item).map(|mode| mask | mode).ok_or_else(|| {
                format!("supportedModes must be constant IntentModes in intent '{id}'")
            })
        })
        .map(Some)
}

fn intent_mode(item: &Value) -> Option<u8> {
    match (
        text(&item["valueKind"]),
        text(&item["value"]["memberLabel"]),
    ) {
        ("MemberReference", "background") => Some(1),
        ("MemberReference", "foreground") => Some(2),
        ("StaticFunctionCall", "foreground") => match array(&item["value"]["arguments"]) {
            [mode] if mode["valueKind"] == "MemberReference" => {
                match text(&mode["value"]["memberLabel"]) {
                    "immediate" => Some(2),
                    "deferred" => Some(4),
                    "dynamic" => Some(8),
                    _ => None,
                }
            }
            _ => None,
        },
        _ => None,
    }
}

fn supported_modes(value: &Value, open: bool) -> u8 {
    // A foreground-continuable intent registers its own pair of modes.
    match (conforms(value, "ForegroundContinuableIntent"), open) {
        (false, false) => 1,
        (false, true) => 2,
        (true, true) => 4,
        (true, false) => 8,
    }
}

fn deprecation(value: &Value, types: &[Value], id: &str) -> Result<Value, String> {
    let call = static_property(value, "deprecation")
        .filter(|p| p["valueKind"] == "InitCall")
        .ok_or_else(|| format!("intent '{id}' has no constant deprecation"))?;
    let message = argument(call, "message")
        .map(|message| {
            literal(message).map_err(|_| {
                format!("intent '{id}' has a computed deprecation message, which Xcode fails the build on")
            })
        })
        .transpose()?;
    // Xcode registers this placeholder when the deprecation names only a replacement.
    let mut metadata = json!({"messageText":localized(message.as_deref().unwrap_or("Deprecated"))});
    if let Some(replacement) =
        argument(call, "replacedBy").filter(|r| r["valueKind"] != "NilLiteral")
    {
        let name = text(&replacement["value"]["type"]);
        let target = types
            .iter()
            .find(|t| replacement["valueKind"] == "Type" && t["typeName"] == name)
            .ok_or_else(|| {
                format!("unsupported deprecation replacement '{name}' in intent '{id}'")
            })?;
        metadata["replacedByIntentIdentifier"] = json!(action_identifier(target));
    }
    Ok(metadata)
}

fn system_protocols(
    value: &Value,
    modes: Option<u8>,
    id: &str,
) -> Result<Vec<(&'static str, Value)>, String> {
    let mut result: Vec<(&'static str, Value)> = Vec::new();
    let mut push = |protocol: &'static str, metadata: Value| {
        if !result.iter().any(|(existing, _)| *existing == protocol) {
            result.push((protocol, metadata));
        }
    };
    for (swift_protocol, link_protocol) in EMPTY_SYSTEM_PROTOCOLS {
        if conforms(value, swift_protocol) {
            push(link_protocol, json!({"empty":{}}));
        }
    }
    // A deferred or dynamic foreground mode makes the intent foreground-continuable.
    if modes.is_some_and(|mask| mask & 0b1100 != 0) {
        push(
            "com.apple.link.systemProtocol.ForegroundContinuable",
            json!({"empty":{}}),
        );
    }
    if conforms(value, "PlayVideoIntent") {
        let categories = enum_array_property(
            value,
            "supportedCategories",
            &["movies", "tv", "freeform"],
            id,
        )?
        .ok_or_else(|| format!("PlayVideoIntent '{id}' has no constant supportedCategories"))?;
        push(
            "com.apple.link.systemProtocol.PlayVideo",
            json!({"playVideo":{"supportedCategories":categories}}),
        );
    }
    if conforms(value, "ShowInAppSearchResultsIntent") {
        let criteria = associated_type(value, "Criteria").unwrap_or_default();
        if criteria != "AppIntents.StringSearchCriteria" {
            return Err(format!(
                "unsupported ShowInAppSearchResultsIntent criteria '{criteria}' in intent '{id}'"
            ));
        }
        let scopes = enum_array_property(
            value,
            "searchScopes",
            &["general", "movies", "tv", "freeformVideo"],
            id,
        )?
        .filter(|scopes| !scopes.is_empty())
        .unwrap_or_else(|| vec!["general".to_owned()]);
        push(
            "com.apple.link.systemProtocol.ShowInAppStringSearchResults",
            json!({"showInAppStringSearchResults":{"searchScopes":scopes}}),
        );
    }
    Ok(result)
}

fn enum_array_property(
    value: &Value,
    name: &str,
    allowed: &[&str],
    id: &str,
) -> Result<Option<Vec<String>>, String> {
    let Some(prop) = properties(value)
        .iter()
        .find(|p| p["label"] == name && p["isStatic"] == "true")
    else {
        return Ok(None);
    };
    if prop["valueKind"] != "Array" {
        return Err(format!("{name} must be a constant array in intent '{id}'"));
    }
    let mut items = Vec::new();
    for item in array(&prop["value"]) {
        let case = text(&item["value"]["name"]);
        if item["valueKind"] != "Enum" || !allowed.contains(&case) {
            return Err(format!("unsupported {name} case '{case}' in intent '{id}'"));
        }
        items.push(case.to_owned());
    }
    Ok(Some(items))
}

fn entity_action_metadata(
    value: &Value,
    types: &[Value],
    format: RegistrationFormat,
    id: &str,
) -> Result<Option<[Value; 4]>, String> {
    let alias = if conforms(value, "OpenIntent") {
        "Value"
    } else if conforms(value, "DeleteIntent") {
        "Entity"
    } else {
        return Ok(None);
    };
    let target_name = associated_type(value, alias)
        .ok_or_else(|| format!("intent '{id}' has no {alias} associated type"))?;
    let target = types
        .iter()
        .find(|t| t["typeName"] == target_name)
        .ok_or_else(|| format!("unsupported target type '{target_name}' in intent '{id}'"))?;
    let metadata = if conforms(target, "AppEntity") {
        json!({"entityMetadata":{"wrapper":resolved_entity(target, types, format)?}})
    } else if conforms(target, "AppEnum") {
        json!({"enumMetadata":{"wrapper":enumeration(target, format)?}})
    } else {
        return Err(format!(
            "unsupported target type '{target_name}' in intent '{id}'"
        ));
    };
    Ok(Some([
        json!("LNActionTypeMetadataKeyEntityType"),
        json!({"string":{"wrapper":identifier(target)}}),
        json!("LNActionTypeMetadataKeyEntityMetadata"),
        metadata,
    ]))
}

fn action_result(value: &Value, types: &[Value]) -> Result<(u8, Option<Value>), String> {
    let id = identifier(value);
    let mut flags = 0;
    let mut output = None;
    for alias in array(&value["associatedTypeAliases"])
        .iter()
        .filter(|a| a["typeAliasName"] == "PerformResult")
    {
        // An intent that never returns, such as a configuration or URL-opening intent.
        if alias["substitutedTypeName"] == "Swift.Never" {
            flags |= 8;
        }
        for requirement in array(&alias["opaqueTypeProtocolRequirements"]) {
            match text(requirement) {
                "AppIntents.OpensIntent" => flags |= 1,
                "AppIntents.ShowsSnippetView" => flags |= 2,
                "AppIntents.ProvidesDialog" => flags |= 4,
                "AppIntents.ShowsSnippetIntent" => flags |= 32,
                "AppIntents.IntentResult" | "AppIntents.ReturnsValue" => {}
                name if name.starts_with("AppIntents.") => {
                    return Err(format!(
                        "unsupported App Intents result protocol '{name}' in intent '{id}'"
                    ));
                }
                _ => {}
            }
        }
        for requirement in array(&alias["opaqueTypeSameTypeRequirements"])
            .iter()
            .filter(|r| r["typeAliasName"] == "AppIntents.IntentResult.Value")
        {
            output = Some(parameters::value_type(
                text(&requirement["substitutedTypeName"]),
                types,
            )?);
        }
    }
    Ok((flags, output))
}

/// `ShortcutTileColor`'s cases, numbered as Xcode registers them.
const TILE_COLORS: [&str; 15] = [
    "red",
    "orange",
    "tangerine",
    "yellow",
    "lime",
    "teal",
    "lightBlue",
    "blue",
    "navy",
    "grape",
    "purple",
    "pink",
    "grayBlue",
    "grayGreen",
    "grayBrown",
];

fn shortcuts(provider: &Value, types: &[Value]) -> Result<Value, String> {
    let value =
        property(provider, "appShortcuts").ok_or("an AppShortcutsProvider has no appShortcuts")?;
    let mut items = Vec::new();
    shortcut_items(value, types, &mut items, &mut availability())?;
    Ok(Value::Array(items))
}

/// An `if #available` block's platforms as registration annotations, for the platforms Xcode
/// registers.
fn block_availability(member: &Value) -> Value {
    let mut annotations = availability();
    for attribute in array(&member["availabilityAttributes"]) {
        let platform = match text(&attribute["platform"]) {
            "iOS" => "LNPlatformNameIOS",
            "macOS" => "LNPlatformNameMACOS",
            "tvOS" => "LNPlatformNameTVOS",
            "watchOS" => "LNPlatformNameWATCHOS",
            "visionOS" => "LNPlatformNameVISIONOS",
            _ => continue,
        };
        annotations[platform] = json!({"introducedVersion": attribute["minVersion"]});
    }
    annotations
}

/// The shortcuts a builder lists. Xcode gives each shortcut the platforms of the last
/// `if #available` block before or around it, including a shortcut after the block, and
/// skips one in a nested block, which the compiler records as an empty element.
fn shortcut_items(
    value: &Value,
    types: &[Value],
    items: &mut Vec<Value>,
    current: &mut Value,
) -> Result<(), String> {
    match text(&value["valueKind"]) {
        "Builder" => {
            for member in array(&value["value"]["members"]) {
                match text(&member["kind"]) {
                    "buildExpression" => shortcut_items(&member["element"], types, items, current)?,
                    "buildLimitedAvailability" if array(&member["elseElements"]).is_empty() => {
                        *current = block_availability(member);
                        for element in array(&member["ifElements"]) {
                            let element = &element["element"];
                            if element.as_object().is_some_and(serde_json::Map::is_empty) {
                                continue;
                            }
                            shortcut_items(element, types, items, current)?;
                        }
                    }
                    kind => {
                        return Err(format!("unsupported AppShortcuts builder member '{kind}'"));
                    }
                }
            }
        }
        "Array" => {
            for item in array(&value["value"]) {
                shortcut_items(item, types, items, current)?;
            }
        }
        "InitCall" if value["value"]["type"] == "AppIntents.AppShortcut" => {
            let intent = argument(value, "intent").ok_or("an AppShortcut has no intent")?;
            // A shortcut names the intent by its registered identifier, which is the
            // custom intent class name for a migrated SiriKit intent.
            let intent = match types.iter().find(|t| t["typeName"] == intent["type"]) {
                Some(declaration) => action_identifier(declaration),
                None => text(&intent["type"])
                    .split_once('.')
                    .map_or(text(&intent["type"]), |(_, n)| n)
                    .to_owned(),
            };
            let phrases = argument(value, "phrases").ok_or("an AppShortcut has no phrases")?;
            let templates = array(&phrases["value"])
                .iter()
                .map(|p| phrase(p, types).map(|s| localized(&s)))
                .collect::<Result<Vec<_>, _>>()?;
            for argument in array(&value["value"]["arguments"]) {
                let label = text(&argument["label"]);
                if !matches!(
                    label,
                    "intent"
                        | "phrases"
                        | "shortTitle"
                        | "systemImageName"
                        | "parameterPresentation"
                ) {
                    return Err(format!("unsupported AppShortcut argument '{label}'"));
                }
            }
            let given =
                |label: &str| argument(value, label).filter(|a| a["valueKind"] != "NilLiteral");
            // Without them, Xcode registers no short title and an empty image name.
            let image = given("systemImageName")
                .map(literal)
                .transpose()?
                .unwrap_or_default();
            let mut item = json!({"actionIdentifier":intent,"availabilityAnnotations":current.clone(),"phraseTemplates":templates,"systemImageName":image});
            if let Some(title) = given("shortTitle") {
                item["shortTitle"] = localized(&literal(title)?);
            }
            if let Some(presentation) = given("parameterPresentation")
                && let Some(presentation) = parameter_presentation(presentation)?
            {
                item["parameterPresentation"] = presentation;
            }
            items.push(item);
        }
        kind => return Err(format!("unsupported AppShortcuts builder value '{kind}'")),
    }
    Ok(())
}

/// A shortcut's `ParameterPresentation`: the parameter, a summary that names it, and the option
/// collections. Xcode registers none for a summary that doesn't name the parameter.
fn parameter_presentation(value: &Value) -> Result<Option<Value>, String> {
    let invalid = |what: &str| format!("unsupported AppShortcut parameterPresentation {what}");
    let path = argument(value, "for").ok_or_else(|| invalid("parameter"))?;
    let [component] = array(&path["value"]["components"]) else {
        return Err(invalid("parameter"));
    };
    let name = text(&component["label"])
        .strip_prefix('$')
        .ok_or_else(|| invalid("parameter"))?;
    let summary = argument(value, "summary").ok_or_else(|| invalid("summary"))?;
    let mut format = String::new();
    let mut named = Vec::new();
    let mut table = None;
    for argument in array(&summary["value"]["arguments"]) {
        match (text(&argument["label"]), text(&argument["valueKind"])) {
            ("", "RawLiteral") => format.push_str(text(&argument["value"])),
            ("", "InterpolatedStringLiteral") => {
                for segment in array(&argument["value"]["segments"]) {
                    match text(&segment["valueKind"]) {
                        "RawLiteral" => format.push_str(text(&segment["value"])),
                        "KeyPath" => {
                            let [component] = array(&segment["value"]["components"]) else {
                                return Err(invalid("summary"));
                            };
                            let segment = text(&component["label"])
                                .strip_prefix('$')
                                .ok_or_else(|| invalid("summary"))?;
                            let _ = write!(format, "${{{segment}}}");
                            named.push(segment.to_owned());
                        }
                        _ => return Err(invalid("summary")),
                    }
                }
            }
            ("table", "NilLiteral") => {}
            ("table", "RawLiteral") => table = Some(text(&argument["value"]).to_owned()),
            _ => return Err(invalid("summary")),
        }
    }
    if !named.iter().any(|n| n == name) {
        return Ok(None);
    }
    let collections = argument(value, "optionsCollections")
        .filter(|c| c["valueKind"] == "Builder")
        .ok_or_else(|| invalid("options collections"))?;
    let mut options = Vec::new();
    for member in array(&collections["value"]["members"]) {
        let collection = &member["element"];
        if member["kind"] != "buildExpression"
            || !text(&collection["value"]["type"])
                .starts_with("AppIntents.AppShortcutOptionsCollection<")
        {
            return Err(invalid("options collection"));
        }
        let mut option = json!({});
        for argument in array(&collection["value"]["arguments"]) {
            match (text(&argument["label"]), text(&argument["valueKind"])) {
                ("", "InitCall") | ("systemImageName", "NilLiteral") => {}
                ("title", _) => option["title"] = localized(&literal(argument)?),
                ("systemImageName", _) => option["systemImageName"] = json!(literal(argument)?),
                _ => return Err(invalid("options collection")),
            }
        }
        options.push(option);
    }
    let mut presentation = json!({
        "genericTitle":"","optionsCollection":options,"parameterIdentifier":name,
        "specificTitle":{"formatString":format,"parameterIdentifiers":named},
    });
    if let Some(table) = table {
        presentation["localizationTable"] = json!(table);
    }
    Ok(Some(presentation))
}

/// A phrase's text, with `${applicationName}` and at most one `${parameter}`, which must be an
/// entity or enum parameter. Xcode reports both rules in its App Shortcuts validator's words.
fn phrase(value: &Value, types: &[Value]) -> Result<String, String> {
    if value["valueKind"] == "RawLiteral" {
        return literal(value);
    }
    if value["valueKind"] != "InterpolatedStringLiteral" {
        return Err("AppShortcut phrases must be constant strings".into());
    }
    let mut phrase = String::new();
    let mut parameters = 0;
    for segment in array(&value["value"]["segments"]) {
        match text(&segment["valueKind"]) {
            "RawLiteral" => phrase.push_str(text(&segment["value"])),
            "Enum" if segment["value"]["name"] == "applicationName" => {
                phrase.push_str("${applicationName}");
            }
            "KeyPath" => {
                let [component] = array(&segment["value"]["components"]) else {
                    return Err("unsupported AppShortcut phrase key path".into());
                };
                let name = text(&component["label"])
                    .strip_prefix('$')
                    .ok_or("unsupported AppShortcut phrase key path")?;
                parameters += 1;
                if parameters > 1 {
                    return Err("A single phrase can only use a single parameter".into());
                }
                let kind = text(&component["type"])
                    .strip_prefix("AppIntents.IntentParameter<")
                    .and_then(|t| t.strip_suffix('>'))
                    .ok_or("unsupported AppShortcut phrase key path")?;
                let (kind, _) = parameters::optional(kind);
                if !types.iter().any(|t| {
                    t["typeName"] == kind && (conforms(t, "AppEntity") || conforms(t, "AppEnum"))
                }) {
                    return Err(format!(
                        "'AppEntity' and 'AppEnum' are the only allowed types for '{name}'"
                    ));
                }
                let _ = write!(phrase, "${{{name}}}");
            }
            _ => {
                return Err("unsupported AppShortcut phrase interpolation".into());
            }
        }
    }
    Ok(phrase)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    #[test]
    fn unknown_authentication_policies_never_fall_back_to_always_allowed() {
        let mut types: Vec<Value> = serde_json::from_str(include_str!(
            "../../../fixtures/appintents/Types.swiftconstvalues"
        ))
        .unwrap();
        let intent = types
            .iter_mut()
            .find(|t| t["typeName"] == "MetadataProbe.AuthenticatedIntent")
            .unwrap();
        let policy = intent["properties"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|p| p["label"] == "authenticationPolicy")
            .unwrap();
        policy["value"]["name"] = json!("futureAuthenticationPolicy");
        assert!(
            extract(&types, "27B52")
                .unwrap_err()
                .contains("unsupported authenticationPolicy")
        );
    }
    #[test]
    fn shortcut_localization_metadata_matches_xcode() {
        let types: Vec<Value> = serde_json::from_str(include_str!(
            "../../../fixtures/appintents/DataApp.swiftconstvalues"
        ))
        .unwrap();
        let actual = strings_data(&types, &extract(&types, "27B52").unwrap()).unwrap();
        let expected: Value = serde_json::from_str(include_str!(
            "../../../fixtures/appintents/Shortcuts.stringsdata"
        ))
        .unwrap();
        assert_eq!(actual, expected);
        // Several phrases per shortcut, and entity and enum parameters with their titles.
        let mut types: Vec<Value> = serde_json::from_str(include_str!(
            "../../../fixtures/appintents/ShortcutsProbe.swiftconstvalues"
        ))
        .unwrap();
        let source =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/appintents/ShortcutsProbe.swift");
        resolve_type_names(&mut types, &[source]).unwrap();
        types.sort_by(|a, b| text(&a["typeName"]).cmp(text(&b["typeName"])));
        let actual = strings_data(&types, &extract(&types, "27B52").unwrap()).unwrap();
        let expected: Value = serde_json::from_str(include_str!(
            "../../../fixtures/appintents/ShortcutsProbe.stringsdata"
        ))
        .unwrap();
        assert_eq!(actual, expected);
        // The negative phrases, after the shortcuts' entries.
        let mut types: Vec<Value> = serde_json::from_str(include_str!(
            "../../../fixtures/appintents/ShortcutOptionsProbe.swiftconstvalues"
        ))
        .unwrap();
        types.sort_by(|a, b| text(&a["typeName"]).cmp(text(&b["typeName"])));
        let actual = strings_data(&types, &extract(&types, "27B52").unwrap()).unwrap();
        let expected: Value = serde_json::from_str(include_str!(
            "../../../fixtures/appintents/ShortcutOptionsProbe.stringsdata"
        ))
        .unwrap();
        assert_eq!(actual, expected);
    }
    #[test]
    fn provider_options_outside_the_registered_forms_stop_extraction() {
        fn provider(types: &mut [Value]) -> &mut Value {
            types
                .iter_mut()
                .find(|t| t["typeName"] == "ShortcutOptionsProbe.Shortcuts")
                .unwrap()
        }
        let types: Vec<Value> = serde_json::from_str(include_str!(
            "../../../fixtures/appintents/ShortcutOptionsProbe.swiftconstvalues"
        ))
        .unwrap();
        let mut computed = types.clone();
        provider(&mut computed)["properties"][1]["valueKind"] = json!("Runtime");
        assert_eq!(
            extract(&computed, "27B52").unwrap_err(),
            "unsupported shortcutTileColor 'orange'"
        );
        let mut unknown = types.clone();
        provider(&mut unknown)
            .pointer_mut("/properties/0/value/members/0/element/value/arguments")
            .unwrap()
            .as_array_mut()
            .unwrap()
            .push(json!({"label": "future", "type": "Swift.Int", "valueKind": "RawLiteral", "value": 1}));
        assert_eq!(
            extract(&unknown, "27B52").unwrap_err(),
            "unsupported AppShortcut argument 'future'"
        );
    }

    #[test]
    fn shortcut_phrases_name_one_entity_or_enum_parameter() {
        let mut types: Vec<Value> = serde_json::from_str(include_str!(
            "../../../fixtures/appintents/ShortcutsProbe.swiftconstvalues"
        ))
        .unwrap();
        let provider = types
            .iter_mut()
            .find(|t| t["typeName"] == "ShortcutsProbe.Shortcuts")
            .unwrap();
        let phrase = provider
            .pointer_mut(
                "/properties/0/value/members/1/element/value/arguments/1/value/0/value/segments",
            )
            .unwrap();
        let original = phrase.clone();
        // Xcode's errors for `\(\.$text)`, a String parameter, and for two parameters.
        let text_parameter = json!({"valueKind": "KeyPath", "value": {"path": "$text", "components": [
            {"label": "$text", "type": "AppIntents.IntentParameter<Swift.String>"}]}});
        phrase.as_array_mut().unwrap()[1] = text_parameter;
        assert_eq!(
            extract(&types, "27B52").unwrap_err(),
            "'AppEntity' and 'AppEnum' are the only allowed types for 'text'"
        );
        let provider = types
            .iter_mut()
            .find(|t| t["typeName"] == "ShortcutsProbe.Shortcuts")
            .unwrap();
        let phrase = provider
            .pointer_mut(
                "/properties/0/value/members/1/element/value/arguments/1/value/0/value/segments",
            )
            .unwrap();
        *phrase = original.clone();
        let size = phrase[1].clone();
        phrase.as_array_mut().unwrap().insert(2, size);
        assert_eq!(
            extract(&types, "27B52").unwrap_err(),
            "A single phrase can only use a single parameter"
        );
    }
    fn normalize(value: &mut Value) {
        if let Some(generator) = value.get_mut("generator").and_then(Value::as_object_mut) {
            generator.remove("name");
            generator.remove("version");
        }
        // Xcode 26 writes enums in hash order, which changes between builds.
        if let Some(enums) = value.get_mut("enums").and_then(Value::as_array_mut) {
            enums.sort_by_key(|e| e["identifier"].to_string());
        }
        normalize_collections(value);
    }
    fn normalize_collections(value: &mut Value) {
        match value {
            Value::Object(object) => {
                for (key, v) in object {
                    if key == "resolvableInputTypes" || key == "systemProtocols" {
                        v.as_array_mut().unwrap().sort_by_key(Value::to_string);
                    } else if matches!(
                        key.as_str(),
                        "typeSpecificMetadata"
                            | "systemProtocolMetadata"
                            | "systemProtocolMetadataV2"
                    ) {
                        // A flat key/value list that Xcode writes in hash order.
                        let values = v.as_array_mut().unwrap();
                        let mut pairs: Vec<Vec<Value>> =
                            values.chunks(2).map(<[Value]>::to_vec).collect();
                        for pair in &mut pairs {
                            if let Some(val) = pair.get_mut(1) {
                                normalize_collections(val);
                            }
                        }
                        pairs.sort_by_key(|pair| pair[0].to_string());
                        *values = pairs.concat();
                    } else {
                        normalize_collections(v);
                    }
                }
            }
            Value::Array(values) => values.iter_mut().for_each(normalize_collections),
            _ => {}
        }
    }
    #[test]
    fn intent_enum_entity_query_and_shortcut_metadata_match_xcode() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/appintents");
        for (input, expected) in [
            ("DataApp.swiftconstvalues", "extract.actionsdata"),
            ("Types.swiftconstvalues", "Types.actionsdata"),
            ("Files.swiftconstvalues", "Files.actionsdata"),
            (
                "IntentProtocolsProbe.swiftconstvalues",
                "IntentProtocolsProbe.actionsdata",
            ),
            (
                "EntityProtocolsProbe.swiftconstvalues",
                "EntityProtocolsProbe.actionsdata",
            ),
            (
                "ResultProtocols.swiftconstvalues",
                "ResultProtocols.actionsdata",
            ),
            (
                "ContentTypesProbe.swiftconstvalues",
                "ContentTypesProbe.actionsdata",
            ),
            ("SchemasProbe.swiftconstvalues", "SchemasProbe.actionsdata"),
            (
                "SummariesProbe.swiftconstvalues",
                "SummariesProbe.actionsdata",
            ),
            (
                "ParameterOptionsProbe.swiftconstvalues",
                "ParameterOptionsProbe.actionsdata",
            ),
            (
                "ParameterLookupProbe.swiftconstvalues",
                "ParameterLookupProbe.actionsdata",
            ),
            ("QueriesProbe.swiftconstvalues", "QueriesProbe.actionsdata"),
            (
                "AssistantSchemasProbe.swiftconstvalues",
                "AssistantSchemasProbe.actionsdata",
            ),
            (
                "ResolversProbe.swiftconstvalues",
                "ResolversProbe.actionsdata",
            ),
            ("PackageProbe.swiftconstvalues", "PackageProbe.actionsdata"),
            (
                "DefaultsProbe.swiftconstvalues",
                "DefaultsProbe.actionsdata",
            ),
            (
                "ShortcutsProbe.swiftconstvalues",
                "ShortcutsProbe.actionsdata",
            ),
            (
                "ShortcutOptionsProbe.swiftconstvalues",
                "ShortcutOptionsProbe.actionsdata",
            ),
        ] {
            let mut types: Vec<Value> =
                serde_json::from_slice(&std::fs::read(dir.join(input)).unwrap()).unwrap();
            let sources: Vec<_> = std::fs::read_dir(&dir)
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .filter(|path| path.extension().is_some_and(|e| e == "swift"))
                .collect();
            resolve_assistant_schemas(&mut types, &sources).unwrap();
            resolve_type_names(&mut types, &sources).unwrap();
            // The processor entry point orders declarations by type name, as Xcode does.
            types.sort_by(|a, b| text(&a["typeName"]).cmp(text(&b["typeName"])));
            let mut actual = extract(&types, "27B52").unwrap();
            let mut expected: Value =
                serde_json::from_slice(&std::fs::read(dir.join(expected)).unwrap()).unwrap();
            normalize(&mut actual);
            normalize(&mut expected);
            assert_eq!(actual, expected, "{input}");
        }
    }
    #[test]
    fn an_app_registers_its_static_dependencies_and_their_package() {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/appintents/static");
        let dir = crate::cli::testdir::TempDir::new("sweetpad-appintents-static");
        let constants = dir.join("constants.list");
        std::fs::write(
            &constants,
            fixtures.join("App.swiftconstvalues").display().to_string(),
        )
        .unwrap();
        let statics = dir.join("statics.list");
        std::fs::write(
            &statics,
            fixtures.join("Kit.actionsdata").display().to_string(),
        )
        .unwrap();
        let args = super::super::Args {
            output: dir.join("MultiApp.app"),
            module: "MultiApp".into(),
            version: "27B52".into(),
            constants: vec![constants],
            static_dependencies: vec![statics],
            ..super::super::Args::default()
        };
        super::super::run(&args).unwrap();
        let output = dir.join("MultiApp.app/Metadata.appintents");
        let read = |path: &Path| -> Value {
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
        };
        let mut actual = read(&output.join("extract.actionsdata"));
        let mut expected = read(&fixtures.join("MultiApp.actionsdata"));
        normalize(&mut actual);
        normalize(&mut expected);
        assert_eq!(actual, expected);
        assert_eq!(
            read(&output.join("extract.packagedata")),
            read(&fixtures.join("MultiApp.packagedata"))
        );
    }
    #[test]
    fn content_types_xcode_rejects_stop_extraction() {
        let types: Vec<Value> = serde_json::from_str(include_str!(
            "../../../fixtures/appintents/ContentTypesRejected.swiftconstvalues"
        ))
        .unwrap();
        let rejected: Vec<String> = serde_json::from_str(include_str!(
            "../../../fixtures/appintents/ContentTypesRejected.json"
        ))
        .unwrap();
        let entity = types
            .iter()
            .position(|t| property(t, "supportedContentTypes").is_some())
            .unwrap();
        let listed = array(&property(&types[entity], "supportedContentTypes").unwrap()["value"]);
        // Xcode 27.2 rejects only what Xcode named; Xcode 26 rejects every constant in the probe.
        for item in listed {
            let member = text(&item["value"]["memberLabel"]);
            let mut single = types.clone();
            let index = single[entity]["properties"]
                .as_array()
                .unwrap()
                .iter()
                .position(|p| p["label"] == "supportedContentTypes")
                .unwrap();
            single[entity]["properties"][index]["value"] = json!([item]);
            let error = format!("unsupported content type 'UTType.{member}'");
            for (build, rejects) in [
                ("27B52", rejected.iter().any(|r| r == member)),
                ("17F113", true),
            ] {
                match extract(&single, build) {
                    Err(message) => assert!(
                        rejects && message.contains(&error),
                        "{build} {member}: {message}"
                    ),
                    Ok(_) => assert!(!rejects, "{build} accepted UTType.{member}"),
                }
            }
        }
    }
    #[test]
    fn xcode_26_registration_uses_the_older_enum_and_entity_schema() {
        let types: Vec<Value> = serde_json::from_str(include_str!(
            "../../../fixtures/appintents/Types.swiftconstvalues"
        ))
        .unwrap();
        // Xcode 26 cannot build the union probes, which only the Xcode 27 compiler sees.
        let err = extract(&types, "17F113").unwrap_err();
        assert!(err.contains("needs Xcode 27"), "{err}");
        let types: Vec<Value> = types
            .into_iter()
            .filter(|t| !text(&t["typeName"]).contains("Union"))
            .collect();
        let registration = extract(&types, "17F113").unwrap();
        let entity = &registration["entities"]["SampleEntity"];
        assert!(entity.get("entitySyncMetadata").is_none());
        assert!(entity.get("typeSpecificMetadata").is_none());
        assert!(
            registration["enums"][0]
                .get("systemProtocolMetadata")
                .is_none()
        );
    }
    #[test]
    fn xcode_26_infers_the_instance_parameter_named_parameter_summary() {
        let types: Vec<Value> = serde_json::from_str(include_str!(
            "../../../fixtures/appintents/InputOptionsProbe.swiftconstvalues"
        ))
        .unwrap();
        let actions = &extract(&types, "17F113").unwrap()["actions"];
        let parameters = &actions["ParameterTitleProbe"]["parameters"];
        assert_eq!(parameters[0]["title"], localized("User's choice"));
        let summary = &parameters[1];
        assert_eq!(summary["name"], "parameterSummary");
        assert_eq!(summary["title"], localized("Parameter Summary"));
        assert_eq!(summary["isOptional"], false);
        assert_eq!(summary["capabilities"], 0);
        assert!(summary.get("parameterDescription").is_none());
        assert_eq!(summary["typeSpecificMetadata"], json!([]));
    }
    #[test]
    fn probe_actions_match_xcode() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/appintents");
        for probe in ["InputOptionsProbe", "OutputProbe", "SystemProtocolsProbe"] {
            let read = |name: String| -> Value {
                serde_json::from_slice(&std::fs::read(dir.join(name)).unwrap()).unwrap()
            };
            let types: Vec<Value> =
                serde_json::from_value(read(format!("{probe}.swiftconstvalues"))).unwrap();
            let mut actual = extract(&types, "27B52").unwrap()["actions"].take();
            let mut expected = read(format!("{probe}.actions.json"));
            normalize(&mut actual);
            normalize(&mut expected);
            assert_eq!(actual, expected, "{probe}");
        }
    }
    #[test]
    fn start_dive_intent_emits_start_dive_system_protocol() {
        // StartDiveIntent is watchOS-only (@available(iOS, unavailable)), so it cannot
        // live in the iOS SystemProtocolsProbe fixture.
        let types = vec![json!({
            "typeName": "WatchProbe.StartDiveProbe",
            "mangledTypeName": "10WatchProbe09StartDiveB0V",
            "conformances": ["AppIntents.StartDiveIntent", "AppIntents.SystemIntent", "AppIntents.AppIntent"],
            "allConformances": [
                {"protocolName": "AppIntents.StartDiveIntent"},
                {"protocolName": "AppIntents.SystemIntent"},
                {"protocolName": "AppIntents.AppIntent"}
            ],
            "properties": [
                {"label": "title", "isStatic": "true", "valueKind": "RawLiteral", "value": "Start dive"}
            ],
            "associatedTypeAliases": []
        })];
        let action = &extract(&types, "27B52").unwrap()["actions"]["StartDiveProbe"];
        assert_eq!(
            action["systemProtocols"],
            json!(["com.apple.link.systemProtocol.StartDive"])
        );
        assert_eq!(
            action["systemProtocolMetadata"],
            json!(["com.apple.link.systemProtocol.StartDive", {"empty": {}}])
        );
        assert_eq!(
            action["systemProtocolMetadataV2"],
            action["systemProtocolMetadata"]
        );
        assert_eq!(action["openAppWhenRun"], false);
        assert_eq!(action["supportedModes"], 1);
    }
    #[test]
    fn unknown_app_intents_protocols_are_rejected() {
        let declaration = |conformances: &[&str]| {
            json!({
                "typeName": "Probe.FutureProbe",
                "mangledTypeName": "5Probe06FutureB0V",
                "conformances": conformances,
                "properties": [
                    {"label": "title", "isStatic": "true", "valueKind": "RawLiteral", "value": "Future"}
                ],
                "associatedTypeAliases": []
            })
        };
        for (conformances, message) in [
            (
                &[
                    "AppIntents.FutureIntent",
                    "AppIntents.SystemIntent",
                    "AppIntents.AppIntent",
                ][..],
                "unsupported App Intents protocol 'FutureIntent' in intent 'FutureProbe'",
            ),
            (
                &["AppIntents.FutureEntity", "AppIntents.AppEntity"][..],
                "unsupported App Intents protocol 'FutureEntity' in entity 'FutureProbe'",
            ),
            (
                &["AppIntents.FutureEnum", "AppIntents.AppEnum"][..],
                "unsupported App Intents protocol 'FutureEnum' in enum 'FutureProbe'",
            ),
        ] {
            let err = extract(&[declaration(conformances)], "27B52").unwrap_err();
            assert!(err.contains(message), "{err}");
        }
        // A direct SystemIntent conformance has no refiner and registers nothing extra.
        let direct = declaration(&["AppIntents.SystemIntent", "AppIntents.AppIntent"]);
        let action = &extract(&[direct], "27B52").unwrap()["actions"]["FutureProbe"];
        assert_eq!(action["systemProtocols"], json!([]));
    }
    #[test]
    fn assistant_schemas_macros_without_their_source_stop_extraction() {
        // `@AssistantIntent(schema: .journal.createEntry)`, as Xcode 26 and 27 capture it.
        let mut intent = json!({
            "file": "Missing.swift", "line": 2,
            "typeName": "Probe.CreateEntryIntent",
            "mangledTypeName": "5Probe17CreateEntryIntentV",
            "conformances": ["AppIntents.AssistantSchemaIntent", "AppIntents.AppIntent"],
            "properties": [{
                "label": "__assistantSchemaIntent", "isStatic": "true", "valueKind": "InitCall",
                "value": {"type": "AppIntents.AssistantSchema", "arguments": [
                    {"label": "", "type": "some AppIntents.AssistantSchemas.Intent", "valueKind": "Runtime"}
                ]}
            }],
            "associatedTypeAliases": []
        });
        let err = resolve_assistant_schemas(std::slice::from_mut(&mut intent), &[]).unwrap_err();
        assert!(
            err.contains("'CreateEntryIntent' adopts an Apple Intelligence schema through AssistantSchemas, which Xcode reads from its source, and 'Missing.swift' can't be read"),
            "{err}"
        );
    }
    #[test]
    fn a_union_case_missing_from_its_declared_titles_stops_extraction() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/appintents");
        let mut types: Vec<Value> = serde_json::from_slice(
            &std::fs::read(dir.join("DefaultsProbe.swiftconstvalues")).unwrap(),
        )
        .unwrap();
        let union = types
            .iter_mut()
            .find(|t| t["typeName"] == "DefaultsProbe.Pick")
            .unwrap();
        let titles = union["properties"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|p| p["label"] == "caseDisplayRepresentations")
            .unwrap();
        titles["value"].as_array_mut().unwrap().pop();
        types.sort_by(|a, b| text(&a["typeName"]).cmp(text(&b["typeName"])));
        let err = extract(&types, "27B52").unwrap_err();
        assert!(
            err.contains(
                "@UnionValue case 'hue' in 'Pick' has no caseDisplayRepresentations entry"
            ),
            "{err}"
        );
    }
    #[test]
    fn union_case_titles_match_xcode() {
        // Each pair is a case name and the title Xcode 27.2 registered for it.
        for (name, title) in [
            ("favoriteSong", "Favorite Song"),
            ("albumV2", "Album V2"),
            ("urlValue", "Url Value"),
            ("HTTPThing", "HTTP Thing"),
            ("album2", "Album 2"),
            ("mp3Player", "Mp 3 Player"),
            ("mp3player", "Mp 3 Player"),
            ("v2beta", "V 2 Beta"),
            ("a", "A"),
            ("X", "X"),
            ("ABC", "ABC"),
            ("AB2c", "A B2 C"),
            ("aB", "A B"),
            ("ab12CD", "Ab 12 CD"),
            ("iOSApp", "I OS App"),
            ("snake_case", "Snake Case"),
            ("double__under", "Double Under"),
            ("track10Mix", "Track 10 Mix"),
            ("default", "Default"),
            ("_leading", "leading"),
            ("trailing_", "trailing"),
            ("_a_", "a"),
            ("___", "___"),
            ("my_HTTPServer", "My Httpserver"),
            ("iOS_app", "Ios App"),
            ("foo_1st", "Foo 1St"),
            ("ABc", "Abc"),
            ("ABcD", "A Bc D"),
            ("AB1", "Ab1"),
            ("AB12", "A B12"),
            ("aBC1", "A Bc1"),
            ("UIViewController", "UI View Controller"),
            ("lowerUPPERlower", "Lower UPPE Rlower"),
            ("caf\u{e9}Bar", "Caf\u{e9} Bar"),
            ("\u{df}", "Ss"),
            ("\u{fb01}le", "File"),
            ("a\u{1c5}b", "A\u{1c6}b"),
            ("\u{1f1}a", "\u{1f1}a"),
            ("foo_\u{3a3}\u{3a3}", "Foo \u{3a3}\u{3c3}"),
            ("q_a\u{130}", "Q Ai\u{307}"),
            ("a\u{4e2d}b", "A\u{4e2d}B"),
            ("a\u{4e00}b", "A \u{4e00} B"),
            ("a\u{aa}b", "A \u{aa}B"),
            ("q_a\u{b7}B", "Q A\u{b7}B"),
            ("q_a\u{2b0}B", "Q A\u{2b0}b"),
            ("a\u{24b6}b", "A \u{24b6}B"),
            ("\u{216b}roman", "\u{216b} Roman"),
            ("e\u{301}x", "E\u{301}x"),
            ("q_\u{301}x", "Q_\u{301}X"),
        ] {
            assert_eq!(
                case_title::union_case_title(name).as_deref(),
                Some(title),
                "{name}"
            );
        }
        // Letters from scripts the casing tables do not cover have no derivable title.
        for name in ["a\u{915}b", "q_a\u{37a}B"] {
            assert_eq!(case_title::union_case_title(name), None, "{name}");
        }
    }
    #[test]
    fn computed_deprecation_message_stops_extraction() {
        // Xcode fails the build on any message that is not a literal.
        let intent = json!({
            "typeName": "Probe.ComputedProbe",
            "mangledTypeName": "5Probe08ComputedB0V",
            "conformances": ["AppIntents.DeprecatedAppIntent", "AppIntents.AppIntent"],
            "properties": [
                {"label": "title", "isStatic": "true", "valueKind": "RawLiteral", "value": "Computed"},
                {"label": "deprecation", "isStatic": "true", "valueKind": "InitCall", "value": {
                    "type": "AppIntents.IntentDeprecation<Swift.Never>",
                    "arguments": [{"label": "message", "valueKind": "StaticFunctionCall", "value": {}}]
                }}
            ],
            "associatedTypeAliases": []
        });
        let err = extract(&[intent], "27B52").unwrap_err();
        assert!(err.contains("has a computed deprecation message"), "{err}");
    }
    #[test]
    fn content_type_initializers_without_a_string_literal_stop_extraction() {
        let types: Vec<Value> = serde_json::from_str(include_str!(
            "../../../fixtures/appintents/EntityProtocolsProbe.swiftconstvalues"
        ))
        .unwrap();
        let entity = types
            .iter()
            .position(|t| t["typeName"] == "EntityProtocolsProbe.FileProbeEntity")
            .unwrap();
        let listing = types[entity]["properties"]
            .as_array()
            .unwrap()
            .iter()
            .position(|p| p["label"] == "supportedContentTypes")
            .unwrap();
        // Xcode fails the build on a string it cannot read, and init(from:) takes a decoder.
        let reference = json!({"valueKind": "MemberReference", "value": {"baseType": "Ids", "memberLabel": "png"}});
        for (label, value) in [("", reference), ("from", json!({"valueKind": "Runtime"}))] {
            let mut probe = types.clone();
            let mut argument = value;
            argument["label"] = json!(label);
            probe[entity]["properties"][listing]["value"] = json!([{
                "valueKind": "InitCall",
                "value": {"type": "Swift.Optional<UniformTypeIdentifiers.UTType>", "arguments": [argument]}
            }]);
            let err = extract(&probe, "27B52").unwrap_err();
            assert!(err.contains("must take a string literal"), "{label}: {err}");
        }
    }
    #[test]
    fn system_protocol_errors_report_invalid_options_and_targets() {
        let base: Vec<Value> = serde_json::from_str(include_str!(
            "../../../fixtures/appintents/SystemProtocolsProbe.swiftconstvalues"
        ))
        .unwrap();

        for (intent_name, protocol) in [
            ("CameraCaptureProbe", "CameraCaptureIntent"),
            ("PlayVideoProbe", "PlayVideoIntent"),
            (
                "ShowInAppSearchDefaultProbe",
                "ShowInAppSearchResultsIntent",
            ),
            ("StartWorkoutProbe", "StartWorkoutIntent"),
        ] {
            let mut types = base.clone();
            let intent = types
                .iter_mut()
                .find(|t| identifier(t) == intent_name)
                .unwrap();
            intent["properties"].as_array_mut().unwrap().push(json!({
                "label": "openAppWhenRun",
                "isStatic": "true",
                "valueKind": "RawLiteral",
                "value": "false"
            }));
            let err = extract(&types, "27B52").unwrap_err();
            assert!(
                err.contains(&format!("'{protocol}' requires openAppWhenRun to be true")),
                "{intent_name}: {err}"
            );
        }

        let mut types = base.clone();
        let play = types
            .iter_mut()
            .find(|t| identifier(t) == "PlayVideoProbe")
            .unwrap();
        let cats = play["properties"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|p| p["label"] == "supportedCategories")
            .unwrap();
        cats["value"][0]["value"]["name"] = json!("futureCategory");
        assert!(
            extract(&types, "27B52")
                .unwrap_err()
                .contains("unsupported supportedCategories case 'futureCategory'")
        );

        let mut types = base.clone();
        let search = types
            .iter_mut()
            .find(|t| identifier(t) == "ShowInAppSearchDefaultProbe")
            .unwrap();
        let criteria = search["associatedTypeAliases"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|a| a["typeAliasName"] == "Criteria")
            .unwrap();
        criteria["substitutedTypeName"] = json!("SystemProtocolsProbe.CustomCriteria");
        assert!(
            extract(&types, "27B52")
                .unwrap_err()
                .contains("unsupported ShowInAppSearchResultsIntent criteria")
        );

        let mut types = base;
        let open = types
            .iter_mut()
            .find(|t| identifier(t) == "OpenEntityProbe")
            .unwrap();
        let target = open["associatedTypeAliases"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|a| a["typeAliasName"] == "Value")
            .unwrap();
        target["substitutedTypeName"] = json!("ExternalModule.UnknownEntity");
        assert!(
            extract(&types, "27B52")
                .unwrap_err()
                .contains("unsupported target type 'ExternalModule.UnknownEntity'")
        );
    }
    #[test]
    fn package_includes_name_each_included_package() {
        let package = json!({
            "typeName": "Probe.ProbePackage",
            "conformances": ["AppIntents.AppIntentsPackage"],
            "properties": [{"label": "includedPackages", "isStatic": "true", "valueKind": "Array",
                "value": [{"valueKind": "Type", "value": {"type": "Kit.KitPackage", "mangledName": "3Kit0A7PackageV"}}]}],
            "associatedTypeAliases": []
        });
        assert_eq!(
            package_includes(std::slice::from_ref(&package)).unwrap(),
            Some(vec!["3Kit0A7PackageV".to_owned()])
        );
        let mut computed = package;
        computed["properties"][0] =
            json!({"label": "includedPackages", "isStatic": "true", "valueKind": "Runtime"});
        assert!(package_includes(&[computed]).is_err());
    }
    #[test]
    fn unknown_sdk_result_protocols_report_the_protocol_and_intent() {
        let mut types: Vec<Value> = serde_json::from_str(include_str!(
            "../../../fixtures/appintents/ResultProtocols.swiftconstvalues"
        ))
        .unwrap();
        let intent = types
            .iter_mut()
            .find(|t| identifier(t) == "InteractiveResultProbe")
            .unwrap();
        let result = intent["associatedTypeAliases"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|a| a["typeAliasName"] == "PerformResult")
            .unwrap();
        result["opaqueTypeProtocolRequirements"] = json!(["AppIntents.FutureResult"]);
        assert_eq!(
            extract(&types, "27B52").unwrap_err(),
            "unsupported App Intents result protocol 'AppIntents.FutureResult' in intent 'InteractiveResultProbe'"
        );
    }
    #[test]
    fn input_options_reject_what_they_cannot_encode() {
        fn options(types: &mut [Value]) -> &mut Value {
            let intent = types
                .iter_mut()
                .find(|t| text(&t["typeName"]).ends_with(".InputOptionsProbeIntent"))
                .unwrap();
            let property = intent["properties"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|p| p["label"] == "allOn")
                .unwrap();
            property["propertyWrappers"][0]["arguments"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|a| a["label"] == "inputOptions")
                .unwrap()
        }
        let base: Vec<Value> = serde_json::from_str(include_str!(
            "../../../fixtures/appintents/InputOptionsProbe.swiftconstvalues"
        ))
        .unwrap();
        let mut types = base.clone();
        options(&mut types)["value"]["arguments"][0]["value"]["name"] = json!("futureKeyboard");
        assert!(
            extract(&types, "27B52")
                .unwrap_err()
                .contains("keyboardType 'futureKeyboard'")
        );
        let mut types = base.clone();
        *options(&mut types) = json!({"label":"inputOptions","valueKind":"Runtime"});
        assert!(
            extract(&types, "27B52")
                .unwrap_err()
                .contains("constant String.IntentInputOptions")
        );
        let mut types = base;
        options(&mut types)["value"]["arguments"][2]["valueKind"] = json!("Runtime");
        let metadata =
            extract(&types, "27B52").unwrap()["actions"]["InputOptionsProbeIntent"]["parameters"]
                .as_array()
                .unwrap()
                .iter()
                .find(|p| p["name"] == "allOn")
                .unwrap()["typeSpecificMetadata"]
                .clone();
        assert!(!metadata.to_string().contains("StringMultiline"));
        options(&mut types)["value"]["arguments"][2]["label"] = json!("futureOption");
        assert!(
            extract(&types, "27B52")
                .unwrap_err()
                .contains("unsupported inputOptions argument 'futureOption'")
        );
    }
}
