use std::collections::HashMap;

use serde_json::{Map, Value};

use crate::models::action::Action;

pub const MAX_CONDITION_DEPTH: u32 = 3;

#[derive(Debug, Clone, PartialEq)]
pub struct ConditionSpec {
    pub check: String,
    pub template_path: String,
    pub target_text: String,
    pub confidence: f64,
}

fn is_ident_start(ch: char) -> bool {
    ch.is_ascii_alphabetic() || ch == '_'
}

fn is_ident_continue(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

pub fn substitute_variables(text: &str, variables: &HashMap<String, String>) -> String {
    if text.is_empty() {
        return String::new();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut index = 0usize;
    while index < chars.len() {
        let ch = chars[index];
        if ch == '{' {
            if index + 1 < chars.len() && chars[index + 1] == '{' {
                out.push('{');
                index += 2;
                continue;
            }
            let mut cursor = index + 1;
            if cursor < chars.len() && is_ident_start(chars[cursor]) {
                cursor += 1;
                while cursor < chars.len() && is_ident_continue(chars[cursor]) {
                    cursor += 1;
                }
                if cursor < chars.len() && chars[cursor] == '}' {
                    let name: String = chars[index + 1..cursor].iter().collect();
                    if let Some(value) = variables.get(&name) {
                        out.push_str(value);
                    }
                    index = cursor + 1;
                    continue;
                }
            }
        }
        out.push(ch);
        index += 1;
    }
    out
}

pub fn branch_key(found: bool) -> &'static str {
    if found { "then" } else { "else" }
}

pub fn parse_condition(
    params: &Map<String, Value>,
    context_template: &str,
    context_confidence: f64,
) -> ConditionSpec {
    let raw_check = match params.get("check") {
        Some(value) if is_truthy(value) => py_str(value),
        _ => "image".to_string(),
    };
    let lower = raw_check.to_lowercase();
    let check = if lower == "text" || lower == "ocr" {
        "text".to_string()
    } else {
        "image".to_string()
    };
    let template_path = match params.get("template_path") {
        Some(value) if is_truthy(value) => py_str(value),
        _ => context_template.to_string(),
    };
    let target_text = match params.get("target_text") {
        Some(value) if is_truthy(value) => py_str(value),
        _ => String::new(),
    };
    let confidence = match params.get("confidence") {
        Some(value) => value_to_f64(value).unwrap_or(0.85),
        None => context_confidence,
    };
    ConditionSpec {
        check,
        template_path,
        target_text,
        confidence,
    }
}

fn value_to_f64(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse::<f64>().ok(),
        Value::Bool(value) => Some(if *value { 1.0 } else { 0.0 }),
        _ => None,
    }
}

fn is_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(value) => *value,
        Value::Number(number) => number.as_f64().is_some_and(|v| v != 0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
    }
}

fn py_str(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        Value::Bool(true) => "True".to_string(),
        Value::Bool(false) => "False".to_string(),
        Value::Number(number) => number.to_string(),
        other => other.to_string(),
    }
}

pub fn webhook_color_int(hex_color: Option<&Value>) -> Option<u32> {
    let value = hex_color?;
    if !is_truthy(value) {
        return None;
    }
    let raw = py_str(value);
    let mut text = raw.trim().trim_start_matches('#');
    if let Some(rest) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        text = rest;
    }
    if text.is_empty() {
        return None;
    }
    let parsed = i64::from_str_radix(text, 16).ok()?;
    if !(0..=0xFFFFFF).contains(&parsed) {
        return None;
    }
    u32::try_from(parsed).ok()
}

pub fn build_webhook_payload(
    params: &Map<String, Value>,
    variables: &HashMap<String, String>,
) -> Map<String, Value> {
    let sub = |key: &str| -> String {
        let raw = match params.get(key) {
            Some(value) if is_truthy(value) => py_str(value),
            _ => String::new(),
        };
        substitute_variables(&raw, variables).trim().to_string()
    };
    let mut payload = Map::new();
    let content = sub("content");
    if !content.is_empty() {
        payload.insert("content".to_string(), Value::String(content));
    }
    let username = sub("username");
    if !username.is_empty() {
        payload.insert("username".to_string(), Value::String(username));
    }
    let title = sub("embed_title");
    let description = sub("embed_description");
    if !title.is_empty() || !description.is_empty() {
        let mut embed = Map::new();
        if !title.is_empty() {
            embed.insert("title".to_string(), Value::String(title));
        }
        if !description.is_empty() {
            embed.insert("description".to_string(), Value::String(description));
        }
        if let Some(color) = webhook_color_int(params.get("embed_color")) {
            embed.insert("color".to_string(), Value::Number(color.into()));
        }
        payload.insert(
            "embeds".to_string(),
            Value::Array(vec![Value::Object(embed)]),
        );
    }
    payload
}

