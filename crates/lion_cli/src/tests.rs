use std::fs;

use tempfile::tempdir;

use crate::build::{
    NativeBuildOptions, build_project_with_options, compile_to_mir, compile_to_rust,
};
use crate::cli::{BuildArgs, BuildModeArg};

#[test]
fn compiles_hello_world_program() {
    let rust =
        compile_to_rust("fn main():\n    print(\"hello\")\n").expect("compilation should succeed");
    let user_code = rust
        .file("src/user_code.rs")
        .expect("user code should be emitted");
    assert!(user_code.contains("println!"));
}

#[test]
fn emits_cleaner_string_codegen_for_arrays_showcase() {
    let source = include_str!("../../../examples/arrays_showcase/src/main.lion");
    let rust = compile_to_rust(source).expect("compilation should succeed");
    let user_code = rust
        .file("src/user_code.rs")
        .expect("user code should be emitted");

    assert!(user_code.contains(".is_empty()"));
    assert!(!user_code.contains("len() as i64 == 0"));
    assert!(!user_code.contains("format!(\"{}{}\", format!("));
    assert!(!user_code.contains("{ print"));
    assert!(user_code.contains("concat_many("));
}

#[test]
fn interpreter_executes_basic_program() {
    let compiled = compile_to_mir(
        "fn main():\n    let nums = [1, 2, 3]\n    print(to_string(nums[0]))\n",
    )
    .expect("program should compile");

    lion_interp::run_program(&compiled.mir).expect("interpreter should run");
}

#[test]
fn native_build_reuses_cached_artifact_when_inputs_match() {
    let dir = tempdir().expect("tempdir should succeed");
    fs::create_dir_all(dir.path().join("src")).expect("src dir should be created");
    fs::write(
        dir.path().join("lion.toml"),
        "[package]\nname = \"cache_demo\"\nversion = \"0.1.0\"\nentry = \"src/main.lion\"\n",
    )
    .expect("manifest write should succeed");
    fs::write(
        dir.path().join("src/main.lion"),
        "fn main():\n    print(\"hello\")\n",
    )
    .expect("source write should succeed");

    let args = BuildArgs {
        mode: BuildModeArg::Standalone,
        lib: false,
        verbose: false,
    };
    let artifact = build_project_with_options(
        dir.path(),
        args.clone(),
        NativeBuildOptions {
            verbose: false,
            reuse_cached: true,
        },
    )
    .expect("first build should succeed");
    let metadata_before =
        fs::read_to_string(dir.path().join("build").join("build-meta.json")).expect("metadata");

    let cached_artifact = build_project_with_options(
        dir.path(),
        args,
        NativeBuildOptions {
            verbose: false,
            reuse_cached: true,
        },
    )
    .expect("cached build should succeed");
    let metadata_after =
        fs::read_to_string(dir.path().join("build").join("build-meta.json")).expect("metadata");

    assert_eq!(artifact, cached_artifact);
    assert_eq!(metadata_before, metadata_after);
}

#[test]
fn unknown_identifier_renders_rust_like_diagnostic() {
    let error = compile_to_mir("fn main():\n    print(nufms)\n").expect_err("program should fail");
    let rendered = error.render();

    assert!(rendered.contains("error[E1203]: unknown identifier `nufms`"));
    assert!(rendered.contains("--> src/main.lion:2:11"));
    assert!(rendered.contains("print(nufms)"));
    assert!(rendered.contains("^"));
}

#[test]
fn parser_error_renders_rust_like_diagnostic() {
    let error =
        compile_to_mir("fn main()\n    print(\"hello\")\n").expect_err("program should fail");
    let rendered = error.render();

    assert!(rendered.contains("error[E1101]: expected :"));
    assert!(rendered.contains("--> src/main.lion:1:10"));
}
