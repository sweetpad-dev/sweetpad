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
        // The `AssistantSchemas` macros, the only ones Xcode 26 has, capture no schema name.
        return Err(format!(
            "'{id}' adopts an Apple Intelligence schema through AssistantSchemas, whose name the compiler does not record; adopt it with @AppIntent, @AppEntity or @AppEnum(schema:) and Xcode 27"
        ));
    }
    Ok(None)
}
