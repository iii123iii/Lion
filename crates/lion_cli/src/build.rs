use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use anyhow::Result;
use lion_codegen_llvm::{EmitOutput, emit_crate};
use lion_diagnostics::{
    Diagnostic, DiagnosticBundle, DiagnosticPhase, RenderedDiagnosticOptions, Severity,
};
use lion_lexer::lex;
use lion_mir::{MirProgram, lower as lower_to_mir};
use lion_parser::parse_module;
use lion_pkg::Manifest;
use lion_resolve::lower as lower_to_hir;
use lion_runtime::RuntimeMode;
use lion_types::type_module;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::cli::{BuildArgs, BuildModeArg};

const GENERATED_SERDE_JSON_VERSION: &str = "1.0";
const GENERATED_UREQ_VERSION: &str = "2.12";
const GENERATED_RUSQLITE_VERSION: &str = "0.37";

#[derive(Clone, Copy, Debug)]
pub struct NativeBuildOptions {
    pub verbose: bool,
    pub reuse_cached: bool,
}

#[derive(Debug)]
pub struct CompiledProgram {
    pub typed: lion_types::TypedModule,
    pub mir: MirProgram,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BuildInputsFingerprint {
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct BuildMetadata {
    package: String,
    version: String,
    mode: String,
    stdlib: String,
    compiler_version: String,
    engine_used_last: String,
    build_engine: String,
    needs_cargo: bool,
    dependencies: Vec<String>,
    native_fingerprint: BuildInputsFingerprint,
    generated_root: PathBuf,
    crate_root: PathBuf,
    generated_files: Vec<String>,
    artifact: PathBuf,
}

#[derive(Debug)]
pub enum LionCliError {
    UserProgramDiagnostic {
        bundle: DiagnosticBundle,
        source: String,
        source_path: String,
    },
    EngineUnsupported {
        message: String,
    },
    InternalCompilerError {
        message: String,
    },
    NativeToolFailure {
        message: String,
    },
}

impl LionCliError {
    pub fn render(&self) -> String {
        match self {
            LionCliError::UserProgramDiagnostic {
                bundle,
                source,
                source_path,
            } => {
                bundle.render_with_options(source, RenderedDiagnosticOptions::terminal(source_path))
            }
            LionCliError::EngineUnsupported { message }
            | LionCliError::InternalCompilerError { message }
            | LionCliError::NativeToolFailure { message } => message.clone(),
        }
    }

    pub fn is_engine_unsupported(&self) -> bool {
        matches!(self, LionCliError::EngineUnsupported { .. })
    }
}

pub fn build_project(root: &Path, args: BuildArgs) -> std::result::Result<PathBuf, LionCliError> {
    let verbose = args.verbose;
    build_project_with_options(
        root,
        args,
        NativeBuildOptions {
            verbose,
            reuse_cached: false,
        },
    )
}

pub fn build_project_with_options(
    root: &Path,
    args: BuildArgs,
    options: NativeBuildOptions,
) -> std::result::Result<PathBuf, LionCliError> {
    if args.lib {
        return Err(LionCliError::InternalCompilerError {
            message: "library output (.lmod) is planned but not implemented in the MVP".to_string(),
        });
    }

    let mode = match args.mode {
        BuildModeArg::Standalone => RuntimeMode::Standalone,
        BuildModeArg::RuntimeLinked => RuntimeMode::RuntimeLinked,
    };

    if mode == RuntimeMode::RuntimeLinked {
        return Err(LionCliError::EngineUnsupported {
            message: "runtime-linked builds are planned but not implemented in the MVP".to_string(),
        });
    }

    let manifest_path = root.join("lion.toml");
    let manifest_text =
        fs::read_to_string(&manifest_path).map_err(internal_io_error(&manifest_path))?;
    let (source, entry_path) = load_project_source(root)?;
    let compiled = compile_to_mir_with_path(&source, &entry_path)?;
    let emitted = emit_crate(&compiled.typed)
        .map_err(|error| codegen_error(&source, &entry_path, error.to_string()))?;
    let manifest =
        Manifest::load(&manifest_path).map_err(|error| LionCliError::InternalCompilerError {
            message: error.to_string(),
        })?;

    let build_dir = root.join("build");
    let generated_dir = root.join("target").join("lion").join("generated");
    let generated_cargo_dir = root.join("target").join("lion").join("cargo");
    fs::create_dir_all(&build_dir).map_err(internal_io_error(&build_dir))?;
    fs::create_dir_all(&generated_dir).map_err(internal_io_error(&generated_dir))?;
    fs::create_dir_all(&generated_cargo_dir).map_err(internal_io_error(&generated_cargo_dir))?;

    let generated_crate_dir = generated_dir.join(&manifest.package.name);
    let generated_root = generated_crate_dir.join(&emitted.crate_root);
    let artifact = build_dir.join(format!("{}.exe", manifest.package.name));
    let metadata_path = build_dir.join("build-meta.json");

    let dependencies = generated_dependencies(&emitted);
    let fingerprint = fingerprint_build_inputs(
        &source,
        &manifest_text,
        mode,
        &dependencies,
        emitted.needs_cargo(),
        &emitted,
    );

    if options.reuse_cached
        && artifact.exists()
        && metadata_matches(&metadata_path, &artifact, &fingerprint).map_err(|error| {
            LionCliError::InternalCompilerError {
                message: error.to_string(),
            }
        })?
    {
        return Ok(artifact);
    }

    materialize_generated_crate(&generated_crate_dir, &emitted).map_err(|error| {
        LionCliError::InternalCompilerError {
            message: error.to_string(),
        }
    })?;

    let build_engine = if emitted.needs_cargo() {
        build_with_cargo(
            root,
            &manifest.package.name,
            &emitted,
            &artifact,
            &generated_cargo_dir,
            options.verbose,
        )?
    } else {
        build_with_rustc(
            &generated_root,
            &generated_crate_dir,
            &artifact,
            options.verbose,
        )?;
        "rustc"
    };

    let metadata = BuildMetadata {
        package: manifest.package.name,
        version: manifest.package.version,
        mode: mode.as_str().to_string(),
        stdlib: lion_std::VERSION.to_string(),
        compiler_version: env!("CARGO_PKG_VERSION").to_string(),
        engine_used_last: "native".to_string(),
        build_engine: build_engine.to_string(),
        needs_cargo: emitted.needs_cargo(),
        dependencies,
        native_fingerprint: fingerprint,
        generated_root: generated_crate_dir,
        crate_root: generated_root,
        generated_files: emitted
            .crate_files
            .iter()
            .map(|file| file.relative_path.clone())
            .collect(),
        artifact: artifact.clone(),
    };
    let metadata_json = serde_json::to_string_pretty(&metadata).map_err(|error| {
        LionCliError::InternalCompilerError {
            message: error.to_string(),
        }
    })?;
    fs::write(&metadata_path, metadata_json).map_err(internal_io_error(&metadata_path))?;

    Ok(artifact)
}

pub fn load_project_source(root: &Path) -> std::result::Result<(String, PathBuf), LionCliError> {
    let manifest_path = root.join("lion.toml");
    let manifest =
        Manifest::load(&manifest_path).map_err(|error| LionCliError::InternalCompilerError {
            message: error.to_string(),
        })?;
    let entry = manifest.entry_path(root);
    let source = fs::read_to_string(&entry).map_err(internal_io_error(&entry))?;
    Ok((source, entry))
}

pub fn compile_to_mir(source: &str) -> std::result::Result<CompiledProgram, LionCliError> {
    compile_to_mir_with_path(source, Path::new("src/main.lion"))
}

pub fn compile_to_mir_with_path(
    source: &str,
    source_path: &Path,
) -> std::result::Result<CompiledProgram, LionCliError> {
    let tokens = lex(source).map_err(|error| LionCliError::UserProgramDiagnostic {
        bundle: error.to_diagnostic(source),
        source: source.to_string(),
        source_path: source_path.display().to_string(),
    })?;
    let module = parse_module(&tokens).map_err(|error| LionCliError::UserProgramDiagnostic {
        bundle: error.to_diagnostic(),
        source: source.to_string(),
        source_path: source_path.display().to_string(),
    })?;
    let hir = lower_to_hir(&module).map_err(|bundle| LionCliError::UserProgramDiagnostic {
        bundle,
        source: source.to_string(),
        source_path: source_path.display().to_string(),
    })?;
    let typed = type_module(&hir).map_err(|bundle| LionCliError::UserProgramDiagnostic {
        bundle,
        source: source.to_string(),
        source_path: source_path.display().to_string(),
    })?;
    let mir = lower_to_mir(&typed);
    Ok(CompiledProgram { typed, mir })
}

pub fn compile_to_rust(source: &str) -> std::result::Result<EmitOutput, LionCliError> {
    let compiled = compile_to_mir(source)?;
    emit_crate(&compiled.typed)
        .map_err(|error| codegen_error(source, Path::new("src/main.lion"), error.to_string()))
}

fn build_with_rustc(
    generated_rs: &Path,
    generated_root: &Path,
    artifact: &Path,
    verbose: bool,
) -> std::result::Result<(), LionCliError> {
    let mut command = Command::new("rustc");
    command
        .current_dir(generated_root)
        .arg("--edition=2024")
        .arg("-C")
        .arg("opt-level=3")
        .arg("-C")
        .arg("codegen-units=1")
        .arg("-C")
        .arg("strip=symbols")
        .arg(generated_rs)
        .arg("-o")
        .arg(artifact);

    run_native_command(
        &mut command,
        verbose,
        || {
            format!(
                "failed to invoke rustc for Lion build {}",
                artifact.display()
            )
        },
        || format!("rustc failed while building {}", artifact.display()),
    )
}

fn build_with_cargo(
    root: &Path,
    package_name: &str,
    emitted: &EmitOutput,
    artifact: &Path,
    generated_cargo_dir: &Path,
    verbose: bool,
) -> std::result::Result<&'static str, LionCliError> {
    let cargo_project_dir = generated_cargo_dir.join(package_name);
    let cargo_target_dir = root.join("target").join("lion").join("cargo-target");
    fs::create_dir_all(&cargo_target_dir).map_err(internal_io_error(&cargo_target_dir))?;

    materialize_generated_crate(&cargo_project_dir, emitted).map_err(|error| {
        LionCliError::InternalCompilerError {
            message: error.to_string(),
        }
    })?;
    write_if_changed(
        &cargo_project_dir.join("Cargo.toml"),
        generated_cargo_manifest(package_name, emitted),
    )
    .map_err(|error| LionCliError::InternalCompilerError {
        message: error.to_string(),
    })?;

    let mut command = Command::new("cargo");
    command
        .arg("build")
        .arg("--release")
        .arg("--manifest-path")
        .arg(cargo_project_dir.join("Cargo.toml"))
        .arg("--target-dir")
        .arg(&cargo_target_dir);
    if !verbose {
        command.arg("--quiet");
    }

    run_native_command(
        &mut command,
        verbose,
        || {
            format!(
                "failed to invoke cargo for Lion build {}",
                artifact.display()
            )
        },
        || format!("cargo failed while building {}", artifact.display()),
    )?;

    let built_artifact = cargo_target_dir
        .join("release")
        .join(format!("{package_name}.exe"));
    fs::copy(&built_artifact, artifact).map_err(|error| LionCliError::InternalCompilerError {
        message: format!(
            "failed to copy generated cargo artifact {} to {}: {error}",
            built_artifact.display(),
            artifact.display()
        ),
    })?;

    Ok("cargo")
}

fn run_native_command(
    command: &mut Command,
    verbose: bool,
    invoke_error: impl FnOnce() -> String,
    build_error: impl FnOnce() -> String,
) -> std::result::Result<(), LionCliError> {
    if verbose {
        let status = command
            .status()
            .map_err(|_| LionCliError::NativeToolFailure {
                message: invoke_error(),
            })?;
        if !status.success() {
            return Err(LionCliError::NativeToolFailure {
                message: format!("{} (status {status})", build_error()),
            });
        }
        return Ok(());
    }

    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let output = command
        .output()
        .map_err(|_| LionCliError::NativeToolFailure {
            message: invoke_error(),
        })?;
    if output.status.success() {
        return Ok(());
    }

    let mut message = build_error();
    append_captured_output(&mut message, &output);
    Err(LionCliError::NativeToolFailure { message })
}

fn append_captured_output(message: &mut String, output: &Output) {
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if !stderr.is_empty() {
        message.push_str("\n\nstderr:\n");
        message.push_str(&stderr);
    }
    if !stdout.is_empty() {
        message.push_str("\n\nstdout:\n");
        message.push_str(&stdout);
    }
}

fn materialize_generated_crate(root: &Path, emitted: &EmitOutput) -> Result<()> {
    for file in &emitted.crate_files {
        let path = root.join(&file.relative_path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        write_if_changed(&path, file.source.as_str())?;
    }
    Ok(())
}

fn write_if_changed(path: &Path, contents: impl AsRef<str>) -> Result<()> {
    let contents = contents.as_ref();
    if fs::read_to_string(path).ok().as_deref() == Some(contents) {
        return Ok(());
    }
    fs::write(path, contents)?;
    Ok(())
}

fn generated_cargo_manifest(package_name: &str, emitted: &EmitOutput) -> String {
    let mut manifest = format!(
        "[package]\nname = {package_name:?}\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[workspace]\n\n[profile.release]\ncodegen-units = 1\nlto = \"thin\"\nstrip = \"symbols\"\n\n[dependencies]\n"
    );

    if emitted.needs_lion_runtime {
        let runtime_path = workspace_root().join("crates").join("lion_runtime");
        manifest.push_str(&format!(
            "lion_runtime = {{ path = {:?} }}\n",
            runtime_path.to_string_lossy().replace('\\', "/")
        ));
    }

    if emitted.needs_serde_json {
        manifest.push_str(&format!(
            "serde_json = \"{GENERATED_SERDE_JSON_VERSION}\"\n"
        ));
    }
    if emitted.needs_ureq {
        manifest.push_str(&format!("ureq = \"{GENERATED_UREQ_VERSION}\"\n"));
    }
    if emitted.needs_rusqlite {
        manifest.push_str(&format!(
            "rusqlite = {{ version = \"{GENERATED_RUSQLITE_VERSION}\", features = [\"bundled\"] }}\n"
        ));
    }

    manifest
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|path| path.parent())
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")))
        .to_path_buf()
}

fn generated_dependencies(emitted: &EmitOutput) -> Vec<String> {
    let mut deps = Vec::new();
    if emitted.needs_lion_runtime {
        deps.push("lion_runtime".to_string());
    }
    if emitted.needs_serde_json {
        deps.push("serde_json".to_string());
    }
    if emitted.needs_ureq {
        deps.push("ureq".to_string());
    }
    if emitted.needs_rusqlite {
        deps.push("rusqlite".to_string());
    }
    deps
}

fn fingerprint_build_inputs(
    source: &str,
    manifest_text: &str,
    mode: RuntimeMode,
    dependencies: &[String],
    needs_cargo: bool,
    emitted: &EmitOutput,
) -> BuildInputsFingerprint {
    let mut hasher = Sha256::new();
    hasher.update(source.as_bytes());
    hasher.update(b"\n--manifest--\n");
    hasher.update(manifest_text.as_bytes());
    hasher.update(b"\n--mode--\n");
    hasher.update(mode.as_str().as_bytes());
    hasher.update(b"\n--compiler-version--\n");
    hasher.update(env!("CARGO_PKG_VERSION").as_bytes());
    hasher.update(b"\n--stdlib-version--\n");
    hasher.update(lion_std::VERSION.as_bytes());
    hasher.update(b"\n--needs-cargo--\n");
    hasher.update(if needs_cargo { b"1" } else { b"0" });
    for dependency in dependencies {
        hasher.update(b"\n--dep--\n");
        hasher.update(dependency.as_bytes());
    }
    hasher.update(b"\n--generated-output--\n");
    update_emit_output_hash(&mut hasher, emitted);
    hasher.update(b"\n--runtime-tree--\n");
    update_path_hash(
        &mut hasher,
        &workspace_root().join("crates").join("lion_runtime"),
        Path::new(""),
    );

    let digest = hasher.finalize();
    let mut sha256 = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut sha256, "{byte:02x}");
    }
    BuildInputsFingerprint { sha256 }
}

