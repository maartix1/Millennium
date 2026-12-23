//! Pure JSON configuration merge policy. Persistence and listeners remain native.
use serde_json::{Map, Value};

fn merge(current: &mut Map<String, Value>, incoming: &Map<String, Value>, path: &str, changes: &mut Vec<Value>) {
    for (key, default_value) in incoming {
        let full_key = if path.is_empty() { key.clone() } else { format!("{path}.{key}") };
        if let Some(default_object) = default_value.as_object() {
            if !current.get(key).is_some_and(Value::is_object) {
                current.insert(key.clone(), Value::Object(Map::new()));
            }
            if let Some(existing) = current.get_mut(key).and_then(Value::as_object_mut) {
                merge(existing, default_object, &full_key, changes);
            }
        } else if !current.contains_key(key) {
            current.insert(key.clone(), default_value.clone());
            changes.push(serde_json::json!({"key": full_key, "value": default_value}));
        }
    }
}

pub fn merge_defaults(current: &Value, incoming: &Value) -> Result<Value, ()> {
    let mut result = current.as_object().cloned().ok_or(())?;
    let defaults = incoming.as_object().ok_or(())?;
    let mut changes = Vec::new();
    merge(&mut result, defaults, "", &mut changes);
    Ok(serde_json::json!({"config": result, "changes": changes}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn adds_only_missing_defaults_and_preserves_user_values() {
        let result = merge_defaults(&json!({"general":{"injectCSS":false},"custom":1}), &json!({"general":{"injectCSS":true,"accentColor":"blue"},"misc":{"welcome":true}})).unwrap();
        assert_eq!(result["config"]["general"]["injectCSS"], false);
        assert_eq!(result["config"]["general"]["accentColor"], "blue");
        assert_eq!(result["config"]["misc"]["welcome"], true);
        assert_eq!(result["changes"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn replaces_wrong_type_for_default_object() {
        let result = merge_defaults(&json!({"general":false}), &json!({"general":{"enabled":true}})).unwrap();
        assert_eq!(result["config"]["general"]["enabled"], true);
    }
}
