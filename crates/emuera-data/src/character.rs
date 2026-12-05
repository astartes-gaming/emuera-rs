use crate::constant::{CharacterTemplate, ConstantData};
use crate::var_code::{
    COUNT_CHARACTER_INTEGER, COUNT_CHARACTER_INTEGER_ARRAY, COUNT_CHARACTER_INTEGER_ARRAY_2D,
    COUNT_CHARACTER_STRING, COUNT_CHARACTER_STRING_ARRAY, COUNT_CHARACTER_STRING_ARRAY_2D,
    VariableCode,
};
use crate::variable::{Array2D, UserDefinedVarDef};
use emuera_core::ReplaceConfig;
use serde::{Deserialize, Serialize};

/// User-defined character variable storage (`#DIM CHARADATA`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum UserDefCharaArray {
    Int1D(Vec<i64>),
    Int2D(Array2D<i64>),
    Str1D(Vec<Option<String>>),
    Str2D(Array2D<Option<String>>),
}

impl UserDefCharaArray {
    pub fn from_def(def: &UserDefinedVarDef) -> Self {
        match (def.is_str, def.lengths.as_slice()) {
            (false, [d0]) => Self::Int1D(vec![0; *d0]),
            (false, [d0, d1]) => Self::Int2D(Array2D::new(*d0, *d1, 0)),
            (true, [d0]) => Self::Str1D(vec![None; *d0]),
            (true, [d0, d1]) => Self::Str2D(Array2D::new(*d0, *d1, None)),
            _ => Self::Int1D(Vec::new()),
        }
    }
}

/// Runtime character instance (`CharacterData.cs`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CharacterData {
    pub data_integer: [i64; COUNT_CHARACTER_INTEGER],
    pub data_string: [Option<String>; COUNT_CHARACTER_STRING],
    pub data_integer_array: Vec<Vec<i64>>,
    pub data_string_array: Vec<Vec<Option<String>>>,
    pub data_integer_array_2d: Vec<Array2D<i64>>,
    pub data_string_array_2d: Vec<Array2D<Option<String>>>,
    pub user_def_vars: Vec<UserDefCharaArray>,
}

impl CharacterData {
    pub fn empty(constant: &ConstantData, user_def_chara_defs: &[UserDefinedVarDef]) -> Self {
        let mut data_integer_array = Vec::with_capacity(COUNT_CHARACTER_INTEGER_ARRAY);
        for &len in &constant.character_int_array_length {
            data_integer_array.push(vec![0i64; len]);
        }
        let mut data_string_array = Vec::with_capacity(COUNT_CHARACTER_STRING_ARRAY);
        for &len in &constant.character_str_array_length {
            data_string_array.push(vec![None; len]);
        }
        let mut data_integer_array_2d = Vec::with_capacity(COUNT_CHARACTER_INTEGER_ARRAY_2D);
        for &(d0, d1) in &constant.character_int_array_2d_length {
            data_integer_array_2d.push(Array2D::new(d0, d1, 0));
        }
        let mut data_string_array_2d = Vec::with_capacity(COUNT_CHARACTER_STRING_ARRAY_2D);
        for &(d0, d1) in &constant.character_str_array_2d_length {
            data_string_array_2d.push(Array2D::new(d0, d1, None));
        }
        let user_def_vars = user_def_chara_defs
            .iter()
            .filter(|d| d.chara_data)
            .map(UserDefCharaArray::from_def)
            .collect();

        Self {
            data_integer: [0; COUNT_CHARACTER_INTEGER],
            data_string: Default::default(),
            data_integer_array,
            data_string_array,
            data_integer_array_2d,
            data_string_array_2d,
            user_def_vars,
        }
    }

    pub fn from_template(
        tmpl: &CharacterTemplate,
        constant: &ConstantData,
        replace: &ReplaceConfig,
        user_def_chara_defs: &[UserDefinedVarDef],
    ) -> Self {
        let mut ch = Self::empty(constant, user_def_chara_defs);
        ch.data_integer[VariableCode::NO.slot_index()] = tmpl.no;
        ch.data_string[VariableCode::NAME.slot_index()] = tmpl.name.as_deref().map(str::to_owned);
        ch.data_string[VariableCode::CALLNAME.slot_index()] = tmpl.callname.as_deref().map(str::to_owned);
        ch.data_string[VariableCode::NICKNAME.slot_index()] = tmpl.nickname.as_deref().map(str::to_owned);
        ch.data_string[VariableCode::MASTERNAME.slot_index()] = tmpl.mastername.as_deref().map(str::to_owned);

        for (k, &v) in tmpl.maxbase.iter() {
            if let Some(slot) = ch.data_integer_array[VariableCode::MAXBASE.slot_index()].get_mut(k) {
                *slot = v;
            }
            if let Some(slot) = ch.data_integer_array[VariableCode::BASE.slot_index()].get_mut(k) {
                *slot = v;
            }
        }
        for (k, &v) in tmpl.mark.iter() {
            if let Some(slot) = ch.data_integer_array[VariableCode::MARK.slot_index()].get_mut(k) {
                *slot = v;
            }
        }
        for (k, &v) in tmpl.exp.iter() {
            if let Some(slot) = ch.data_integer_array[VariableCode::EXP.slot_index()].get_mut(k) {
                *slot = v;
            }
        }
        for (k, &v) in tmpl.abl.iter() {
            if let Some(slot) = ch.data_integer_array[VariableCode::ABL.slot_index()].get_mut(k) {
                *slot = v;
            }
        }
        for (k, &v) in tmpl.talent.iter() {
            if let Some(slot) = ch.data_integer_array[VariableCode::TALENT.slot_index()].get_mut(k) {
                *slot = v;
            }
        }

        let rel_arr = &mut ch.data_integer_array[VariableCode::RELATION.slot_index()];
        rel_arr.fill(replace.relation_def);
        for (k, &v) in tmpl.relation.iter() {
            if let Some(slot) = rel_arr.get_mut(k) {
                *slot = v;
            }
        }

        for (k, &v) in tmpl.cflag.iter() {
            if let Some(slot) = ch.data_integer_array[VariableCode::CFLAG.slot_index()].get_mut(k) {
                *slot = v;
            }
        }
        for (k, &v) in tmpl.equip.iter() {
            if let Some(slot) = ch.data_integer_array[VariableCode::EQUIP.slot_index()].get_mut(k) {
                *slot = v;
            }
        }
        for (k, &v) in tmpl.juel.iter() {
            if let Some(slot) = ch.data_integer_array[VariableCode::JUEL.slot_index()].get_mut(k) {
                *slot = v;
            }
        }
        for (k, v) in tmpl.cstr.iter() {
            if let Some(slot) = ch.data_string_array[VariableCode::CSTR.slot_index()].get_mut(k) {
                *slot = Some(v.as_ref().to_owned());
            }
        }
        ch
    }

    /// Deep copy including user-defined character variables (`private mod v8` fix).
    pub fn deep_clone(&self) -> Self {
        self.clone()
    }

    pub fn no(&self) -> i64 {
        self.data_integer[VariableCode::NO.slot_index()]
    }

    pub fn name(&self) -> &str {
        self.data_string[VariableCode::NAME.slot_index()]
            .as_deref()
            .unwrap_or("")
    }

    pub fn callname(&self) -> &str {
        self.data_string[VariableCode::CALLNAME.slot_index()]
            .as_deref()
            .unwrap_or("")
    }
}
