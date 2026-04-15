use std::io::{self, Write};

use anyhow::Result;

pub fn run() -> Result<()> {
    let mut line = String::new();
    println!("Lion REPL MVP. Type :quit to exit.");
    loop {
        print!("lion> ");
        io::stdout().flush()?;
        line.clear();
        if io::stdin().read_line(&mut line)? == 0 {
            break;
        }
        let input = line.trim();
        if input == ":quit" {
            break;
        }
        println!("echo: {input}");
    }
    Ok(())
}
