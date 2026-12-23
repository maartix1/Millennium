//! Pure validation and planning rules for plugin installation and updates.
use serde_json::{json, Value};

fn valid_identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value != "."
        && value != ".."
        && value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

fn valid_plugin_name(value: &str) -> bool {
    if value.is_empty() || value.len() > 128 || value == "." || value == ".." {
        return false;
    }
    if value.ends_with([' ', '.'])
        || value.chars().any(|c| matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control())
    {
        return false;
    }
    let stem = value.split('.').next().unwrap_or("").to_ascii_uppercase();
    !matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "COM1" | "COM2" | "COM3" | "COM4" | "COM5" | "COM6" | "COM7" | "COM8" | "COM9" | "LPT1" | "LPT2" | "LPT3" | "LPT4" | "LPT5" | "LPT6" | "LPT7" | "LPT8" | "LPT9")
}

fn valid_https_url(value: &str) -> bool {
    let Some(rest) = value.strip_prefix("https://") else { return false };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    !authority.is_empty()
        && !authority.contains('@')
        && !authority.starts_with('.')
        && authority.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b':'))
        && !value.bytes().any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
}

pub fn validate_install_url(url: &str) -> Result<(), &'static str> {
    if valid_https_url(url) { Ok(()) } else { Err("plugin download URL must be a valid HTTPS URL without credentials") }
}

pub fn validate_update_identity(id: &str, name: &str, commit: &str) -> Result<(), &'static str> {
    if !valid_identifier(id) { return Err("invalid plugin identifier"); }
    if !valid_plugin_name(name) { return Err("invalid plugin name"); }
    if !commit.is_empty()
        && (commit.len() > 128 || !commit.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')))
    {
        return Err("invalid plugin commit identifier");
    }
    Ok(())
}

fn encode_query_component(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

pub fn handle(request: &Value) -> Result<Value, &'static str> {
    match request.get("op").and_then(Value::as_str) {
        Some("plugin_install_validate") => {
            let url = request.get("url").and_then(Value::as_str).ok_or("missing plugin download URL")?;
            validate_install_url(url)?;
            Ok(json!({"valid": true}))
        }
        Some("plugin_name_validate") => {
            let name = request.get("name").and_then(Value::as_str).ok_or("missing plugin name")?;
            if !valid_plugin_name(name) { return Err("invalid plugin name"); }
            Ok(json!({"valid": true}))
        }
        Some("plugin_update_validate") => {
            let id = request.get("id").and_then(Value::as_str).ok_or("missing plugin identifier")?;
            let name = request.get("name").and_then(Value::as_str).ok_or("missing plugin name")?;
            let commit = request.get("commit").and_then(Value::as_str).unwrap_or("");
            validate_update_identity(id, name, commit)?;
            Ok(json!({"valid": true}))
        }
        Some("plugin_update_plan") => {
            let id = request.get("id").and_then(Value::as_str).ok_or("missing plugin identifier")?;
            let name = request.get("name").and_then(Value::as_str).ok_or("missing plugin name")?;
            let commit = request.get("commit").and_then(Value::as_str).unwrap_or("");
            let is_star = request.get("star").and_then(Value::as_bool).ok_or("missing plugin package type")?;
            validate_update_identity(id, name, commit)?;
            let extension = if is_star { "star" } else { "zip" };
            let url = format!("https://steambrew.app/api/v1/plugins/download?id={}&n={}.{}",
                encode_query_component(id), encode_query_component(name), extension);
            Ok(json!({"valid": true, "url": url, "format": extension, "commit": commit}))
        }
        _ => Err("unknown plugin installer operation"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_https_download_url() {
        assert!(validate_install_url("https://steambrew.app/api/v1/plugins/download?id=abc").is_ok());
    }
    #[test]
    fn rejects_insecure_or_credentialed_download_url() {
        assert!(validate_install_url("http://example.com/plugin.zip").is_err());
        assert!(validate_install_url("https://user:pass@example.com/plugin.zip").is_err());
        assert!(validate_install_url("file:///tmp/plugin.zip").is_err());
    }
    #[test]
    fn rejects_path_like_plugin_names() {
        assert!(validate_update_identity("plugin-id", "../outside", "").is_err());
        assert!(validate_update_identity("plugin-id", "My Plugin", "").is_ok());
        assert!(validate_update_identity("plugin-id", "CON", "").is_err());
        assert!(validate_update_identity("plugin-id", "name.", "").is_err());
        let plan = handle(&json!({"op":"plugin_update_plan","id":"my-id","name":"My Plugin","star":false})).unwrap();
        assert_eq!(plan["url"], "https://steambrew.app/api/v1/plugins/download?id=my-id&n=My%20Plugin.zip");
        assert!(validate_update_identity("plugin-id", "safe-plugin", "deadbeef").is_ok());
    }
}
