//! Small, side-effect-free Rust components for the incremental Millennium migration.
#![deny(unsafe_op_in_unsafe_fn)]
//!
//! This crate intentionally does not access global configuration, the filesystem,
//! Steam internals, or frontend/child-process notification channels.

pub mod cmdline;
pub mod semver;
pub mod plugin_deps;

use serde_json::{Map, Value};
use std::fmt;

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
