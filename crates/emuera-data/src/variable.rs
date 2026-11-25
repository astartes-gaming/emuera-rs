use crate::character::CharacterData;
use crate::constant::{ConstantData, CsvNameTable};
use crate::game_base::GameBase;
use crate::var_code::{
    COUNT_INTEGER, COUNT_INTEGER_ARRAY, COUNT_INTEGER_ARRAY_2D, COUNT_INTEGER_ARRAY_3D,
    COUNT_STRING, COUNT_STRING_ARRAY, COUNT_STRING_ARRAY_2D, COUNT_STRING_ARRAY_3D, VariableCode,
};
use emuera_core::{EmueraError, ReplaceConfig};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Array2D<T> {
    pub d0: usize,
    pub d1: usize,
    pub data: Vec<T>,
}

impl<T: Clone> Array2D<T> {
    pub fn new(d0: usize, d1: usize, default_val: T) -> Self {
        Self {
            d0,
            d1,
            data: vec![default_val; d0.saturating_mul(d1)],
        }
    }

    pub fn get(&self, x: usize, y: usize) -> Option<&T> {
        if x < self.d0 && y < self.d1 {
            Some(&self.data[x * self.d1 + y])
        } else {
            None
        }
    }

    pub fn get_mut(&mut self, x: usize, y: usize) -> Option<&mut T> {
        if x < self.d0 && y < self.d1 {
            Some(&mut self.data[x * self.d1 + y])
        } else {
            None
        }
    }

