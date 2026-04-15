#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedRustFile {
    pub relative_path: String,
    pub source: String,
}

#[derive(Debug, Clone)]
pub struct EmitOutput {
    pub crate_files: Vec<GeneratedRustFile>,
    pub crate_root: String,
    pub needs_lion_runtime: bool,
    pub needs_ureq: bool,
    pub needs_serde_json: bool,
    pub needs_rusqlite: bool,
}

impl EmitOutput {
    pub fn needs_cargo(&self) -> bool {
        self.needs_lion_runtime || self.needs_ureq || self.needs_serde_json || self.needs_rusqlite
    }

    pub fn file(&self, path: &str) -> Option<&str> {
        self.crate_files
            .iter()
            .find(|file| file.relative_path == path)
            .map(|file| file.source.as_str())
    }
}
