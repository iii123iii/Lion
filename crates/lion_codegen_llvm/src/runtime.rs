use proc_macro2::TokenStream;
use quote::quote;

use crate::error::Result;
use crate::features::FeatureSet;
use crate::output::GeneratedRustFile;
use crate::syntax::{assemble_file, parse_runtime_template};

pub fn emit_main_file() -> Result<String> {
    assemble_file(
        quote! {
            mod runtime;
            mod user_code;

            fn main() {
                user_code::__lion_user_main();
            }
        },
        "src/main.rs",
    )
}

pub fn emit_runtime_mod_file(features: &FeatureSet) -> Result<String> {
    let module_decls = runtime_module_decls(features);
    let helpers = emit_runtime_helpers(features);
    assemble_file(
        quote! {
            #![allow(unused_imports)]
            use std::fs;
            use std::io::{BufRead, BufReader, Read, Write};
            use std::net::{TcpListener, TcpStream, TcpStream as ServerStream};
            use std::sync::{LazyLock, Mutex};

            #(#module_decls)*
            #(#helpers)*
        },
        "src/runtime/mod.rs",
    )
}

pub fn runtime_template_files(features: &FeatureSet) -> Result<Vec<GeneratedRustFile>> {
    let mut files = Vec::new();
    if features.http_get || features.http_post {
        files.push(runtime_template_file(
            "src/runtime/basic_http.rs",
            include_str!("runtime_prelude/basic_http.rs"),
        )?);
    }
    if features.http_extended {
        files.push(runtime_template_file(
            "src/runtime/http_extended.rs",
            include_str!("runtime_prelude/http_extended.rs"),
        )?);
    }
    if features.json_advanced {
        files.push(runtime_template_file(
            "src/runtime/json_advanced.rs",
            include_str!("runtime_prelude/json_advanced.rs"),
        )?);
    }
    if features.server {
        files.push(runtime_template_file(
            "src/runtime/server.rs",
            include_str!("runtime_prelude/server.rs"),
        )?);
    }
    if features.sqlite {
        files.push(runtime_template_file(
            "src/runtime/sqlite.rs",
            include_str!("runtime_prelude/sqlite.rs"),
        )?);
        if features.json_advanced {
            files.push(runtime_template_file(
                "src/runtime/sqlite_json.rs",
                include_str!("runtime_prelude/sqlite_json.rs"),
            )?);
        }
    }
    Ok(files)
}

fn runtime_template_file(path: &str, source: &str) -> Result<GeneratedRustFile> {
    parse_runtime_template(path, source)?;
    Ok(GeneratedRustFile {
        relative_path: path.to_string(),
        source: source.to_string(),
    })
}

fn runtime_module_decls(features: &FeatureSet) -> Vec<TokenStream> {
    let mut items = Vec::new();
    if features.http_get || features.http_post {
        items.push(quote! { mod basic_http; });
        items.push(quote! { pub(crate) use basic_http::*; });
    }
    if features.http_extended {
        items.push(quote! { mod http_extended; });
        items.push(quote! { pub(crate) use http_extended::*; });
    }
    if features.json_advanced {
        items.push(quote! { mod json_advanced; });
        items.push(quote! { pub(crate) use json_advanced::*; });
    }
    if features.server {
        items.push(quote! { mod server; });
        items.push(quote! { pub(crate) use server::*; });
    }
    if features.sqlite {
        items.push(quote! { mod sqlite; });
        items.push(quote! { pub(crate) use sqlite::*; });
        if features.json_advanced {
            items.push(quote! { mod sqlite_json; });
            items.push(quote! { pub(crate) use sqlite_json::*; });
        }
    }
    items
}

