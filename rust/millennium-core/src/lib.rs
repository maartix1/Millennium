//! Small, side-effect-free Rust components for the incremental Millennium migration.
//!
//! This crate intentionally does not access global configuration, the filesystem,
//! Steam internals, or frontend/child-process notification channels.
#![deny(unsafe_op_in_unsafe_fn)]

pub mod cmdline;
pub mod semver;
pub mod plugin_deps;
pub mod css;
pub mod star;
pub mod plugin_policy;
pub mod installer;
pub mod config;

use serde_json::{Map, Value};
use std::fmt;
use std::collections::BTreeMap;

fn json_bytes(request: &Value) -> Result<Vec<u8>, ()> {
    request.get("bytes").and_then(Value::as_array).ok_or(())?.iter().map(|b| b.as_u64().and_then(|v| u8::try_from(v).ok()).ok_or(())).collect()
}

pub const MAX_CONFIG_KEYS: usize = 256;
pub const MAX_VALUE_BYTES: usize = 256 * 1024;
pub const MAX_KEY_BYTES: usize = 512;
pub const RESERVED_PLUGIN_NAME: &str = "enabledPlugins";

/// Validation failures corresponding to the current C++ plugin-config contract.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigValidationError {
    ReservedPluginName,
    KeyTooLong,
    TooManyKeys,
    ValueTooLarge,
}

impl fmt::Display for ConfigValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ReservedPluginName => write!(f, "reserved plugin name: {RESERVED_PLUGIN_NAME}"),
            Self::KeyTooLong => write!(f, "config key too long (max 512 bytes)"),
            Self::TooManyKeys => write!(f, "plugin config key limit exceeded (max 256)"),
            Self::ValueTooLarge => write!(f, "plugin config value too large (max 256KB)"),
        }
    }
}

impl std::error::Error for ConfigValidationError {}

