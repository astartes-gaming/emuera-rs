use crate::ident::IdentifierDictionary;
pub use crate::methods::id::ValueType;
use emuera_core::{Config, DiagnosticSink, EmueraError, ReplaceConfig, ScriptPosition, Sfmt19937};
use emuera_data::{ConstantData, VariableData};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::Path;

/// Runtime scalar value in Emuera expressions (`Int64` or `string`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Value {
    Int(i64),
    Str(String),
}

impl Value {
    pub fn value_type(&self) -> ValueType {
        match self {
            Self::Int(_) => ValueType::Int,
            Self::Str(_) => ValueType::Str,
        }
    }

    pub fn as_int(&self) -> Result<i64, EmueraError> {
        match self {
            Self::Int(v) => Ok(*v),
            Self::Str(_) => Err(EmueraError::code("文字列式を整数として使用することはできません")),
        }
    }

    pub fn as_str(&self) -> Result<&str, EmueraError> {
        match self {
            Self::Str(s) => Ok(s.as_str()),
            Self::Int(_) => Err(EmueraError::code("数値式を文字列として使用することはできません")),
        }
    }

    pub fn into_str(self) -> Result<String, EmueraError> {
        match self {
            Self::Str(s) => Ok(s),
            Self::Int(_) => Err(EmueraError::code("数値式を文字列として使用することはできません")),
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Int(v) => write!(f, "{v}"),
            Self::Str(s) => write!(f, "{s}"),
        }
    }
}

/// Decouples expression evaluation from the Phase 4-7 console/GUI subsystems.
pub trait ConsoleQuery {
    fn line_count(&self) -> i64 {
        0
    }
    fn is_timeout(&self) -> i64 {
        0
    }
    fn window_title(&self) -> Option<&str> {
        None
    }
    fn set_window_title(&mut self, _title: &str) {}
    fn draw_line_str(&self) -> Option<&str> {
        None
    }
    fn get_st_bar(&self, pattern: &str, config: &Config) -> String {
        if pattern.is_empty() {
            return String::new();
        }
        let target_cols = (config.window_x / config.font_size.max(1)).max(1) as usize;
        let pat_cols = emuera_core::strlen_lang(pattern, config.use_language).max(1);
        let repeat = (target_cols / pat_cols).max(1);
        pattern.repeat(repeat)
    }
    fn color(&self, config: &Config) -> i64 {
        config.fore_color.to_packed_i64()
    }
    fn def_color(&self, config: &Config) -> i64 {
        config.fore_color.to_packed_i64()
    }
    fn bg_color(&self, config: &Config) -> i64 {
        config.back_color.to_packed_i64()
    }
    fn def_bg_color(&self, config: &Config) -> i64 {
        config.back_color.to_packed_i64()
    }
    fn focus_color(&self, config: &Config) -> i64 {
        config.focus_color.to_packed_i64()
    }
    fn font(&self, config: &Config) -> String {
        config.font_name.clone()
    }
    fn chk_font(&self, _name: &str) -> i64 {
        0
    }
    fn font_style(&self) -> i64 {
        0
    }
    fn current_align(&self) -> &'static str {
        "LEFT"
    }
    fn current_redraw(&self) -> i64 {
        1
    }
    fn line_is_empty(&self) -> bool {
        true
    }
    fn is_skip(&self) -> bool {
        false
    }
    fn messkip(&self) -> bool {
        false
    }
    fn mouse_skip(&self) -> bool {
        false
    }
    fn client_width(&self, config: &Config) -> i64 {
        config.window_x as i64
    }
    fn client_height(&self, config: &Config) -> i64 {
        config.window_y as i64
    }
    fn mouse_x(&self) -> i64 {
        0
    }
    fn mouse_y(&self) -> i64 {
        0
    }
    fn is_active(&self) -> bool {
        false
    }
    fn html_get_printed_str(&self, _line_no: i64) -> Result<String, EmueraError> {
        Ok(String::new())
    }
    fn html_pop_printing_str(&mut self) -> Result<String, EmueraError> {
        Ok(String::new())
    }
    fn current_file(&self) -> &str {
        ""
    }
    fn current_function(&self) -> &str {
        ""
    }
    fn current_line(&self) -> i64 {
        -1
    }
}

/// Default headless `ConsoleQuery` used during `.ERH` loading, unit tests, and `emuera-cli eval`.
#[derive(Debug, Default)]
pub struct HeadlessConsoleQuery {
    pub window_title_override: Option<String>,
}

impl ConsoleQuery for HeadlessConsoleQuery {
    fn window_title(&self) -> Option<&str> {
        self.window_title_override.as_deref()
    }

    fn set_window_title(&mut self, title: &str) {
        self.window_title_override = Some(title.to_string());
    }
}

/// Bridge trait for Phase 3/4 `#FUNCTION`/`#FUNCTIONS` calls and function-scoped private `#DIM` vars.
pub trait UserMethodInvoker {
    fn call_user_method(
        &mut self,
        name: &str,
        args: &[Option<Value>],
    ) -> Result<Value, EmueraError>;

    fn get_private_var(&self, name: &str, indices: &[i64]) -> Result<Value, EmueraError>;

    fn set_private_var(
        &mut self,
        name: &str,
        indices: &[i64],
        value: Value,
    ) -> Result<(), EmueraError>;

    fn plus_private_var(
        &mut self,
        name: &str,
        indices: &[i64],
        delta: i64,
    ) -> Result<i64, EmueraError>;

    fn private_var_lengths(&self, name: &str) -> Result<Vec<usize>, EmueraError>;
}

/// Non-global execution & constant-folding context replacing `ExpressionMediator` + `GlobalStatic`.
pub struct EvalContext<'a> {
    pub config: &'a Config,
    pub replace: &'a ReplaceConfig,
    pub constant: &'a ConstantData,
    pub vars: &'a mut VariableData,
    pub rng: &'a mut Sfmt19937,
    pub idents: &'a IdentifierDictionary,
    pub diag: &'a mut DiagnosticSink,
    pub console: &'a mut dyn ConsoleQuery,
    pub user_methods: Option<&'a mut dyn UserMethodInvoker>,
    pub current_function_key: Option<String>,
    pub private_var_defs: Option<&'a std::collections::HashMap<String, emuera_data::UserDefinedVarDef>>,
    pub game_dir: Option<&'a Path>,
    pub position: Option<ScriptPosition>,
}
