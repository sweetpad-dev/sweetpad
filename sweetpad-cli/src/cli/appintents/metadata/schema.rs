//! Apple Intelligence schemas: `@AppIntent(schema:)`, `@AppEntity(schema:)` and `@AppEnum(schema:)`.

use super::{RegistrationFormat, Value, array, json, literal, property, schemas::SCHEMAS};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum SchemaKind {
    Intent,
    Entity,
    Enum,
}

/// One schema as the build Mac's AppIntentSchemas catalog defines it.
pub(super) struct Schema {
    pub(super) kind: SchemaKind,
    pub(super) domain: &'static str,
    pub(super) member: &'static str,
    /// The catalog's identifier, which registration calls the schema's name.
    pub(super) name: &'static str,
    pub(super) version: &'static str,
    /// Each schema property's Spotlight attribute key.
    pub(super) spotlight_keys: &'static [(&'static str, &'static str)],
    /// The entity schema the catalog's update trait names, or empty when the intent has none.
    pub(super) updates: &'static str,
    /// Each intent parameter's default, as catalog JSON: `[]`, `false` or `true`.
    pub(super) defaults: &'static [(&'static str, &'static str)],
}

impl Schema {
    /// The `assistantDefinedSchemas` entry. Current Xcode adds the public identifier.
    pub(super) fn definition(&self, format: RegistrationFormat) -> Value {
        let mut definition = json!({"domain":self.domain,"name":self.name,"version":self.version});
        if format == RegistrationFormat::Current {
            definition["publicIdentifier"] = json!(format!("{}.{}", self.domain, self.member));
        }
        json!([definition])
    }

    /// Adds what a schema intent registers beyond its own declaration.
    pub(super) fn register_intent(&self, action: &mut Value, format: RegistrationFormat) {
        action["assistantDefinedSchemas"] = self.definition(format);
        // Current Xcode lists the assistant protocol first.
        let protocol = "com.apple.link.systemProtocol.AssistantIntent";
        action["systemProtocolMetadata"]
            .as_array_mut()
            .unwrap()
            .splice(0..0, [json!(protocol), json!({"empty":{}})]);
        action["systemProtocols"]
            .as_array_mut()
            .unwrap()
            .insert(0, json!(protocol));
    }

    /// An update schema's trait names the entity of the intent's `target` parameter, which can
    /// differ from the entity the catalog's trait names. Without a `target`, as in
    /// `files.moveFiles`, Xcode registers no trait.
    pub(super) fn register_traits(&self, action: &mut Value, id: &str) -> Result<(), String> {
        if self.updates.is_empty() {
            return Ok(());
        }
        let Some(target) = array(&action["parameters"])
            .iter()
            .find(|p| p["name"] == "target")
            .map(|p| &p["valueType"])
        else {
            return Ok(());
        };
        let entity = target
            .pointer("/array/wrapper/memberValueType")
            .unwrap_or(target)
            .pointer("/entity/wrapper/typeName")
            .cloned()
            .ok_or_else(|| format!("update intent '{id}' has a 'target' that is not an entity"))?;
        action["assistantDefinedSchemaTraits"] =
            json!([{"entityUpdating":{"entityIdentifier":entity}}]);
        Ok(())
    }

    pub(super) fn default(&self, parameter: &str) -> Option<&'static str> {
        self.defaults
            .iter()
            .find(|(name, _)| *name == parameter)
            .map(|(_, value)| *value)
    }

    pub(super) fn spotlight_key(&self, property: &str) -> Option<&'static str> {
        self.spotlight_keys
            .iter()
            .find(|(name, _)| *name == property)
            .map(|(_, key)| *key)
    }
}

/// The schema a type adopts, from the identifier its schema macro stores.
pub(super) fn adopted(value: &Value, kind: SchemaKind) -> Result<Option<&'static Schema>, String> {
    let (current, legacy) = match kind {
        SchemaKind::Intent => ("__appSchemaIntent", "__assistantSchemaIntent"),
        SchemaKind::Entity => ("__appSchemaEntity", "__assistantSchemaEntity"),
        SchemaKind::Enum => ("__appSchemaEnum", "__assistantSchemaEnum"),
    };
    let id = super::identifier(value);
    if let Some(stored) = property(value, current) {
        let public = literal(stored)?;
        return SCHEMAS
            .iter()
            .find(|s| s.kind == kind && public.split_once('.') == Some((s.domain, s.member)))
            .map(Some)
            .ok_or_else(|| format!("unknown Apple Intelligence schema '{public}' in '{id}'"));
    }
    if property(value, legacy).is_some() {
        // `resolve_assistant_schemas` reads these from the source before extraction.
        return Err(format!(
            "'{id}' adopts an Apple Intelligence schema through AssistantSchemas, which Xcode reads from its source"
        ));
    }
    Ok(None)
}