/// Validate one plugin configuration write.
///
/// `current_config` is the plugin's existing JSON object. The size check uses
/// compact UTF-8 JSON bytes, matching the C++ implementation's `value.dump().size()`.
/// This function has no side effects; persistence and notifications remain owned
/// by the existing C++ layer until an explicit integration step is reviewed.
pub fn validate_plugin_config(
    plugin_name: &str,
    current_config: &Map<String, Value>,
    key: &str,
    value: &Value,
) -> Result<(), ConfigValidationError> {
    if plugin_name == RESERVED_PLUGIN_NAME {
        return Err(ConfigValidationError::ReservedPluginName);
    }

    if key.len() > MAX_KEY_BYTES {
        return Err(ConfigValidationError::KeyTooLong);
    }

    if !current_config.contains_key(key) && current_config.len() >= MAX_CONFIG_KEYS {
        return Err(ConfigValidationError::TooManyKeys);
    }

    let encoded = serde_json::to_vec(value).map_err(|_| ConfigValidationError::ValueTooLarge)?;
    if encoded.len() > MAX_VALUE_BYTES {
        return Err(ConfigValidationError::ValueTooLarge);
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn empty_config() -> Map<String, Value> {
        Map::new()
    }

    #[test]
    fn accepts_normal_value() {
        assert_eq!(
            validate_plugin_config("example", &empty_config(), "theme", &json!("dark")),
            Ok(())
        );
    }

    #[test]
    fn rejects_reserved_plugin_name() {
        assert_eq!(
            validate_plugin_config(RESERVED_PLUGIN_NAME, &empty_config(), "x", &json!(1)),
            Err(ConfigValidationError::ReservedPluginName)
        );
    }

    #[test]
    fn enforces_key_byte_limit() {
        let key = "a".repeat(MAX_KEY_BYTES + 1);
        assert_eq!(
            validate_plugin_config("example", &empty_config(), &key, &json!(1)),
            Err(ConfigValidationError::KeyTooLong)
        );
    }

    #[test]
    fn permits_updating_existing_key_at_capacity() {
        let mut config = Map::new();
        for index in 0..MAX_CONFIG_KEYS {
            config.insert(format!("key-{index}"), json!(index));
        }
        assert_eq!(
            validate_plugin_config("example", &config, "key-0", &json!(42)),
            Ok(())
        );
    }

    #[test]
    fn rejects_new_key_at_capacity() {
        let mut config = Map::new();
        for index in 0..MAX_CONFIG_KEYS {
            config.insert(format!("key-{index}"), json!(index));
        }
        assert_eq!(
            validate_plugin_config("example", &config, "new-key", &json!(42)),
            Err(ConfigValidationError::TooManyKeys)
        );
    }

    #[test]
    fn enforces_serialized_value_byte_limit() {
        let value = Value::String("x".repeat(MAX_VALUE_BYTES));
        assert_eq!(
            validate_plugin_config("example", &empty_config(), "payload", &value),
            Err(ConfigValidationError::ValueTooLarge)
        );
    }
}


/// C ABI used by the native plugin dependency adapter.
///
/// Input and output are UTF-8 JSON. Calling with a null output and capacity zero
/// returns the required output size. Returns a negative value on malformed input.
#[no_mangle]
pub unsafe extern "C" fn millennium_plugin_deps_resolve_json(
    input: *const u8,
    input_len: usize,
    output: *mut u8,
    output_capacity: usize,
) -> isize {
    if input.is_null() || input_len == 0 { return -1; }
    // SAFETY: the C++ adapter passes a readable buffer of input_len bytes.
    let bytes = unsafe { std::slice::from_raw_parts(input, input_len) };
    let plugins: Vec<plugin_deps::PluginDependencies> = match serde_json::from_slice(bytes) {
        Ok(value) => value,
        Err(_) => return -2,
    };
    let (order, cycle) = plugin_deps::resolve_load_order(&plugins);
    let encoded = match serde_json::to_vec(&serde_json::json!({"order": order, "cycle": cycle})) {
        Ok(value) => value,
        Err(_) => return -3,
    };
    if output.is_null() && output_capacity == 0 { return encoded.len() as isize; }
    if output.is_null() || output_capacity < encoded.len() { return -4; }
    // SAFETY: caller provides a writable buffer with at least encoded.len() bytes.
    unsafe { std::ptr::copy_nonoverlapping(encoded.as_ptr(), output, encoded.len()); }
    encoded.len() as isize
}


/// Generic JSON bridge for the semantic-version and command-line C++ adapters.
/// The operation and payload are JSON so the native ABI remains stable.
#[no_mangle]
pub unsafe extern "C" fn millennium_core_call_json(
    input: *const u8,
    input_len: usize,
    output: *mut u8,
    output_capacity: usize,
) -> isize {
    if input.is_null() || input_len == 0 { return -1; }
    // SAFETY: the native adapter provides a readable input buffer.
    let bytes = unsafe { std::slice::from_raw_parts(input, input_len) };
    let request: Value = match serde_json::from_slice(bytes) {
        Ok(value) => value,
        Err(_) => return -2,
    };
    let operation = match request.get("op").and_then(Value::as_str) {
        Some(value) => value,
        None => return -3,
    };
    let result: Result<Value, ()> = (|| {
        match operation {
            "semver_parse" => {
                let input = request.get("version").and_then(Value::as_str).ok_or(())?;
                let version = semver::parse(input).map_err(|_| ())?;
                Ok(serde_json::json!({
                    "major": version.major, "minor": version.minor, "patch": version.patch,
                    "prerelease": version.prerelease, "build": version.build
                }))
            }
            "semver_cmp" => {
                let a = request.get("a").and_then(Value::as_str).ok_or(())?;
                let b = request.get("b").and_then(Value::as_str).ok_or(())?;
                let order = semver::cmp(a, b).map_err(|_| ())?;
                Ok(serde_json::json!(match order {
                    std::cmp::Ordering::Less => -1,
                    std::cmp::Ordering::Equal => 0,
                    std::cmp::Ordering::Greater => 1,
                }))
            }
            "semver_cmp_pre" => {
                let a = request.get("a").and_then(Value::as_str).ok_or(())?;
                let b = request.get("b").and_then(Value::as_str).ok_or(())?;
                let order = semver::cmp_pre_release(a, b).map_err(|_| ())?;
                Ok(serde_json::json!(match order {
                    std::cmp::Ordering::Less => -1,
                    std::cmp::Ordering::Equal => 0,
                    std::cmp::Ordering::Greater => 1,
                }))
            }
            "semver_satisfies" => {
                let version = request.get("version").and_then(Value::as_str).ok_or(())?;
                let range = request.get("range").and_then(Value::as_str).ok_or(())?;
                Ok(serde_json::json!(semver::satisfies(version, range)))
            }
            "cmdline_parse" => {
                let input = request.get("command").and_then(Value::as_str).ok_or(())?;
                let command = cmdline::Command::new(Some(input));
                Ok(serde_json::json!({"exec": command.exec, "params": command.params}))
            }
            "cmdline_build" => {
                let exec = request.get("exec").and_then(Value::as_str).ok_or(())?;
                let params = request.get("params").and_then(Value::as_array).ok_or(())?;
                let mut command = cmdline::Command { exec: exec.to_owned(), params: Vec::new() };
                for param in params {
                    command.params.push(param.as_str().ok_or(())?.to_owned());
                }
                Ok(serde_json::json!(command.build()))
            }
            "css_parse_root" => {
                let content = request.get("content").and_then(Value::as_str).ok_or(())?;
                Ok(css::parse_root(content))
            }
            "css_trim" => Ok(serde_json::json!(css::trim(request.get("value").and_then(Value::as_str).ok_or(())?))),
            "css_expand_hex" => Ok(serde_json::json!(css::expand_hex(request.get("color").and_then(Value::as_str).ok_or(())?))),
            "css_parse_color" | "css_try_raw_parse" => {
                let color = request.get("color").and_then(Value::as_str).ok_or(())?;
                let kind = if operation == "css_parse_color" { css::parse_color(color) } else { css::try_raw_parse(color) };
                Ok(serde_json::json!(kind as i32))
            }
            "css_color_to_hex" | "css_color_from_hex" => {
                let color = request.get("color").and_then(Value::as_str).ok_or(())?;
                let kind = match request.get("type").and_then(Value::as_i64).ok_or(())? {
                    1 => css::ColorType::RawRgb, 2 => css::ColorType::Rgb, 3 => css::ColorType::RawRgba,
                    4 => css::ColorType::Rgba, 5 => css::ColorType::Hex, 6 => css::ColorType::Unknown, _ => return Err(()),
                };
                let result = if operation == "css_color_to_hex" { css::to_hex(color, kind) } else { css::from_hex(color, kind) };
                Ok(result.map(Value::String).unwrap_or(Value::Null))
            }
            "css_generate_color_metadata" => {
                let props: BTreeMap<String, String> = serde_json::from_value(request.get("properties").cloned().ok_or(())?).map_err(|_| ())?;
                let raw = request.get("property_map").and_then(Value::as_object).ok_or(())?;
                let mut metadata = BTreeMap::new();
                for (key, value) in raw {
                    metadata.insert(key.clone(), (
                        value.get("name").and_then(Value::as_str).unwrap_or_default().to_owned(),
                        value.get("description").and_then(Value::as_str).unwrap_or_default().to_owned()
                    ));
                }
                Ok(css::generate_color_metadata(&props, &metadata))
            }
            "css_extract_root_block" => Ok(serde_json::json!(css::extract_root_block(request.get("content").and_then(Value::as_str).ok_or(())?))),
            "css_parse_properties" => {
                let (props, metadata) = css::parse_properties(request.get("content").and_then(Value::as_str).ok_or(())?);
                let property_map: serde_json::Map<String, Value> = metadata.into_iter().map(|(key, (name, description))| (key, serde_json::json!({"name": name, "description": description}))).collect();
                Ok(serde_json::json!({"properties": props, "property_map": property_map}))
            }
            "star_strip_parity" => {
                let data = json_bytes(&request)?;
                Ok(serde_json::json!(star::strip_parity(&data).map_err(|_| ())?))
            }
            "star_parse_entries" => {
                let data = json_bytes(&request)?;
                star::parse_entries(&data).map_err(|_| ())
            }
            "star_decompress" => {
                let data = json_bytes(&request)?;
                Ok(serde_json::json!(star::decompress(&data).map_err(|_| ())?))
            }
            "config_merge_defaults" => {
                let current = request.get("current").ok_or(())?;
                let defaults = request.get("defaults").ok_or(())?;
                config::merge_defaults(current, defaults)
            }
            "plugin_config_validate" => {
                let plugin_name = request.get("plugin_name").and_then(Value::as_str).ok_or(())?;
                let key = request.get("key").and_then(Value::as_str).ok_or(())?;
                let value = request.get("value").ok_or(())?;
                let current = request.get("current").and_then(Value::as_object).ok_or(())?;
                match validate_plugin_config(plugin_name, current, key, value) {
                    Ok(()) => Ok(serde_json::json!({"valid": true, "error": ""})),
                    Err(error) => Ok(serde_json::json!({"valid": false, "error": error.to_string()})),
                }
            }
            "plugin_install_validate" | "plugin_name_validate" | "plugin_update_validate" | "plugin_update_plan" => {
                installer::handle(&request).map_err(|_| ())
            }
            "plugin_find_unmet" => {
                let specs: Vec<String> = request.get("specs").and_then(Value::as_array).ok_or(())?.iter().map(|v| v.as_str().map(str::to_owned).ok_or(())).collect::<Result<_, _>>()?;
                let active: std::collections::BTreeMap<String, String> = serde_json::from_value(request.get("active").cloned().ok_or(())?).map_err(|_| ())?;
                Ok(serde_json::json!(plugin_policy::find_unmet(&specs, &active)))
            }
            "plugin_policy" => Ok(plugin_policy::evaluate(&request)),
            "plugin_toggle_enabled" => {
                let current = request.get("enabled").and_then(Value::as_array).ok_or(())?;
                let names: Result<Vec<String>, ()> = current.iter().map(|v| v.as_str().map(str::to_owned).ok_or(())).collect();
                let name = request.get("name").and_then(Value::as_str).ok_or(())?;
                let enabled = request.get("enable").and_then(Value::as_bool).ok_or(())?;
                Ok(serde_json::json!(plugin_policy::toggle_enabled(&names?, name, enabled)))
            },
            _ => Err(()),
        }
    })();
    let encoded = match result.and_then(|value| serde_json::to_vec(&value).map_err(|_| ())) {
        Ok(value) => value,
        Err(_) => return -4,
    };
    if output.is_null() && output_capacity == 0 { return encoded.len() as isize; }
    if output.is_null() || output_capacity < encoded.len() { return -5; }
    // SAFETY: caller provides a writable buffer with at least encoded.len() bytes.
    unsafe { std::ptr::copy_nonoverlapping(encoded.as_ptr(), output, encoded.len()); }
    encoded.len() as isize
}