pub fn actions_from_raw(raw_actions: Option<&Value>) -> Vec<Action> {
    let Some(Value::Array(items)) = raw_actions else {
        return Vec::new();
    };
    let mut actions = Vec::new();
    for item in items {
        let Some(map) = item.as_object() else {
            continue;
        };
        let action_type = match map.get("type") {
            Some(value) if is_truthy(value) => py_str(value),
            _ => String::new(),
        };
        let params = match map.get("params") {
            Some(value) if is_truthy(value) => match params_from_raw(value) {
                Some(params) => params,
                None => continue,
            },
            _ => Map::new(),
        };
        actions.push(Action::new(action_type, params));
    }
    actions
}

fn params_from_raw(value: &Value) -> Option<Map<String, Value>> {
    match value {
        Value::Object(map) => Some(map.clone()),
        Value::Array(items) => {
            let mut map = Map::new();
            for item in items {
                let pair = item.as_array()?;
                if pair.len() != 2 {
                    return None;
                }
                let key = pair.first()?.as_str()?;
                map.insert(key.to_string(), pair.get(1)?.clone());
            }
            Some(map)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn vars(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
            .collect()
    }

    #[test]
    fn substitutes_variables_and_escapes_braces() {
        let variables = vars(&[("name", "World"), ("_x1", "42")]);
        assert_eq!(
            substitute_variables("Hi {name}, {_x1}! {{literal}} {missing}", &variables),
            "Hi World, 42! {literal}} "
        );
        assert_eq!(substitute_variables("{unclosed", &variables), "{unclosed");
        assert_eq!(substitute_variables("", &variables), "");
    }

    #[test]
    fn parses_condition_spec_defaults_and_normalizes_ocr() {
        let params = json!({"check": "OCR", "target_text": "Hello"})
            .as_object()
            .cloned()
            .unwrap_or_default();
        let spec = parse_condition(&params, "tpl.png", 0.8);
        assert_eq!(spec.check, "text");
        assert_eq!(spec.template_path, "tpl.png");
        assert_eq!(spec.target_text, "Hello");
        assert_eq!(spec.confidence, 0.8);
        assert_eq!(branch_key(true), "then");
        assert_eq!(branch_key(false), "else");
    }

    #[test]
    fn condition_confidence_and_template_follow_python_fallbacks() {
        let params = json!({"confidence": "bad", "template_path": 12})
            .as_object()
            .cloned()
            .unwrap_or_default();
        let spec = parse_condition(&params, "tpl.png", 0.8);
        assert_eq!(spec.confidence, 0.85);
        assert_eq!(spec.template_path, "12");
        let params = json!({"confidence": null})
            .as_object()
            .cloned()
            .unwrap_or_default();
        assert_eq!(parse_condition(&params, "", 0.7).confidence, 0.85);
        let params = json!({}).as_object().cloned().unwrap_or_default();
        assert_eq!(parse_condition(&params, "", 0.7).confidence, 0.7);
    }

    #[test]
    fn raw_actions_skip_malformed_entries_and_keep_empty_types() {
        let raw = json!([
            {"type": "wait", "params": {"seconds": 1}},
            {"type": null, "params": null},
            "not-an-object",
            {"type": "key_press", "params": "bad"},
            {"type": "mouse_click"}
        ]);
        let actions = actions_from_raw(Some(&raw));
        assert_eq!(actions.len(), 3);
        assert_eq!(actions[0].action_type, "wait");
        assert_eq!(actions[1].action_type, "");
        assert!(actions[1].params.is_empty());
        assert_eq!(actions[2].action_type, "mouse_click");
    }

    #[test]
    fn parses_webhook_colors() {
        assert_eq!(webhook_color_int(Some(&json!("#5865F2"))), Some(0x5865F2));
        assert_eq!(webhook_color_int(Some(&json!("5865f2"))), Some(0x5865F2));
        assert_eq!(webhook_color_int(Some(&json!(""))), None);
        assert_eq!(webhook_color_int(Some(&json!("#GGGGGG"))), None);
        assert_eq!(webhook_color_int(Some(&json!("#1000000"))), None);
    }

    #[test]
    fn builds_webhook_payload_with_substitution_and_embed() {
        let params = json!({
            "content": "Hello {name}",
            "username": "  Bot {name} ",
            "embed_title": "Title",
            "embed_description": "Desc {name}",
            "embed_color": "#ff0000"
        });
        let map = params.as_object().cloned().unwrap_or_default();
        let payload = build_webhook_payload(&map, &vars(&[("name", "Alice")]));
        assert_eq!(payload.get("content"), Some(&json!("Hello Alice")));
        assert_eq!(payload.get("username"), Some(&json!("Bot Alice")));
        assert_eq!(
            payload.get("embeds"),
            Some(&json!([{"title": "Title", "description": "Desc Alice", "color": 0xff0000}]))
        );
    }

    #[test]
    fn omits_blank_webhook_fields() {
        let params = json!({"content": "  ", "embed_title": "", "embed_color": "#fff"});
        let map = params.as_object().cloned().unwrap_or_default();
        let payload = build_webhook_payload(&map, &HashMap::new());
        assert!(payload.is_empty());
    }
}
