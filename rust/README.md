# Rust migration

This directory contains the first isolated Rust slice of the Millennium migration.
The existing C/C++ implementation remains authoritative and unchanged.

## Current slice

- `millennium-core` is a Rust workspace crate.
- `validate_plugin_config` ports the pure validation rules from
  `src/bindings/plugin_config.cc`: reserved plugin name, 512-byte key limit,
  256-key limit, and 256 KiB serialized JSON value limit.
- The function is side-effect-free. It does not write configuration, access
  global state, or send frontend/Lua notifications.
- Unit tests cover the limits and the existing-key-at-capacity case.

## Build and test

From the repository root:

```sh
cargo test --workspace
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
```

## Integration policy

Do not replace the current C++ implementation or wire Rust into the production
shared library until the Rust crate builds on the supported Windows, Linux
(x86/x64 where applicable), and macOS targets and parity tests are in place.
The initial workspace is deliberately independent of CMake so that introducing
Rust does not change existing build prerequisites.

When FFI is introduced, expose a narrow C ABI with explicit ownership rules,
opaque handles where appropriate, and no Rust-owned references crossing the ABI.
Keep Steam injection, platform bootstrap, hooks, and other process-sensitive
boundaries in their existing native implementation until separately evaluated.

## Proposed sequence

1. Port and test pure validation/serialization helpers.
2. Port isolated configuration transformations with golden parity tests.
3. Add a narrow C ABI and integrate one opt-in target in CMake.
4. Compare behavior on all supported platforms before moving call sites.
5. Consider filesystem, IPC, and plugin-management modules individually.
6. Keep hooks, bootstrap, and platform-specific injection native unless a
   concrete benefit justifies the FFI and compatibility cost.

Every migrated behavior must preserve the observable API and error messages,
including byte-based limits and JSON serialization semantics.
