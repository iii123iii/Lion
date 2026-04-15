# Lion Roadmap Snapshot

## Done in this repository

- workspace and crate graph scaffolding
- CLI entrypoints
- lexer with indentation support
- parser and AST for a coherent language subset
- typed semantic checking that annotates expressions before MIR lowering
- executable output for simple applications
- builtins for file I/O and basic HTTP requests
- string/JSON helper builtins
- real LSP-backed VS Code extension MVP

## Next recommended milestones

1. Replace the current tree MIR with a CFG-oriented MIR.
2. Extract the generated runtime helpers into a real shared runtime crate/ABI.
3. Replace Rust-based code emission with true LLVM IR generation.
4. Add module imports and richer semantic diagnostics.
5. Add exceptions, enums, traits, and async lowering.
6. Add package artifacts and the binary module format.
