use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result};
use lion_fmt::format_source;

use crate::cli::{FmtArgs, NewArgs, PkgArgs, PkgCommand};

pub fn cmd_new(args: NewArgs) -> Result<()> {
    let root = PathBuf::from(&args.name);
    fs::create_dir_all(root.join("src"))
        .with_context(|| format!("failed to create {}", root.display()))?;

    fs::write(
        root.join("lion.toml"),
        format!(
            "[package]\nname = {:?}\nversion = \"0.1.0\"\nentry = \"src/main.lion\"\n",
            args.name
        ),
    )?;
    fs::write(
        root.join("src/main.lion"),
        "fn main():\n    print(\"Hello from Lion!\")\n",
    )?;
    println!("created {}", root.display());
    Ok(())
}

pub fn cmd_fmt(args: FmtArgs) -> Result<()> {
    let source = fs::read_to_string(&args.path)
        .with_context(|| format!("failed to read {}", args.path.display()))?;
    fs::write(&args.path, format_source(&source))
        .with_context(|| format!("failed to write {}", args.path.display()))?;
    println!("formatted {}", args.path.display());
    Ok(())
}

pub fn cmd_pkg(args: PkgArgs) -> Result<()> {
    match args.command {
        PkgCommand::Add { dependency } => {
            println!("package add is scaffolded but not implemented yet: {dependency}");
        }
        PkgCommand::Publish => {
            println!("package publish is scaffolded but not implemented yet");
        }
        PkgCommand::Install { package } => {
            println!("package install is scaffolded but not implemented yet: {package}");
        }
    }
    Ok(())
}
