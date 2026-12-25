//! `parameterSummary`: a `Summary`, or `When` and `Switch` conditions on a parameter or on the
//! widget family, which Xcode registers as the action's configuration.

use super::{Value, array, json, literal, options, properties, text};
use std::fmt::Write as _;

/// The parameter identifier Xcode registers for a widget family condition.
const WIDGET_FAMILY: &str = "system.widgetFamily";

/// Each comparison operator's case and the number Xcode registers for it.
const OPERATORS: [(&str, u8); 13] = [
    ("hasAnyValue", 0),
    ("notEqualTo", 1),
    ("equalTo", 2),
    ("lessThan", 3),
    ("lessThanOrEqualTo", 4),
    ("greaterThan", 5),
    ("greaterThanOrEqualTo", 6),
    ("oneOf", 7),
    ("hasNoValue", 8),
    ("doesNotContain", 9),
    ("contains", 10),
    ("hasPrefix", 11),
    ("hasSuffix", 12),
];

pub(super) fn action_summary(
    value: &Value,
    id: &str,
    parameters: &[Value],
) -> Result<Option<Value>, String> {
    let Some(summary) = properties(value)
        .iter()
        .find(|p| p["label"] == "parameterSummary" && p["isStatic"] == "true")
    else {
        return Ok(None);
    };
    Summaries { id, parameters }
        .configuration(summary)
        .map(Some)
}

/// What a condition tests: a parameter, an entity parameter's identifier, or the widget family.
enum Subject<'a> {
    Parameter(&'a str),
    Identifier(&'a str),
    WidgetFamily,
}

struct Summaries<'a> {
    id: &'a str,
    parameters: &'a [Value],
}

