use proc_macro2::TokenStream;
use prettyplease::unparse;
use syn::{File, parse2, parse_file};

use crate::error::{CodegenError, Result};

pub fn assemble_file(tokens: TokenStream, path: &str) -> Result<String> {
    let file = parse_syn_file(path, tokens)?;
    Ok(unparse(&file))
}

pub fn parse_syn_file(path: &str, tokens: TokenStream) -> Result<File> {
    parse2(tokens.clone()).map_err(|err| CodegenError::InvalidGeneratedRust {
        file: path.to_string(),
        parse_error: err.to_string(),
        raw_tokens: tokens.to_string(),
    })
}

pub fn parse_runtime_template(path: &str, source: &str) -> Result<()> {
    parse_file(source).map_err(|err| CodegenError::InvalidGeneratedRust {
        file: path.to_string(),
        parse_error: err.to_string(),
        raw_tokens: source.to_string(),
    })?;
    Ok(())
}