fn update_emit_output_hash(hasher: &mut Sha256, emitted: &EmitOutput) {
    hasher.update(emitted.crate_root.as_bytes());
    hasher.update(if emitted.needs_lion_runtime {
        b"1"
    } else {
        b"0"
    });
    hasher.update(if emitted.needs_ureq { b"1" } else { b"0" });
    hasher.update(if emitted.needs_serde_json { b"1" } else { b"0" });
    hasher.update(if emitted.needs_rusqlite { b"1" } else { b"0" });
    for file in &emitted.crate_files {
        hasher.update(b"\n--file--\n");
        hasher.update(file.relative_path.as_bytes());
        hasher.update(b"\n");
        hasher.update(file.source.as_bytes());
    }
}

fn update_path_hash(hasher: &mut Sha256, path: &Path, relative: &Path) {
    if path.is_file() {
        hasher.update(b"\n--path--\n");
        hasher.update(relative.to_string_lossy().replace('\\', "/").as_bytes());
        hasher.update(b"\n");
        let contents = fs::read(path).unwrap_or_default();
        hasher.update(&contents);
        return;
    }

    if !path.is_dir() {
        return;
    }

    let mut entries = fs::read_dir(path)
        .ok()
        .into_iter()
        .flat_map(|entries| entries.filter_map(|entry| entry.ok()))
        .collect::<Vec<_>>();
    entries.sort_by_key(|entry| entry.file_name());

    for entry in entries {
        let name: OsString = entry.file_name();
        let child_relative = if relative.as_os_str().is_empty() {
            PathBuf::from(&name)
        } else {
            relative.join(&name)
        };
        update_path_hash(hasher, &entry.path(), &child_relative);
    }
}