    pub fn fill(&mut self, val: T) {
        self.data.fill(val);
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Array3D<T> {
    pub d0: usize,
    pub d1: usize,
    pub d2: usize,
    pub data: Vec<T>,
}

impl<T: Clone> Array3D<T> {
    pub fn new(d0: usize, d1: usize, d2: usize, default_val: T) -> Self {
        Self {
            d0,
            d1,
            d2,
            data: vec![default_val; d0.saturating_mul(d1).saturating_mul(d2)],
        }
    }

    pub fn get(&self, x: usize, y: usize, z: usize) -> Option<&T> {
        if x < self.d0 && y < self.d1 && z < self.d2 {
            Some(&self.data[(x * self.d1 + y) * self.d2 + z])
        } else {
            None
        }
    }

    pub fn get_mut(&mut self, x: usize, y: usize, z: usize) -> Option<&mut T> {
        if x < self.d0 && y < self.d1 && z < self.d2 {
            Some(&mut self.data[(x * self.d1 + y) * self.d2 + z])
        } else {
            None
        }
    }

    pub fn fill(&mut self, val: T) {
        self.data.fill(val);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UserDefScope {
    Global,
    Static,
    PrivateDynamic,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserDefinedVarDef {
    pub name: String,
    pub is_str: bool,
    pub is_savedata: bool,
    pub is_global: bool,
    pub is_const: bool,
    pub is_ref: bool,
    pub chara_data: bool,
    pub scope: UserDefScope,
    pub lengths: Vec<usize>,
    pub default_int: Vec<i64>,
    pub default_str: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum UserDefinedVarStorage {
    Int1D(Vec<i64>),
    Int2D(Array2D<i64>),
    Int3D(Array3D<i64>),
    Str1D(Vec<Option<String>>),
    Str2D(Array2D<Option<String>>),
    Str3D(Array3D<Option<String>>),
}

impl UserDefinedVarStorage {
    pub fn from_def(def: &UserDefinedVarDef) -> Self {
        match (def.is_str, def.lengths.as_slice()) {
            (false, [d0]) => {
                let mut v = vec![0i64; *d0];
                for (dst, src) in v.iter_mut().zip(&def.default_int) {
                    *dst = *src;
                }
                Self::Int1D(v)
            }
            (false, [d0, d1]) => Self::Int2D(Array2D::new(*d0, *d1, 0)),
            (false, [d0, d1, d2]) => Self::Int3D(Array3D::new(*d0, *d1, *d2, 0)),
            (true, [d0]) => {
                let mut v = vec![None; *d0];
                for (dst, src) in v.iter_mut().zip(&def.default_str) {
                    *dst = Some(src.clone());
                }
                Self::Str1D(v)
            }
            (true, [d0, d1]) => Self::Str2D(Array2D::new(*d0, *d1, None)),
            (true, [d0, d1, d2]) => Self::Str3D(Array3D::new(*d0, *d1, *d2, None)),
            _ => Self::Int1D(Vec::new()),
        }
    }
}

/// Complete game variable state (`VariableData.cs`) without global static references.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VariableData {
    pub game_base: GameBase,
    pub data_integer: Vec<i64>,
    pub data_string: Vec<Option<String>>,
    pub data_integer_array: Vec<Vec<i64>>,
    pub data_string_array: Vec<Vec<Option<String>>>,
    pub data_integer_array_2d: Vec<Array2D<i64>>,
    pub data_string_array_2d: Vec<Array2D<Option<String>>>,
    pub data_integer_array_3d: Vec<Array3D<i64>>,
    pub data_string_array_3d: Vec<Array3D<Option<String>>>,

    /// Function-scoped `LOCAL` / `LOCALS` / `ARG` / `ARGS` storage keyed by `(VariableCode, function_sub_key)`.
    pub local_ints: HashMap<(VariableCode, String), Vec<i64>>,
    pub local_strs: HashMap<(VariableCode, String), Vec<Option<String>>>,

    pub user_def_defs: Vec<UserDefinedVarDef>,
    pub user_def_storage: HashMap<String, UserDefinedVarStorage>,
    pub user_def_chara_defs: Vec<UserDefinedVarDef>,

    pub characters: Vec<CharacterData>,
    pub last_load_version: i64,
    pub last_load_no: i64,
    pub last_load_text: String,
}

impl VariableData {
    pub fn new(game_base: GameBase, constant: &ConstantData, replace: &ReplaceConfig) -> Self {
        let data_integer = vec![0i64; COUNT_INTEGER];
        let data_string = vec![None; COUNT_STRING];

        let mut data_integer_array = Vec::with_capacity(COUNT_INTEGER_ARRAY);
        for &len in &constant.variable_int_array_length {
            data_integer_array.push(vec![0i64; len]);
        }
        let mut data_string_array = Vec::with_capacity(COUNT_STRING_ARRAY);
        for &len in &constant.variable_str_array_length {
            data_string_array.push(vec![None; len]);
        }

        let mut data_integer_array_2d = Vec::with_capacity(COUNT_INTEGER_ARRAY_2D);
        for &(d0, d1) in &constant.variable_int_array_2d_length {
            data_integer_array_2d.push(Array2D::new(d0, d1, 0));
        }
        let mut data_string_array_2d = Vec::with_capacity(COUNT_STRING_ARRAY_2D);
        for &(d0, d1) in &constant.variable_str_array_2d_length {
            data_string_array_2d.push(Array2D::new(d0, d1, None));
        }

        let mut data_integer_array_3d = Vec::with_capacity(COUNT_INTEGER_ARRAY_3D);
        for &(d0, d1, d2) in &constant.variable_int_array_3d_length {
            data_integer_array_3d.push(Array3D::new(d0, d1, d2, 0));
        }
        let mut data_string_array_3d = Vec::with_capacity(COUNT_STRING_ARRAY_3D);
        for &(d0, d1, d2) in &constant.variable_str_array_3d_length {
            data_string_array_3d.push(Array3D::new(d0, d1, d2, None));
        }

        let mut data = Self {
            game_base,
            data_integer,
            data_string,
            data_integer_array,
            data_string_array,
            data_integer_array_2d,
            data_string_array_2d,
            data_integer_array_3d,
            data_string_array_3d,
            local_ints: HashMap::new(),
            local_strs: HashMap::new(),
            user_def_defs: Vec::new(),
            user_def_storage: HashMap::new(),
            user_def_chara_defs: Vec::new(),
            characters: Vec::new(),
            last_load_version: -1,
            last_load_no: -1,
            last_load_text: String::new(),
        };
        data.reset_to_default(constant, replace);
        data
    }

    /// Mirrors `VariableData.SetDefaultValue`: resets everything except `GLOBAL`/`GLOBALS`/locals.
    pub fn reset_to_default(&mut self, constant: &ConstantData, replace: &ReplaceConfig) {
        self.data_integer.fill(0);
        let global_slot = VariableCode::GLOBAL.slot_index();
        let itemprice_slot = VariableCode::ITEMPRICE.slot_index();
        for (i, arr) in self.data_integer_array.iter_mut().enumerate() {
            if i == global_slot {
                continue;
            }
            if i == itemprice_slot {
                let n = arr.len().min(constant.item_price.len());
                arr[..n].copy_from_slice(&constant.item_price[..n]);
            } else {
                arr.fill(0);
            }
        }

        self.data_string.fill(None);
        let globals_slot = VariableCode::GLOBALS.slot_index();
        let str_slot = VariableCode::STR.slot_index();
        let str_csv = constant.csv_name_list(CsvNameTable::Str);
        for (i, arr) in self.data_string_array.iter_mut().enumerate() {
            if i == globals_slot {
                continue;
            }
            if i == str_slot {
                let n = arr.len().min(str_csv.len());
                arr[..n].clone_from_slice(&str_csv[..n]);
            } else {
                arr.fill(None);
            }
        }

        for arr2d in &mut self.data_integer_array_2d {
            arr2d.fill(0);
        }
        for arr2d in &mut self.data_string_array_2d {
            arr2d.fill(None);
        }
        for arr3d in &mut self.data_integer_array_3d {
            arr3d.fill(0);
        }
        for arr3d in &mut self.data_string_array_3d {
            arr3d.fill(None);
        }

        let palamlv = &mut self.data_integer_array[VariableCode::PALAMLV.slot_index()];
        let n_palam = palamlv.len().min(replace.palam_lv_def.len());
        palamlv[..n_palam].copy_from_slice(&replace.palam_lv_def[..n_palam]);

        let explv = &mut self.data_integer_array[VariableCode::EXPLV.slot_index()];
        let n_exp = explv.len().min(replace.exp_lv_def.len());
        explv[..n_exp].copy_from_slice(&replace.exp_lv_def[..n_exp]);

        if let Some(slot) = self.data_integer_array[VariableCode::ASSI.slot_index()].first_mut() {
            *slot = -1;
        }
        if let Some(slot) = self.data_integer_array[VariableCode::TARGET.slot_index()].first_mut() {
            *slot = 1;
        }
        if let Some(slot) = self.data_integer_array[VariableCode::PBAND.slot_index()].first_mut() {
            *slot = replace.pband_def;
        }
        if let Some(slot) = self.data_integer_array[VariableCode::EJAC.slot_index()].first_mut() {
            *slot = 10000;
        }

        self.last_load_version = -1;
        self.last_load_no = -1;
        self.last_load_text.clear();
    }

    pub fn reset_global(&mut self) {
        self.data_integer_array[VariableCode::GLOBAL.slot_index()].fill(0);
        self.data_string_array[VariableCode::GLOBALS.slot_index()].fill(None);
        for def in &self.user_def_defs {
            if def.is_global {
                self.user_def_storage
                    .insert(def.name.clone(), UserDefinedVarStorage::from_def(def));
            }
        }
    }

    pub fn reset_local(&mut self) {
        for v in self.local_ints.values_mut() {
            v.fill(0);
        }
        for v in self.local_strs.values_mut() {
            v.fill(None);
        }
        for def in &self.user_def_defs {
            if def.scope == UserDefScope::Static {
                self.user_def_storage
                    .insert(def.name.clone(), UserDefinedVarStorage::from_def(def));
            }
        }
    }

    pub fn clear_local(&mut self) {
        self.local_ints.clear();
        self.local_strs.clear();
    }

    pub fn add_character_from_template(
        &mut self,
        no: i64,
        constant: &ConstantData,
        replace: &ReplaceConfig,
    ) -> Result<usize, EmueraError> {
        let tmpl = constant.get_character_template(no).ok_or_else(|| {
            EmueraError::code(format!("定義されていないキャラ番号{no}が参照されました"))
        })?;
        let chara = CharacterData::from_template(
            tmpl,
            constant,
            replace,
            &self.user_def_chara_defs,
        );
        self.characters.push(chara);
        Ok(self.characters.len() - 1)
    }

    pub fn int_1d(&self, code: VariableCode) -> &[i64] {
        &self.data_integer_array[code.slot_index()]
    }

    pub fn int_1d_mut(&mut self, code: VariableCode) -> &mut [i64] {
        &mut self.data_integer_array[code.slot_index()]
    }

    pub fn str_1d(&self, code: VariableCode) -> &[Option<String>] {
        &self.data_string_array[code.slot_index()]
    }

    pub fn str_1d_mut(&mut self, code: VariableCode) -> &mut [Option<String>] {
        &mut self.data_string_array[code.slot_index()]
    }
}
