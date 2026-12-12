# Native file controllers

Separate-file controller architecture. Requires Rust 1.88+.
The Rust compiler and rust-analyzer load `src/chat.rs` and its children using
ordinary `mod` declarations. `controller_module!` receives local handler
syntax directly and generates the controller API in the surrounding module.
No file reads, span-to-filesystem lookup, build scripts or special IDE settings
are required by the native macro.

Run from the repository root:

```sh
cargo run --manifest-path examples/native-controller/Cargo.toml
curl -H 'x-test-auth: 1' http://127.0.0.1:8080/chat
curl -H 'x-test-auth: 1' http://127.0.0.1:8080/chat/rooms
curl -H 'x-test-auth: 1' http://127.0.0.1:8080/chat/messages/history
curl -H 'x-test-auth: 1' http://127.0.0.1:8080/chat/source
```

This example uses a dummy header-based middleware for testing composition, not
production authentication. Requests without the header return 401. `/chat/source`
returns the original source filename, line and relative asset contents.

## Controller layout

Use `mod chat;` in the parent module. Put controller options and attributed
local handlers inside `controller_module! { (options); ... }` in `chat.rs`.
Imports, `//!` documentation, ordinary helpers and native `mod` declarations
remain outside the macro. Use `mounts(messages)` to register a separately
compiled child controller; each native child declares its own state and
OpenAPI tag. Inline child controllers inherit state and tags. Register the
controller with `.service(chat::controller())`.

See crate-level Rustdoc for the full API and rationale.

## Validation

```sh
cargo +1.88.0 test --manifest-path examples/native-controller/Cargo.toml
cargo +1.88.0 test --manifest-path examples/native-controller/Cargo.toml --all-features
python3 examples/native-controller/check_diagnostics.py --toolchain 1.88.0
rustup component add rust-analyzer
python3 examples/native-controller/check_navigation.py
```

The diagnostics script works on a temporary package copy and checks primary
source spans for syntax, type and attribute errors in root and nested files.
The runtime tests also check `file!()`, `line!()`, relative `include_str!`,
state, nested middleware, combined HTTP methods, native directory modules,
literal path overrides and OpenAPI paths and tags. The LSP script checks
module and import navigation, plus references to a helper inside the macro
body and the generated controller function. Open the example's own Cargo
package in your IDE to verify the same behaviour manually. These tests have
not yet been executed against a Rust toolchain in the release preparation
environment; rename, completion and unsaved-edit behaviour remain manual
validation items.
