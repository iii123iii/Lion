# Lion VS Code Extension

This extension adds editor support for the Lion programming language in Visual Studio Code.

It is designed to work with the `lion` CLI from this repository and exposes both lightweight editor features and deeper language tooling through the Lion language server.

## Features

- `.lion` file recognition
- syntax highlighting
- language configuration and indentation-aware editing behavior
- snippets for project setup, HTTP/JSON, web server, and SQLite workflows
- completion, hover, signature help, document symbols, formatting, and go-to-definition through the Lion language server
- client-side fallback diagnostics when the language server is unavailable
- command palette commands for project creation, examples, build, run, check, test, format, and REPL flows
- VS Code task integration
- code lenses over `fn main()`

## Prerequisites

- Visual Studio Code `1.90.0` or newer
- the `lion` CLI available on `PATH`, or an explicit path configured through `lion.cliPath`

If you are developing Lion from this repository, the simplest setup is:

```powershell
cargo install --path crates/lion_cli --force
```

## Configuration

The extension contributes these settings:

- `lion.cliPath`: override the CLI executable path. Defaults to `lion`.
- `lion.enableLanguageServer`: enable or disable the Lion language server.
- `lion.saveBeforeRun`: save the active Lion editor before build, run, check, test, or format commands.

## Commands

The extension adds these commands to the Command Palette:

- `Lion: Create Lion Project`
- `Lion: Open Lion Example`
- `Lion: Run Lion Program`
- `Lion: Build Lion Project`
- `Lion: Check Lion Project`
- `Lion: Open Lion REPL`
- `Lion: Run Lion Tests`
- `Lion: Format Current File`

## Development

The extension source lives in `extensions/vscode-lion`.

Package it with:

```powershell
npm install
npm run package
```

That produces a `.vsix` bundle you can install into VS Code.

## Current Limitations

- debugging support is not implemented yet
- test explorer integration is not implemented yet
- the overall experience depends on the current Lion MVP feature set, so editor behavior will continue to evolve with the compiler and LSP
