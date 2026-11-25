use crate::config::UseLanguage;
use crate::encoding::decode_era_bytes;
use crate::error::EmueraError;
use crate::stream::split_era_lines;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

/// `_Rename.csv` replacement dictionary (`[[KEY]]` -> `VALUE`).
/// Preserves the exact insertion order & escaping semantics of `ParserMediator.LoadEraExRenameFile`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RenameMap {
    entries: Vec<(String, String)>,
    lookup: HashMap<String, String>,
}

impl RenameMap {
    pub fn load_from_file(path: &Path, lang: UseLanguage) -> Result<Self, EmueraError> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let bytes = std::fs::read(path)?;
        let text = decode_era_bytes(&bytes, lang);
        Ok(Self::from_str(&text))
    }

    pub fn from_text(text: &str) -> Self {
        Self::from_str(text)
    }

    fn from_str(text: &str) -> Self {
        let mut map = Self::default();
        for line in split_era_lines(text) {
            if line.is_empty() || line.starts_with(';') {
                continue;
            }
            // Split on `\,` (escaped commas) first, just like `Regex(@"\\,")` in ParserMediator.cs.
            let mut base_tokens: Vec<&str> = line.split("\\,").collect();
            let last_part = match base_tokens.last() {
                Some(s) if s.contains(',') => *s,
                _ => continue,
            };
            let mut last_split = last_part.split(',');
            let before_comma = last_split.next().unwrap_or("");
            let after_comma = last_split.next().unwrap_or("");
            if let Some(slot) = base_tokens.last_mut() {
                *slot = before_comma;
            }
            let value = base_tokens.join(",").trim().to_string();
            let key = format!("[[{}]]", after_comma.trim());
            map.insert(key, value);
        }
        map
    }

    pub fn insert(&mut self, key: String, value: String) {
        if let Some(existing) = self.entries.iter_mut().find(|(k, _)| k == &key) {
            existing.1 = value.clone();
        } else {
            self.entries.push((key.clone(), value.clone()));
        }
        self.lookup.insert(key, value);
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.lookup.get(key).map(|s| s.as_str())
    }

    pub fn apply(&self, line: &str) -> String {
        if self.entries.is_empty() || !line.contains("[[") || !line.contains("]]") {
            return line.to_string();
        }
        let mut out = line.to_string();
        for (key, value) in &self.entries {
            if out.contains(key.as_str()) {
                out = out.replace(key.as_str(), value.as_str());
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_apply_rename_with_escaped_commas() {
        let text = "; comment\n100,TARGET_ID\nA\\,B,COMPLEX\n";
        let map = RenameMap::from_text(text);
        assert_eq!(map.get("[[TARGET_ID]]"), Some("100"));
        assert_eq!(map.get("[[COMPLEX]]"), Some("A,B"));
        assert_eq!(
            map.apply("PRINTFORML [[TARGET_ID]] [[COMPLEX]]"),
            "PRINTFORML 100 A,B"
        );
    }
}
