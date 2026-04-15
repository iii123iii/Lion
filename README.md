# Lion

Lion is a Windows-first programming language implemented in Rust.

This repository is the current Lion MVP: a working vertical slice of the language, compiler pipeline, CLI, runtime helpers, examples, and VS Code tooling. It is not the full long-term Lion 1.0 feature set yet, but it is already usable for experimenting with the language and its toolchain.

## What is in this repository

- `lion` CLI commands for `new`, `build`, `run`, `check`, `test`, `fmt`, `repl`, `lsp`, and `pkg`
- a hand-written lexer, parser, CST/AST/HIR/MIR pipeline, and semantic checking crates
- native executable generation for Windows by lowering Lion to temporary Rust and compiling it
- an interpreter-backed `run --engine interp` path for supported programs
- standard runtime helpers for file I/O, HTTP, JSON, a small HTTP server API, and SQLite
- a VS Code extension with syntax support, snippets, tasks, LSP integration, and command palette actions

## Status

Lion is currently an MVP and research/prototyping codebase.

- the language is intentionally a subset
- crate boundaries are already split to match a larger future compiler/toolchain
- some commands are scaffolded but not fully implemented yet, especially parts of package management
- the main target platform is Windows

## Quick Start

### Prerequisites

- Rust `1.94.1` via `rustup`
- Windows with the MSVC Rust toolchain
- `rustc` and `cargo` on `PATH`

### Build the CLI

```powershell
cargo build -p lion_cli
```

Run it directly from the workspace root with:

```powershell
cargo run -p lion_cli -- --help
```

### Create and run a project

```powershell
cargo run -p lion_cli -- new hello_lion
cd hello_lion
..\target\debug\lion.exe run
```

You can also install the CLI locally and use `lion` from `PATH`:

```powershell
cargo install --path crates/lion_cli --force
lion --help
```

## Example

```lion
fn main():
    let body = http_get("http://example.com/")
    let title = json_get("{\"title\":\"Lion\"}", "title")
    write_text("page.txt", body)
    print(title)
```

## Current Language Subset

Supported today:

- top-level `fn`
- helper functions with typed parameters and inferred return types
- indentation-sensitive blocks
- `let` and `var`
- `if` / `elif` / `else`
- `while`
- `for` over `range(...)` and arrays
- arrays with typed parameters like `int[]`, `str[]`, and `bool[]`
- array literals like `[1, 2, 3]`
- indexing like `values[0]`
- mutable array helpers: `int_array()`, `str_array()`, `bool_array()`, `push(arr, value)`, and `pop(arr)`
- `print(expr)`
- `read_text(path)`
- `write_text(path, contents)`
- `append_text(path, contents)`, `file_exists(path)`, `delete_file(path)`
- `http_get(url)` and `http_post(url, body)` for plain `http://` URLs
- `http_put`, `http_delete`, `http_get_status`, `http_post_json`, `http_put_json`, `http_patch`, and `http_get_json_path`
- `json_get`, `json_get_int`, `json_get_bool`, `json_array_len`, `json_array_item`, `json_has_key`, `json_merge`, `json_pretty`, `json_path`, `json_path_int`, and `json_path_bool`
- `http_get_json(url, key)` for request + JSON extraction
- `server_bind`, `server_next`, `server_path`, `server_method`, `server_body`, `server_header`, `server_query`, `server_reply`, `server_reply_json`, `server_reply_html`, and `server_reply_with_type`
- `db_open`, `db_close`, `db_exec`, `db_exec_param`, `db_exec_int_param`, `db_query_str`, `db_query_int`, `db_query_param`, `db_query_int_param`, `db_query_json`, `db_rows`, `db_last_insert_id`, and `db_changes`
- `len`, `concat`, `trim`, `contains`, `starts_with`, `ends_with`, `upper`, `lower`, `replace`, `split_first`, `split_last`, `substr`, `repeat`, `to_string`, `to_int`, and `to_bool`
- `abs`, `max`, `min`, `pow`, `env_get`, `env_set`, `input`, `input_prompt`, `args_get`, `args_len`, `time_now`, `time_sleep`, `time_format`, `random_int`, `range`, and `exit`
- string and integer literals
- `true` and `false`
- function calls, array indexing, nested expressions, and `return`

See `docs/spec/language.md` for the current language snapshot.

## CLI Overview

From inside a Lion project directory:

```powershell
lion check
lion fmt
lion run
lion build
lion test
lion repl
```

Notes:

- `check` validates parsing, semantic analysis, and Rust lowering
- `run` supports `--engine auto`, `--engine interp`, and `--engine native`
- `build` supports `--mode standalone` and `--mode runtime-linked`
- `pkg` subcommands are present but still scaffold-level

## Examples

The `examples/` directory is the best place to see the current language in practice.

- `examples/hello` for the smallest project shape
- `examples/arrays_showcase` for array literals, indexing, mutation, and loops
- `examples/file_io` for reading and writing files
- `examples/http_request` and `examples/http_post_demo` for HTTP usage
- `examples/http_json_api` and `examples/json_tools` for JSON extraction helpers
- `examples/web_server` for the built-in web server flow
- `examples/sqlite_demo` for SQLite access
- `examples/string_ops`, `examples/word_counter`, and `examples/csv_builder` for text processing

## Repository Layout

- `crates/lion_cli`: CLI entrypoint and build pipeline glue
- `crates/lion_lexer`, `crates/lion_parser`: frontend parsing pipeline
- `crates/lion_cst`, `crates/lion_ast`, `crates/lion_hir`, `crates/lion_mir`: IR layers
- `crates/lion_resolve`, `crates/lion_types`: name resolution and semantic analysis
- `crates/lion_codegen_llvm`: code generation work area
- `crates/lion_runtime`, `crates/lion_std`, `crates/lion_interp`: runtime and interpreter support
- `crates/lion_fmt`, `crates/lion_lsp`, `crates/lion_repl`, `crates/lion_pkg`: developer tooling
- `extensions/vscode-lion`: VS Code extension
- `docs/spec`: language notes and roadmap snapshot

## VS Code Extension

The repository includes a VS Code extension under `extensions/vscode-lion`.

It provides:

- `.lion` file support and syntax highlighting
- snippets and editor language configuration
- formatting, hover, completion, symbols, definitions, and diagnostics through the Lion language server
- command palette actions and task integration for common CLI workflows

See `extensions/vscode-lion/README.md` for setup and development details.

## Windows Installer

The `lion` CLI package is configured for `cargo-wix` and includes a checked-in WiX project at `crates/lion_cli/wix/main.wxs`.

Build the MSI from the workspace root with:

```powershell
cargo build -p lion_cli --release
cargo wix -p lion_cli
```

The generated installer installs `lion.exe` under `Program Files\Lion\bin` and includes a `PATH Environment Variable` feature that adds that folder to the system `PATH`.

`cargo-wix` also requires the WiX Toolset compiler/linker binaries (`candle.exe` and `light.exe`) to be installed and available through `PATH`, `WIX`, or `cargo wix --bin-path`.

## Documentation

- `docs/spec/language.md`: current language subset and syntax notes
- `docs/spec/roadmap.md`: current progress and next milestones

## Development

Useful workspace commands:

```powershell
cargo fmt --all
cargo test --workspace
cargo build -p lion_cli
```

## License

This project is licensed under the MIT License. See `LICENSE`.
