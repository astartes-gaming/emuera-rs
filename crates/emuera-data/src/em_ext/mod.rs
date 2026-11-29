//! Runtime storage for EM+EE extension variables.

pub mod datatable;
pub mod map;
pub mod xml;
pub mod xpath;

pub use datatable::EmDataTable;
pub use map::EmMap;
pub use xml::EmXmlDoc;

use crate::constant::VarExtConfig;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Collections of extension variables keyed by script ID.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EmExtData {
    /// String maps.
    pub maps: HashMap<String, EmMap>,
    /// XML documents.
    pub xmls: HashMap<String, EmXmlDoc>,
    /// Typed data tables.
    pub data_tables: HashMap<String, EmDataTable>,
}

impl EmExtData {
    /// Retains global and static entries when resetting game data.
    pub fn remove_non_persistent_on_reset_data(&mut self, cfg: &VarExtConfig) {
        self.maps.retain(|id, _| cfg.is_persistent_map(id));
        self.xmls.retain(|id, _| cfg.is_persistent_xml(id));
        self.data_tables.retain(|id, _| cfg.is_persistent_dt(id));
    }

    /// Removes global and static entries when resetting global data.
    pub fn remove_global_and_static(&mut self, cfg: &VarExtConfig) {
        self.maps.retain(|id, _| !cfg.is_persistent_map(id));
        self.xmls.retain(|id, _| !cfg.is_persistent_xml(id));
        self.data_tables.retain(|id, _| !cfg.is_persistent_dt(id));
    }

    /// Clears slot data before loading a save.
    pub fn prepare_for_load_save(&mut self, cfg: &VarExtConfig) {
        self.maps
            .iter_mut()
            .filter(|(id, _)| cfg.is_save_map(id) && !cfg.is_persistent_map(id))
            .for_each(|(_, entry)| entry.clear());
        self.xmls.retain(|id, _| !(cfg.is_save_xml(id) && !cfg.is_persistent_xml(id)));
        self.data_tables
            .iter_mut()
            .filter(|(id, _)| cfg.is_save_dt(id) && !cfg.is_persistent_dt(id))
            .for_each(|(_, entry)| entry.clear_rows());
    }

    /// Clears global data before loading a global save.
    pub fn clear_global_before_load(&mut self, cfg: &VarExtConfig) {
        self.maps
            .iter_mut()
            .filter(|(id, _)| cfg.is_global_map(id))
            .for_each(|(_, entry)| entry.clear());
        self.xmls.retain(|id, _| !(cfg.is_global_xml(id)));
        self.data_tables
            .iter_mut()
            .filter(|(id, _)| cfg.is_global_dt(id))
            .for_each(|(_, entry)| entry.clear_rows());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ConstantData, GameBase, VariableData};
    use datatable::DtColumnType;
    use emuera_core::ReplaceConfig;

    #[test]
    fn extension_scopes_follow_data_reset_and_load_boundaries() {
        let constant = ConstantData {
            var_ext: VarExtConfig {
                global_maps: vec!["global".into()],
                save_maps: vec!["save".into()],
                static_maps: vec!["static".into()],
                global_xmls: vec!["global".into()],
                save_xmls: vec!["save".into()],
                static_xmls: vec!["static".into()],
                global_dts: vec!["global".into()],
                save_dts: vec!["save".into()],
                static_dts: vec!["static".into()],
            },
            ..ConstantData::new()
        };
        let replace = ReplaceConfig::default();
        let mut vars = VariableData::new(GameBase::default(), &constant, &replace);
        for id in ["global", "static", "save", "local"] {
            let mut map = EmMap::new();
            map.set("key".into(), "value".into());
            vars.em_ext.maps.insert(id.into(), map);
            vars.em_ext.xmls.insert(id.into(), EmXmlDoc::parse("<data />").unwrap());
            let mut table = EmDataTable::new(id);
            table.add_column("value", DtColumnType::Str).unwrap();
            table.add_row(&[]).unwrap();
            vars.em_ext.data_tables.insert(id.into(), table);
        }

        vars.em_ext.prepare_for_load_save(&constant.var_ext);
        assert!(vars.em_ext.maps["save"].is_empty());
        assert!(!vars.em_ext.xmls.contains_key("save"));
        assert_eq!(vars.em_ext.data_tables["save"].row_count(), 0);
        assert_eq!(vars.em_ext.data_tables["save"].columns().len(), 2);
        for id in ["global", "static", "local"] {
            assert_eq!(vars.em_ext.maps[id].len(), 1);
            assert!(vars.em_ext.xmls.contains_key(id));
            assert_eq!(vars.em_ext.data_tables[id].row_count(), 1);
        }

        vars.em_ext.clear_global_before_load(&constant.var_ext);
        assert!(vars.em_ext.maps["global"].is_empty());
        assert!(!vars.em_ext.xmls.contains_key("global"));
        assert_eq!(vars.em_ext.data_tables["global"].row_count(), 0);
        assert_eq!(vars.em_ext.data_tables["static"].row_count(), 1);

        vars.reset_data(&constant, &replace);
        for id in ["save", "local"] {
            assert!(!vars.em_ext.maps.contains_key(id));
            assert!(!vars.em_ext.xmls.contains_key(id));
            assert!(!vars.em_ext.data_tables.contains_key(id));
        }
        assert_eq!(vars.em_ext.maps.len(), 2);
        assert_eq!(vars.em_ext.xmls.len(), 1);
        assert_eq!(vars.em_ext.data_tables.len(), 2);

        vars.em_ext.maps.insert("local".into(), EmMap::new());
        vars.reset_global_with_ext(&constant);
        assert_eq!(vars.em_ext.maps.len(), 1);
        assert!(vars.em_ext.maps.contains_key("local"));
        assert!(vars.em_ext.xmls.is_empty());
        assert!(vars.em_ext.data_tables.is_empty());
    }
}
