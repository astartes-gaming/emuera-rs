use super::xml::{EmXmlDoc, XmlError, escape_xml_text};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

/// A string map whose entries retain insertion order.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmMap {
    entries: IndexMap<String, String>,
}

impl EmMap {
    /// Creates an empty map.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the value associated with an exact key.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries.get(key).map(String::as_str)
    }

    /// Checks whether an exact key exists.
    pub fn has(&self, key: &str) -> bool {
        self.entries.contains_key(key)
    }

    /// Inserts or updates a value, retaining the position of existing keys.
    pub fn set(&mut self, key: String, value: String) {
        self.entries.insert(key, value);
    }

    /// Removes a key while retaining the order of the remaining entries.
    pub fn remove(&mut self, key: &str) -> bool {
        self.entries.shift_remove(key).is_some()
    }

    /// Returns the number of entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Checks whether the map contains any entries.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Removes all entries.
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Returns the keys in insertion order.
    pub fn keys(&self) -> Vec<String> {
        self.entries.keys().cloned().collect()
    }

    /// Iterates over keys and values in insertion order.
    pub fn entries(&self) -> impl Iterator<Item = (&str, &str)> {
        self.entries
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str()))
    }

    /// Writes keys as XML text and inserts values verbatim as XML fragments.
    pub fn to_xml(&self) -> String {
        let mut xml = String::from("<map>");
        for (key, value) in self.entries() {
            xml.push_str("<p><k>");
            xml.push_str(&escape_xml_text(key));
            xml.push_str("</k><v>");
            xml.push_str(value);
            xml.push_str("</v></p>");
        }
        xml.push_str("</map>");
        xml
    }

    /// Reads keys as XML text and values as the inner XML of each value element.
    pub fn from_xml(xml: &str) -> Result<Self, XmlError> {
        let doc = EmXmlDoc::parse(xml)?;
        let mut map = Self::new();
        for pair in doc.select("/map/p")? {
            let key = doc.select_from("./k", pair)?.into_iter().next();
            let value = doc.select_from("./v", pair)?.into_iter().next();
            if let (Some(key), Some(value)) = (key, value) {
                map.set(doc.inner_text(key), doc.inner_xml(value));
            }
        }
        Ok(map)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn updates_and_removals_preserve_order() {
        let mut map = EmMap::new();
        assert!(map.is_empty());
        map.set("b".into(), "first".into());
        map.set("A".into(), "second".into());
        map.set("c".into(), "third".into());
        map.set("b".into(), "updated".into());
        assert_eq!(map.get("b"), Some("updated"));
        assert!(!map.has("a"));
        assert!(!map.remove("missing"));
        assert!(map.remove("A"));
        assert_eq!(map.len(), 2);
        assert_eq!(map.keys(), ["b", "c"]);
        assert_eq!(
            map.entries().collect::<Vec<_>>(),
            [("b", "updated"), ("c", "third")]
        );
        map.clear();
        assert_eq!(map.to_xml(), "<map></map>");
    }

    #[test]
    fn xml_preserves_markup_values_and_escapes_keys() {
        let mut map = EmMap::new();
        map.set("a&<>".into(), "text &amp; <tag />".into());
        map.set("empty".into(), String::new());
        let xml = map.to_xml();
        assert_eq!(
            xml,
            "<map><p><k>a&amp;&lt;&gt;</k><v>text &amp; <tag /></v></p><p><k>empty</k><v></v></p></map>"
        );
        assert_eq!(EmMap::from_xml(&xml).unwrap(), map);
        assert!(EmMap::from_xml("<map><p></map>").is_err());
    }
}
