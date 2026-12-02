//! What an `EntityPropertyQuery` registers: the entity properties it filters on, each with its
//! comparators, and the properties it sorts by.

use super::{Value, argument, array, json, literal, localized, parameters, properties, text};

/// Each comparator class and the number Xcode registers for it.
const COMPARATORS: [(&str, u8); 10] = [
    ("EqualToComparator", 0),
    ("NotEqualToComparator", 1),
    ("GreaterThanComparator", 2),
    ("GreaterThanOrEqualToComparator", 3),
    ("LessThanComparator", 4),
    ("LessThanOrEqualToComparator", 5),
    ("ContainsComparator", 6),
    ("HasPrefixComparator", 7),
    ("HasSuffixComparator", 8),
    ("IsBetweenComparator", 9),
];

/// The query's `properties` and `sortingOptions`.
pub(super) fn property_query(
    query: &Value,
    entity: &Value,
    types: &[Value],
) -> Result<(Vec<Value>, Vec<Value>), String> {
    let id = text(&query["typeName"]);
    let unsupported = |what: &str| format!("unsupported {what} in property query '{id}'");
    let declared = |label: &str| {
        properties(query)
            .iter()
            .find(|p| p["label"] == label && p["isStatic"] == "true")
            .ok_or_else(|| unsupported(label))
    };
    let mut filters = Vec::new();
    for declaration in builder(argument(declared("properties")?, "properties"))
        .ok_or_else(|| unsupported("properties"))?
    {
        let [path, comparators] = array(&declaration["value"]["arguments"]) else {
            return Err(unsupported("query property"));
        };
        if declaration["valueKind"] != "InitCall"
            || !text(&declaration["value"]["type"]).starts_with("AppIntents.EntityQueryProperty<")
            || comparators["label"] != "comparators"
        {
            return Err(unsupported("query property"));
        }
        let (identifier, title) =
            entity_property(entity, path).ok_or_else(|| unsupported("key path"))?;
        let mut registered = Vec::new();
        for comparator in builder(Some(comparators)).ok_or_else(|| unsupported("comparators"))? {
            registered.push(
                self::comparator(comparator, types).ok_or_else(|| unsupported("comparator"))??,
            );
        }
        filters.push(json!({
            "comparators":registered,"localizedTitle":localized(&title),"propertyIdentifier":identifier,
        }));
    }
    let sorting = declared("sortingOptions")?;
    let content = argument(sorting, "content");
    let mut sorts = Vec::new();
    // An empty builder is not a constant, and registers no sort.
    if content.is_some_and(|c| c["valueKind"] != "Runtime") {
        for sort in builder(content).ok_or_else(|| unsupported("sortingOptions"))? {
            let [path] = array(&sort["value"]["arguments"]) else {
                return Err(unsupported("sortingOptions"));
            };
            let (identifier, _) = entity_property(entity, path)
                .filter(|_| {
                    text(&sort["value"]["type"])
                        .starts_with("AppIntents.EntityQuerySortableByProperty<")
                })
                .ok_or_else(|| unsupported("sortingOptions"))?;
            sorts.push(json!({
                "entityType":entity["typeName"].as_str().and_then(|n| n.rsplit('.').next()),
                "propertyIdentifier":identifier,"title":localized(""),
            }));
        }
    } else if content.is_none() {
        return Err(unsupported("sortingOptions"));
    }
    Ok((filters, sorts))
}

/// The members of a result builder argument, each a constant initializer call.
fn builder(value: Option<&Value>) -> Option<Vec<&Value>> {
    let value = value.filter(|v| v["valueKind"] == "Builder")?;
    array(&value["value"]["members"])
        .iter()
        .map(|m| {
            (m["kind"] == "buildExpression" && m["element"]["valueKind"] == "InitCall")
                .then_some(&m["element"])
        })
        .collect()
}

/// The identifier and title of the entity property a `\Entity.$name` key path names.
fn entity_property(entity: &Value, path: &Value) -> Option<(String, String)> {
    let [component] = array(&path["value"]["components"]) else {
        return None;
    };
    let name = text(&component["label"]).strip_prefix('$')?;
    if path["valueKind"] != "KeyPath" || path["value"]["rootType"] != entity["typeName"] {
        return None;
    }
    let storage = format!("_{name}");
    let property = properties(entity).iter().find(|p| p["label"] == storage)?;
    let identifier = match argument(property, "identifier") {
        Some(identifier) => literal(identifier).ok()?,
        None => name.to_owned(),
    };
    Some((identifier, literal(argument(property, "title")?).ok()?))
}

/// A comparator registers its number and the type of value it compares with: the property's
/// type, or the input type of a comparator that names one.
fn comparator(comparator: &Value, types: &[Value]) -> Option<Result<Value, String>> {
    let kind = text(&comparator["value"]["type"]);
    let (class, generics) = kind.strip_prefix("AppIntents.")?.split_once('<')?;
    let code = COMPARATORS.iter().find(|(name, _)| *name == class)?.1;
    let generics = generic_arguments(generics.strip_suffix('>')?);
    let input = match generics.as_slice() {
        [_, property, _] => property,
        [_, _, input, _] => input,
        _ => return None,
    };
    let (input, _) = parameters::optional(input);
    // Xcode registers no input types for a comparator's resolvers, even custom ones.
    if array(&comparator["value"]["arguments"])
        .iter()
        .any(|a| a["label"] != "mappingTransform" && a["label"] != "withResolvers")
    {
        return None;
    }
    Some(parameters::value_type(input, types).map(|value_type| {
        json!({"comparatorTypeValue":code,"resolvableInputTypes":[],"valueType":value_type})
    }))
}

/// The top-level arguments of a generic argument list.
fn generic_arguments(list: &str) -> Vec<&str> {
    let mut arguments = Vec::new();
    let (mut depth, mut start) = (0, 0);
    for (index, character) in list.char_indices() {
        match character {
            '<' | '(' => depth += 1,
            '>' | ')' => depth -= 1,
            ',' if depth == 0 => {
                arguments.push(list[start..index].trim());
                start = index + 1;
            }
            _ => {}
        }
    }
    arguments.push(list[start..].trim());
    arguments
}

/// An `IntentDescription` or a description string, with its category.
pub(super) fn description_metadata(value: &Value) -> Result<Value, String> {
    if value["valueKind"] == "RawLiteral" {
        return Ok(json!({"descriptionText":localized(&literal(value)?),"searchKeywords":[]}));
    }
    let invalid =
        || "an IntentDescription must be constant text with a constant category".to_string();
    if value["valueKind"] != "InitCall" || value["value"]["type"] != "AppIntents.IntentDescription"
    {
        return Err(invalid());
    }
    let mut metadata = json!({"searchKeywords":[]});
    for argument in array(&value["value"]["arguments"]) {
        match (text(&argument["label"]), text(&argument["valueKind"])) {
            ("", "RawLiteral") => metadata["descriptionText"] = localized(&literal(argument)?),
            ("categoryName", "RawLiteral") => {
                metadata["categoryName"] = json!({"title":localized(&literal(argument)?)});
            }
            ("categoryName" | "resultValueName", "NilLiteral") | ("searchKeywords", "Runtime") => {}
            _ => return Err(invalid()),
        }
    }
    if metadata.get("descriptionText").is_none() {
        return Err(invalid());
    }
    Ok(metadata)
}
