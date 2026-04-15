use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};

#[derive(Parser)]
#[command(name = "lion", about = "Lion language CLI")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Subcommand)]
pub enum Commands {
    New(NewArgs),
    Build(BuildArgs),
    Run(RunArgs),
    Check(ProjectArgs),
    Test(ProjectArgs),
    Repl,
    Fmt(FmtArgs),
    Lsp,
    Pkg(PkgArgs),
}

#[derive(Args)]
pub struct NewArgs {
    pub name: String,
}

#[derive(Copy, Clone, Debug, Eq, PartialEq, ValueEnum)]
pub enum BuildModeArg {
    Standalone,
    RuntimeLinked,
}

#[derive(Args, Clone)]
pub struct BuildArgs {
    #[arg(long, default_value = "standalone", value_enum)]
    pub mode: BuildModeArg,
    #[arg(long)]
    pub lib: bool,
    #[arg(long)]
    pub verbose: bool,
    #[arg(value_name = "PATH")]
    pub path: Option<PathBuf>,
}

#[derive(Copy, Clone, Debug, Eq, PartialEq, ValueEnum)]
pub enum RunEngineArg {
    Auto,
    Interp,
    Native,
}

#[derive(Args, Clone)]
pub struct RunArgs {
    #[arg(long, default_value = "auto", value_enum)]
    pub engine: RunEngineArg,
    #[arg(long, default_value = "standalone", value_enum)]
    pub mode: BuildModeArg,
    #[arg(long)]
    pub lib: bool,
    #[arg(long)]
    pub verbose: bool,
    #[arg(value_name = "PATH")]
    pub path: Option<PathBuf>,
}

#[derive(Args, Clone)]
pub struct ProjectArgs {
    #[arg(value_name = "PATH")]
    pub path: Option<PathBuf>,
}

#[derive(Args)]
pub struct FmtArgs {
    #[arg(default_value = "src/main.lion")]
    pub path: PathBuf,
}

#[derive(Args)]
pub struct PkgArgs {
    #[command(subcommand)]
    pub command: PkgCommand,
}

#[derive(Subcommand)]
pub enum PkgCommand {
    Add { dependency: String },
    Publish,
    Install { package: String },
}