impl Summaries<'_> {
    fn unsupported(&self, what: &str) -> String {
        format!(
            "unsupported parameterSummary {what} in intent '{}'",
            self.id
        )
    }

    fn configuration(&self, value: &Value) -> Result<Value, String> {
        let kind = text(&value["value"]["type"]);
        if value["valueKind"] != "InitCall" {
            return Err(self.unsupported(&format!("'{kind}'")));
        }
        match kind.split('<').next().unwrap_or_default() {
            "AppIntents.IntentParameterSummary" => self.summary(value),
            "AppIntents.ParameterSummaryWhenCondition" => self.when(value),
            "AppIntents.ParameterSummarySwitchCondition" => self.switch(value),
            _ => Err(self.unsupported(&format!("'{kind}'"))),
        }
    }

    /// The one summary or condition a builder closure returns.
    fn nested(&self, builder: &Value) -> Result<Value, String> {
        match array(&builder["value"]["members"]) {
            [member]
                if builder["valueKind"] == "Builder" && member["kind"] == "buildExpression" =>
            {
                self.configuration(&member["element"])
            }
            _ => Err(self.unsupported("builder")),
        }
    }

    /// Constant text with parameter key paths, the parameters its trailing builder lists, and
    /// its localization table.
    fn summary(&self, summary: &Value) -> Result<Value, String> {
        let mut format = None;
        let mut inline = Vec::new();
        let mut other = Vec::new();
        let mut table = None;
        for argument in array(&summary["value"]["arguments"]) {
            match (text(&argument["label"]), text(&argument["valueKind"])) {
                ("", "RawLiteral") => format = Some(text(&argument["value"]).to_owned()),
                ("", "InterpolatedStringLiteral") => {
                    let mut string = String::new();
                    for segment in array(&argument["value"]["segments"]) {
                        if segment["valueKind"] == "RawLiteral" {
                            string.push_str(text(&segment["value"]));
                        } else {
                            let name = self.parameter(segment)?;
                            let _ = write!(string, "${{{name}}}");
                            inline.push(name);
                        }
                    }
                    format = Some(string);
                }
                ("", "Builder") => {
                    for member in array(&argument["value"]["members"]) {
                        if member["kind"] != "buildExpression" {
                            return Err(self.unsupported("parameter list"));
                        }
                        other.push(self.parameter(&member["element"])?);
                    }
                }
                ("table", "NilLiteral") => {}
                ("table", "RawLiteral") => table = Some(text(&argument["value"])),
                (label, _) => return Err(self.unsupported(&format!("argument '{label}'"))),
            }
        }
        let mut wrapper = json!({"otherParameterIdentifiers":other});
        if let Some(format) = format {
            wrapper["summaryString"] = json!({"formatString":format,"parameterIdentifiers":inline});
        }
        if let Some(table) = table {
            wrapper["table"] = json!(table);
        }
        Ok(json!({"actionSummary":{"wrapper":wrapper}}))
    }

    /// `When(subject, operator, value) { … } otherwise: { … }`.
    fn when(&self, value: &Value) -> Result<Value, String> {
        let arguments = array(&value["value"]["arguments"]);
        let (path, rest) = match arguments.split_first() {
            Some((first, rest)) if first["valueKind"] == "KeyPath" => (Some(first), rest),
            _ => (None, arguments),
        };
        let [operator, rest @ ..] = rest else {
            return Err(self.unsupported("condition"));
        };
        let subject = match (path, text(&operator["label"])) {
            (Some(path), "") => Subject::Parameter(self.parameter(path)?),
            (Some(path), "identifier") => Subject::Identifier(self.parameter(path)?),
            (None, "widgetFamily") => Subject::WidgetFamily,
            _ => return Err(self.unsupported("condition")),
        };
        let name = text(&operator["value"]["name"]);
        let code = OPERATORS
            .iter()
            .find(|(case, _)| *case == name)
            .filter(|_| operator["valueKind"] == "Enum")
            .ok_or_else(|| self.unsupported("comparison operator"))?
            .1;
        let (compared, when, otherwise) = match rest {
            [when, otherwise] => (None, when, otherwise),
            [compared, when, otherwise] => (Some(compared), when, otherwise),
            _ => return Err(self.unsupported("condition")),
        };
        if otherwise["label"] != "otherwise" || compared.is_some() == matches!(code, 0 | 8) {
            return Err(self.unsupported("condition"));
        }
        let mut condition =
            json!({"comparisonOperator":code,"parameterIdentifier":Self::identifier(&subject)});
        if let Some(compared) = compared {
            condition["value"] = self.compared(&subject, compared, false)?;
        }
        Ok(json!({"whenClause":{"wrapper":{
            "condition":condition,"when":self.nested(when)?,"otherwise":self.nested(otherwise)?,
        }}}))
    }

    /// `Switch(subject) { Case(…) { … } … DefaultCase { … } }`.
    fn switch(&self, value: &Value) -> Result<Value, String> {
        let [subject, cases] = array(&value["value"]["arguments"]) else {
            return Err(self.unsupported("Switch"));
        };
        let subject = match text(&subject["valueKind"]) {
            "KeyPath" => Subject::Parameter(self.parameter(subject)?),
            "Enum" if subject["value"]["name"] == "widgetFamily" => Subject::WidgetFamily,
            _ => return Err(self.unsupported("Switch")),
        };
        if cases["valueKind"] != "Builder" {
            return Err(self.unsupported("Switch"));
        }
        let mut registered = Vec::new();
        for member in array(&cases["value"]["members"]) {
            let case = &member["element"];
            let kind = text(&case["value"]["type"]);
            let arguments = array(&case["value"]["arguments"]);
            if member["kind"] != "buildExpression" || case["valueKind"] != "InitCall" {
                return Err(self.unsupported("Switch case"));
            }
            registered.push(
                match (kind.split('<').next().unwrap_or_default(), arguments) {
                    ("AppIntents.ParameterSummaryCaseCondition", [compared, summary]) => json!({
                        "configuration":self.nested(summary)?,"isDefaultCase":false,
                        "value":self.compared(&subject, compared, true)?,
                    }),
                    ("AppIntents.ParameterSummaryDefaultCaseCondition", [summary]) => {
                        json!({"configuration":self.nested(summary)?,"isDefaultCase":true})
                    }
                    _ => return Err(self.unsupported("Switch case")),
                },
            );
        }
        Ok(json!({"switchStatement":{"wrapper":{
            "cases":registered,"parameterIdentifier":Self::identifier(&subject),
        }}}))
    }

    /// A `\.$name` key path to one of the intent's parameters.
    fn parameter<'v>(&self, value: &'v Value) -> Result<&'v str, String> {
        let components = array(&value["value"]["components"]);
        let name = match components {
            [component] if value["valueKind"] == "KeyPath" => {
                text(&component["label"]).strip_prefix('$')
            }
            _ => None,
        };
        name.filter(|name| self.parameters.iter().any(|p| p["name"] == *name))
            .ok_or_else(|| self.unsupported("key path"))
    }

    fn identifier<'s>(subject: &Subject<'s>) -> &'s str {
        match subject {
            Subject::Parameter(name) | Subject::Identifier(name) => name,
            Subject::WidgetFamily => WIDGET_FAMILY,
        }
    }

    /// The value a condition compares with. A `Case` on a parameter registers a list even for
    /// one value, and a widget family `Case` registers a list only for a list.
    fn compared(&self, subject: &Subject, value: &Value, case: bool) -> Result<Value, String> {
        let kind = match subject {
            Subject::Parameter(name) => {
                let parameter = self.parameters.iter().find(|p| p["name"] == *name).unwrap();
                match parameter["valueType"].pointer("/alternative/wrapper/appEnumIdentifier") {
                    Some(cases) => json!({"linkEnumeration":{"wrapper":{"identifier":cases}}}),
                    None => parameter["valueType"].clone(),
                }
            }
            Subject::Identifier(_) => {
                let element = text(&value["type"]);
                let element = element
                    .strip_prefix("Swift.Array<")
                    .and_then(|e| e.strip_suffix('>'))
                    .unwrap_or(element);
                match element {
                    "Swift.String" => json!({"primitive":{"wrapper":{"typeIdentifier":0}}}),
                    "Swift.Int" => json!({"primitive":{"wrapper":{"typeIdentifier":2}}}),
                    _ => return Err(self.unsupported("identifier comparison")),
                }
            }
            Subject::WidgetFamily => json!({"primitive":{"wrapper":{"typeIdentifier":0}}}),
        };
        let values = if value["valueKind"] == "Array" {
            array(&value["value"])
                .iter()
                .map(|v| self.scalar(&kind, v))
                .collect::<Result<Vec<_>, _>>()?
        } else if case && !matches!(subject, Subject::WidgetFamily) {
            vec![self.scalar(&kind, value)?]
        } else {
            return self.scalar(&kind, value);
        };
        Ok(json!({"array":{"valueType":kind,"values":values}}))
    }

    fn scalar(&self, kind: &Value, value: &Value) -> Result<Value, String> {
        let invalid = || self.unsupported("comparison value");
        if value["valueKind"] == "Enum" {
            let name = &value["value"]["name"];
            if kind["primitive"]["wrapper"]["typeIdentifier"] == 0 {
                return Ok(json!({"string":{"value":name}}));
            }
            let identifier = kind
                .pointer("/linkEnumeration/wrapper/identifier")
                .ok_or_else(invalid)?;
            return Ok(json!({"enumeration":{"identifier":identifier,"value":name}}));
        }
        let value = literal(value).map_err(|_| invalid())?;
        Ok(
            match kind["primitive"]["wrapper"]["typeIdentifier"].as_u64() {
                Some(0) => json!({"string":{"value":value}}),
                Some(1) => json!({"bool":{"value":value.parse::<bool>().map_err(|_| invalid())?}}),
                Some(2) => json!({"int":{"value":value.parse::<i64>().map_err(|_| invalid())?}}),
                Some(7) => json!({"double":{"value":options::number(
                    value.parse::<f64>().map_err(|_| invalid())?
                )}}),
                _ => return Err(invalid()),
            },
        )
    }
}