/// Each `AssistantSchemas` macro, the property it stores, and the property `@AppIntent(schema:)`
/// and its siblings store.
const ASSISTANT_MACROS: [(&str, &str, &str); 3] = [
    (
        "AssistantIntent",
        "__assistantSchemaIntent",
        "__appSchemaIntent",
    ),
    (
        "AssistantEntity",
        "__assistantSchemaEntity",
        "__appSchemaEntity",
    ),
    ("AssistantEnum", "__assistantSchemaEnum", "__appSchemaEnum"),
];

/// The `AssistantSchemas` macros store their schema as a runtime value, so Xcode reads the
/// schema from the macro's attribute in the Swift source the const values name. A path that
/// isn't there, such as the bare file name in a checked-in capture, resolves to the build's
/// source file with that name.
pub(in crate::cli::appintents) fn resolve_assistant_schemas(
    types: &mut [Value],
    sources: &[std::path::PathBuf],
) -> Result<(), String> {
    for value in types {
        let Some((attribute, _, stored)) = ASSISTANT_MACROS
            .iter()
            .find(|(_, legacy, _)| property(value, legacy).is_some())
        else {
            continue;
        };
        let id = super::identifier(value).to_owned();
        let file = std::path::Path::new(super::text(&value["file"]));
        let source = source_text(value, sources).ok_or_else(|| {
                format!(
                    "'{id}' adopts an Apple Intelligence schema through AssistantSchemas, which Xcode reads from its source, and '{}' can't be read",
                    file.display()
                )
            })?;
        let line = value["line"]
            .as_u64()
            .and_then(|l| usize::try_from(l).ok())
            .unwrap_or(0);
        let schema = attribute_schema(&source, line, attribute).ok_or_else(|| {
            format!(
                "'{id}' adopts an Apple Intelligence schema through AssistantSchemas, and no constant @{attribute}(schema:) attribute precedes its declaration in '{}'",
                file.display()
            )
        })?;
        value["properties"]
            .as_array_mut()
            .ok_or_else(|| format!("'{id}' has no properties"))?
            .push(
                json!({"label":stored,"isStatic":"true","valueKind":"RawLiteral","value":schema}),
            );
    }
    Ok(())
}

/// The Swift file a capture names: by its path, or by its file name among the target's sources.
pub(super) fn source_text(value: &Value, sources: &[std::path::PathBuf]) -> Option<String> {
    let file = std::path::Path::new(super::text(&value["file"]));
    let path = if file.is_file() {
        Some(file.to_path_buf())
    } else {
        sources
            .iter()
            .find(|s| s.file_name().is_some() && s.file_name() == file.file_name())
            .cloned()
    };
    path.and_then(|p| std::fs::read_to_string(p).ok())
}

/// The `domain.member` an `@Attribute(schema: .domain.member)` names, from the attributes on the
/// declaration that starts at the 1-based `line`.
fn attribute_schema(source: &str, line: usize, attribute: &str) -> Option<String> {
    let lines: Vec<&str> = source.lines().collect();
    let declaration = *lines.get(line.checked_sub(1)?)?;
    let mut text = declaration.to_owned();
    for previous in lines[..line - 1].iter().rev() {
        let trimmed = previous.trim();
        if !(trimmed.is_empty() || trimmed.starts_with('@') || trimmed.starts_with("//")) {
            break;
        }
        if !trimmed.starts_with("//") {
            text = format!("{trimmed} {text}");
        }
    }
    let mut found = None;
    for (index, _) in text.match_indices(&format!("@{attribute}(")) {
        let rest = text[index + attribute.len() + 2..].trim_start();
        let rest = rest
            .strip_prefix("schema")?
            .trim_start()
            .strip_prefix(':')?
            .trim_start();
        let rest = rest.strip_prefix('.')?;
        let end = rest.find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.'))?;
        let (name, close) = rest.split_at(end);
        if !close.trim_start().starts_with(')') || name.split('.').count() != 2 || found.is_some() {
            return None;
        }
        found = Some(name.to_owned());
    }
    found
}
