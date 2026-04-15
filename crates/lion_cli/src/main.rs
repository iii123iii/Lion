mod build;
mod cli;
mod commands;

#[cfg(test)]
mod tests;

use anyhow::{Context, Result};
use clap::Parser;

use crate::build::{
    LionCliError, NativeBuildOptions, build_project, build_project_with_options,
    compile_to_mir_with_path, compile_to_rust, load_project_source,
};
use std::path::{Path, PathBuf};

use crate::cli::{BuildArgs, Cli, Commands, RunArgs, RunEngineArg};
use crate::commands::{cmd_fmt, cmd_new, cmd_pkg};

fn main() -> Result<()> {
    if let Err(error) = real_main() {
        eprintln!("{}", error.render());
        std::process::exit(1);
    }
    Ok(())
}

fn real_main() -> std::result::Result<(), LionCliError> {
    let cli = Cli::parse();
    match cli.command {
        Commands::New(args) => cmd_new(args).map_err(|error| LionCliError::InternalCompilerError {
            message: error.to_string(),
        }),
        Commands::Build(args) => {
            let root = project_root(args.path.as_deref())?;
            let artifact = build_project(&root, args)?;
            println!("{}", artifact.display());
            Ok(())
        }
        Commands::Run(args) => run_command(args),
        Commands::Check(args) => {
            let root = project_root(args.path.as_deref())?;
            let (source, path) = load_project_source(&root)?;
            compile_to_mir_with_path(&source, &path)?;
            compile_to_rust(&source)?;
            println!("check succeeded");
            Ok(())
        }
        Commands::Test(args) => {
            let root = project_root(args.path.as_deref())?;
            let (source, path) = load_project_source(&root)?;
            compile_to_mir_with_path(&source, &path)?;
            compile_to_rust(&source)?;
            println!("no Lion tests discovered yet; parser and semantic checks passed");
            Ok(())
        }
        Commands::Repl => lion_repl::run().map_err(|error| LionCliError::InternalCompilerError {
            message: error.to_string(),
        }),
        Commands::Fmt(args) => cmd_fmt(args).map_err(|error| LionCliError::InternalCompilerError {
            message: error.to_string(),
        }),
        Commands::Lsp => {
            let runtime = tokio::runtime::Runtime::new()
                .context("failed to create tokio runtime")
                .map_err(|error| LionCliError::InternalCompilerError {
                    message: error.to_string(),
                })?;
            runtime.block_on(lion_lsp::run_stdio()).map_err(|error| {
                LionCliError::InternalCompilerError {
                    message: error.to_string(),
                }
            })
        }
        Commands::Pkg(args) => cmd_pkg(args).map_err(|error| LionCliError::InternalCompilerError {
            message: error.to_string(),
        }),
    }
}

fn run_command(args: RunArgs) -> std::result::Result<(), LionCliError> {
    let root = project_root(args.path.as_deref())?;
    match args.engine {
        RunEngineArg::Interp => run_interpreter(&root),
        RunEngineArg::Native => run_native(&root, args),
        RunEngineArg::Auto => match run_interpreter(&root) {
            Ok(()) => Ok(()),
            Err(error) if error.is_engine_unsupported() => run_native(&root, args),
            Err(error) => Err(error),
        },
    }
}

fn run_interpreter(root: &std::path::Path) -> std::result::Result<(), LionCliError> {
    let (source, path) = load_project_source(root)?;
    let compiled = compile_to_mir_with_path(&source, &path)?;
    lion_interp::run_program(&compiled.mir).map_err(|error| LionCliError::InternalCompilerError {
        message: error.to_string(),
    })
}

fn run_native(root: &std::path::Path, args: RunArgs) -> std::result::Result<(), LionCliError> {
    let artifact = build_project_with_options(
        root,
        BuildArgs {
            mode: args.mode,
            lib: args.lib,
            verbose: args.verbose,
            path: Some(root.to_path_buf()),
        },
        NativeBuildOptions {
            verbose: args.verbose,
            reuse_cached: true,
        },
    )?;
    let status = std::process::Command::new(&artifact)
        .status()
        .with_context(|| format!("failed to run {}", artifact.display()))
        .map_err(|error| LionCliError::NativeToolFailure {
            message: error.to_string(),
        })?;
    if !status.success() {
        return Err(LionCliError::NativeToolFailure {
            message: format!("application exited with status {status}"),
        });
    }
    Ok(())
}

pub(crate) fn project_root(path: Option<&Path>) -> std::result::Result<PathBuf, LionCliError> {
    let base = match path {
        Some(path) => path.to_path_buf(),
        None => std::env::current_dir().map_err(|error| LionCliError::InternalCompilerError {
            message: error.to_string(),
        })?,
    };

    if base.is_file() {
        return Ok(base
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from(".")));
    }

    Ok(base)
}