fn emit_runtime_helpers(features: &FeatureSet) -> Vec<TokenStream> {
    let mut items = Vec::new();

    if features.read_text {
        items.push(quote! {
            pub(crate) fn __lion_read_text(path: &str) -> String {
                fs::read_to_string(path).expect("Lion read_text failed")
            }
        });
    }
    if features.write_text {
        items.push(quote! {
            pub(crate) fn __lion_write_text(path: &str, contents: &str) {
                fs::write(path, contents).expect("Lion write_text failed");
            }
        });
    }
    if features.append_text {
        items.push(quote! {
            pub(crate) fn __lion_append_text(path: &str, contents: &str) {
                let mut file = fs::OpenOptions::new()
                    .append(true)
                    .create(true)
                    .open(path)
                    .expect("Lion append_text failed");
                file.write_all(contents.as_bytes())
                    .expect("Lion append_text write failed");
            }
        });
    }
    if features.file_ops {
        items.push(quote! {
            pub(crate) fn __lion_file_exists(path: &str) -> bool {
                std::path::Path::new(path).exists()
            }
        });
        items.push(quote! {
            pub(crate) fn __lion_delete_file(path: &str) {
                fs::remove_file(path).ok();
            }
        });
    }
    if features.json_get {
        items.push(quote! {
            pub(crate) fn __lion_json_get(text: &str, key: &str) -> String {
                let pattern = format!("\"{}\"", key);
                let Some(start) = text.find(&pattern) else { return String::new(); };
                let after = &text[start + pattern.len()..];
                let Some(colon) = after.find(':') else { return String::new(); };
                let mut value = after[colon + 1..].trim_start();
                if value.starts_with('"') {
                    value = &value[1..];
                    return value[..value.find('"').unwrap_or(value.len())].to_string();
                }
                let end = value
                    .find(|ch| matches!(ch, ',' | '}' | ']'))
                    .unwrap_or(value.len());
                value[..end].trim().to_string()
            }
        });
    }
    if features.http_get_json {
        items.push(quote! {
            pub(crate) fn __lion_http_get_json(url: &str, key: &str) -> String {
                __lion_json_get(&__lion_http_get(url), key)
            }
        });
    }
    if features.http_get && features.json_advanced {
        items.push(quote! {
            pub(crate) fn __lion_http_get_json_path(url: &str, path: &str) -> String {
                __lion_json_path(&__lion_http_get(url), path)
            }
        });
    }
    if features.util_input {
        items.push(quote! {
            pub(crate) fn __lion_input() -> String {
                let stdin = std::io::stdin();
                let mut line = String::new();
                stdin.lock().read_line(&mut line).ok();
                line.trim_end_matches(['\n', '\r']).to_string()
            }
        });
        items.push(quote! {
            pub(crate) fn __lion_input_prompt(prompt: &str) -> String {
                print!("{prompt}");
                std::io::stdout().flush().ok();
                __lion_input()
            }
        });
    }
    if features.util_env {
        items.push(quote! {
            pub(crate) fn __lion_env_get(name: &str) -> String {
                std::env::var(name).unwrap_or_default()
            }
        });
        items.push(quote! {
            pub(crate) fn __lion_env_set(name: &str, value: &str) {
                std::env::set_var(name, value);
            }
        });
        items.push(quote! {
            pub(crate) fn __lion_args_get(index: i64) -> String {
                std::env::args().nth(index as usize).unwrap_or_default()
            }
        });
        items.push(quote! {
            pub(crate) fn __lion_args_len() -> i64 {
                std::env::args().count() as i64
            }
        });
    }
    if features.util_time {
        items.push(quote! {
            pub(crate) fn __lion_time_now() -> i64 {
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs() as i64
            }
        });
        items.push(quote! {
            pub(crate) fn __lion_time_sleep(ms: i64) {
                std::thread::sleep(std::time::Duration::from_millis(ms as u64));
            }
        });
        items.push(quote! {
            pub(crate) fn __lion_time_format(secs: i64) -> String {
                let secs = secs as u64;
                let (days, rem) = (secs / 86_400, secs % 86_400);
                let (hours, rem2) = (rem / 3_600, rem % 3_600);
                let (minutes, seconds) = (rem2 / 60, rem2 % 60);
                let mut year = 1970u64;
                let mut day_offset = days;
                loop {
                    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
                    let year_days = if leap { 366 } else { 365 };
                    if day_offset < year_days {
                        break;
                    }
                    day_offset -= year_days;
                    year += 1;
                }
                let months = [31u64, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
                let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
                let mut month = 1u64;
                for (index, &month_len) in months.iter().enumerate() {
                    let month_days = if index == 1 && leap { 29 } else { month_len };
                    if day_offset < month_days {
                        break;
                    }
                    day_offset -= month_days;
                    month += 1;
                }
                format!(
                    "{year:04}-{month:02}-{:02} {hours:02}:{minutes:02}:{seconds:02} UTC",
                    day_offset + 1
                )
            }
        });
    }
    if features.util_random {
        items.push(quote! {
            pub(crate) fn __lion_random_int(min: i64, max: i64) -> i64 {
                use std::collections::hash_map::DefaultHasher;
                use std::hash::{Hash, Hasher};
                let mut hasher = DefaultHasher::new();
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .subsec_nanos()
                    .hash(&mut hasher);
                min + (hasher.finish() as i64).unsigned_abs() as i64 % (max - min + 1).max(1)
            }
        });
    }

    items
}