fn metadata_matches(
    metadata_path: &Path,
    artifact: &Path,
    fingerprint: &BuildInputsFingerprint,
) -> Result<bool> {
    if !metadata_path.exists() {
        return Ok(false);
    }

    let metadata_text = fs::read_to_string(metadata_path)?;
    let metadata: BuildMetadata = serde_json::from_str(&metadata_text)?;
    Ok(metadata.artifact == artifact && metadata.native_fingerprint == *fingerprint)
}

fn codegen_error(source: &str, source_path: &Path, message: String) -> LionCliError {
    let mut bundle = DiagnosticBundle::default();
    bundle.push(Diagnostic {
        severity: Severity::Error,
        phase: DiagnosticPhase::Codegen,
        code: "E1401",
        message,
        primary_span: lion_ast::Span {
            file_id: 0,
            start_byte: 0,
            end_byte: 0,
            start_line: 1,
            start_col: 1,
            end_line: 1,
            end_col: 1,
        },
        labels: Vec::new(),
        notes: vec!["this came from the Rust code generation backend".to_string()],
        help: None,
    });
    LionCliError::UserProgramDiagnostic {
        bundle,
        source: source.to_string(),
        source_path: source_path.display().to_string(),
    }
}

fn internal_io_error(path: &Path) -> impl FnOnce(std::io::Error) -> LionCliError + '_ {
    move |error| LionCliError::InternalCompilerError {
        message: format!("failed to access {}: {error}", path.display()),
    }
}
