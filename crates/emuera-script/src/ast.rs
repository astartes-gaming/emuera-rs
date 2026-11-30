use crate::methods::id::BuiltinMethodId;
use crate::value::ValueType;
use emuera_core::OperatorCode;
use emuera_data::VariableCode;
use serde::{Deserialize, Serialize};

/// Target storage descriptor for a variable reference.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VarTarget {
    Builtin(VariableCode),
    Local {
        code: VariableCode,
        sub_key: Option<String>,
    },
    UserGlobal(String),
    UserChara {
        name: String,
        slot: usize,
    },
    UserPrivate(String),
}

/// Variable reference expression (`VariableTerm` / `VariableNoArgTerm`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VariableRef {
    pub name: String,
    pub target: VarTarget,
    pub args: Vec<Expr>,
    pub is_no_arg: bool,
    pub value_type: ValueType,
    pub is_const: bool,
    pub is_calc: bool,
    pub is_chara: bool,
    pub is_ref: bool,
    /// Array dimensions excluding any character index (`0`, `1`, `2`, `3`).
    pub dimensions: u8,
}

impl VariableRef {
    pub fn var_code(&self) -> Option<VariableCode> {
        match self.target {
            VarTarget::Builtin(c) | VarTarget::Local { code: c, .. } => Some(c),
            VarTarget::UserGlobal(_) | VarTarget::UserChara { .. } | VarTarget::UserPrivate(_) => {
                None
            }
        }
    }

    pub fn is_mutable_int(&self) -> bool {
        self.value_type == ValueType::Int && !self.is_no_arg && !self.is_const && !self.is_calc
    }
}

/// Alignment for `{expr, width, LEFT|RIGHT}` and `%str, width, LEFT|RIGHT%`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Align {
    Left,
    Right,
}

/// Built-in triple-symbol shorthands inside `StrForm` (`***`, `+++`, `===`, `///`, `$$$`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TripleSymbolKind {
    NameTarget,     // ***
    CallnameMaster, // +++
    CallnamePlayer, // ===
    NameAssi,       // ///
    CallnameTarget, // $$$
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum StrFormPart {
    IntExpr {
        expr: Box<Expr>,
        width: Option<Box<Expr>>,
        align: Align,
    },
    StrExpr {
        expr: Box<Expr>,
        width: Option<Box<Expr>>,
        align: Align,
    },
    Ternary {
        cond: Box<Expr>,
        left: StrFormExpr,
        right: StrFormExpr,
    },
    TripleSymbol(TripleSymbolKind),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StrFormExpr {
    pub literals: Vec<String>,
    pub parts: Vec<StrFormPart>,
}

impl StrFormExpr {
    pub fn is_const(&self) -> bool {
        self.parts.is_empty() && self.literals.len() == 1
    }

    pub fn as_const_str(&self) -> Option<&str> {
        if self.is_const() {
            Some(self.literals[0].as_str())
        } else {
            None
        }
    }
}

/// Expression AST node (`IOperandTerm`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Expr {
    Int(i64),
    Str(String),
    Null,
    Var(Box<VariableRef>),
    VarStrArg {
        parent_code: VariableCode,
        arg_index: i32,
        str_expr: Box<Expr>,
    },
    ErdStrArg {
        var_name: String,
        dim: u8,
        str_expr: Box<Expr>,
    },
    Unary {
        op: OperatorCode,
        operand: Box<Expr>,
        ty: ValueType,
    },
    UnaryAfter {
        op: OperatorCode,
        operand: Box<Expr>,
    },
    Binary {
        op: OperatorCode,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
        ty: ValueType,
    },
    Ternary {
        cond: Box<Expr>,
        then_expr: Box<Expr>,
        else_expr: Box<Expr>,
        ty: ValueType,
    },
    StrForm(StrFormExpr),
    BuiltinCall {
        id: BuiltinMethodId,
        name: String,
        args: Vec<Option<Expr>>,
        return_type: ValueType,
    },
    UserCall {
        name: String,
        args: Vec<Option<Expr>>,
        return_type: ValueType,
    },
}

impl Expr {
    pub fn value_type(&self) -> ValueType {
        match self {
            Self::Int(_)
            | Self::Null
            | Self::VarStrArg { .. }
            | Self::ErdStrArg { .. }
            | Self::UnaryAfter { .. } => ValueType::Int,
            Self::Str(_) | Self::StrForm(_) => ValueType::Str,
            Self::Var(v) => v.value_type,
            Self::Unary { ty, .. } | Self::Binary { ty, .. } | Self::Ternary { ty, .. } => *ty,
            Self::BuiltinCall { return_type, .. } | Self::UserCall { return_type, .. } => {
                *return_type
            }
        }
    }

    pub fn is_const_literal(&self) -> bool {
        matches!(self, Self::Int(_) | Self::Str(_))
    }

    pub fn as_const_int(&self) -> Option<i64> {
        match self {
            Self::Int(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_const_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }
}

/// `CASE` selector branch (`CaseExpression`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CaseExpr {
    Normal(Expr),
    To { left: Expr, right: Expr },
    Is { op: OperatorCode, rhs: Expr },
}

impl CaseExpr {
    pub fn value_type(&self) -> ValueType {
        match self {
            Self::Normal(e) => e.value_type(),
            Self::To { left, .. } => left.value_type(),
            Self::Is { rhs, .. } => rhs.value_type(),
        }
    }
}
