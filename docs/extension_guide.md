# Extension Authoring Guide

## Overview

dng-code supports extensions that can add commands, keybindings, views, and language support. Extensions are packaged as WebAssembly modules and run in a sandboxed environment.

## Extension Structure

```
my-extension/
├── Cargo.toml
├── src/
│   └── lib.rs
└── dng-extension.json
```

### dng-extension.json

```json
{
  "name": "my-extension",
  "version": "1.0.0",
  "description": "My extension description",
  "author": "Your Name",
  "main": "my_extension.wasm",
  "commands": [
    {
      "id": "my-extension.hello",
      "title": "Say Hello",
      "category": "My Extension"
    }
  ],
  "keybindings": [
    {
      "command": "my-extension.hello",
      "key": "ctrl+alt+h",
      "when": "editorTextFocus"
    }
  ],
  "views": [
    {
      "id": "my-extension.view",
      "title": "My View",
      "icon": "view.svg"
    }
  ]
}
```

## Creating an Extension

### 1. Create a new Rust library project

```toml
# Cargo.toml
[package]
name = "my-extension"
version = "1.0.0"
edition = "2024"

[lib]
crate-type = ["cdylib"]

[dependencies]
dng-extension-api = { path = "../crates/extension_api" }
wasm-bindgen = "0.2"
```

### 2. Implement extension entry point

```rust
// src/lib.rs
use dng_extension_api::*;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(start)]
pub fn start() {
    console_error_panic_hook::set_once();
    
    // Register commands
    commands::register("my-extension.hello", |_args| {
        println!("Hello from extension!");
        Ok(())
    });
    
    // Register keybindings
    keybindings::register("ctrl+alt+h", "my-extension.hello");
    
    // Register views
    views::register_view("my-extension.view", "My View");
}
```

### 3. Build for WebAssembly

```bash
# Add wasm target
rustup target add wasm32-unknown-unknown

# Build
cargo build --target wasm32-unknown-unknown --release

# Output: target/wasm32-unknown-unknown/release/my_extension.wasm
```

## Extension API Reference

### Commands

Register a command handler:

```rust
commands::register("my-extension.hello", |args| {
    // args is Option<serde_json::Value>
    Ok(())
});
```

Execute a command from another extension:

```rust
commands::execute("my-extension.hello", Some(serde_json::json!({"key": "value"})));
```

### Keybindings

Register a keybinding:

```rust
keybindings::register("ctrl+alt+h", "my-extension.hello");
```

Unregister:

```rust
keybindings::unregister("ctrl+alt+h");
```

### Views

Register a view panel:

```rust
views::register_view("my-extension.view", "My View");
```

### Settings

Read extension settings:

```rust
let settings = settings::get_extension_settings("my-extension");
```

## Publishing

1. Build your extension to `.wasm`
2. Create a GitHub release with the `.wasm` file as an asset
3. Users can install via the Extensions view in dng-code

## Security

Extensions run in a sandboxed WebAssembly environment. They cannot access the file system or network directly - all interactions go through the dng-code extension host API.