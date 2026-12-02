use crate::ast::{Align, CaseExpr, Expr, StrFormExpr, VariableRef};
use crate::ident::UserMethodSignature;
use crate::value::{Value, ValueType};
use emuera_core::{Config, EmueraError, OperatorCode};
use serde::{Deserialize, Serialize};

/// Sort order for `ARRAYSORT` / `SORTCHARA`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SortOrder {
    Ascending,
    Descending,
}

/// Text alignment for `ALIGNMENT` (`LEFT` / `CENTER` / `RIGHT`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TextAlignment {
    Left,
    Center,
    Right,
}

/// Formal parameter specification parsed from `@FUNC(...)` or `@FUNC[...]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FunctionParam {
    pub var: VariableRef,
    pub default_val: Option<Value>,
    pub is_ref: bool,
    pub ref_dims: u8,
    pub ref_is_chara: bool,
}

impl FunctionParam {
    pub fn value_type(&self) -> ValueType {
        self.var.value_type
    }

    pub fn has_default(&self) -> bool {
        self.default_val.is_some()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CallArgValue {
    Expr(Expr),
    AutoToStr(Expr),
    DefaultInt(i64),
    DefaultStr(String),
    RefVar(VariableRef),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallArgBinding {
    pub param_var: VariableRef,
    pub value: CallArgValue,
}

/// Bound arguments produced by converting actual call arguments against formal parameters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConvertedCallArgs {
    pub bindings: Vec<CallArgBinding>,
}

/// Item inside `PRINTV` / `PRINTVL` / `PRINTVW` (and `*K`/`*D`/`SINGLE`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PrintVItem {
    Expr(Expr),
    RawStr(String),
}

/// Reference source for `REF` vs `REFBYNAME`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RefSource {
    Var(VariableRef),
    Name(Expr),
}

/// Validated / parsed arguments for all built-in ERB instructions (`Argument.cs`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum InstructionArg {
    Void,
    Int(Expr),
    OptInt(Option<Expr>),
    OptionalVar(Option<VariableRef>),
    IntVec(Vec<Expr>),
    Str(Expr),
    OptStr(Option<Expr>),
    StrForm(StrFormExpr),
    RawStr(String),
    /// `[str][, int]` (EM+EE `OUTPUTLOG [file][, hideInfo]`, `PLAYSOUND file[, count]`).
    StrOptInt { text: Option<Expr>, int: Option<Expr> },
    /// EM+EE `PRINT_IMG src[, srcb[, srcm]][, width, height, ypos]` (`<img>` タグ相当)。
    /// `srcs` は 1～3 個の文字列式 (src, srcb, srcm)、`dims` は 0～3 個の整数式 (width, height, ypos)。
    PrintImg { srcs: Vec<Expr>, dims: Vec<Expr> },
    MethodExpr(Expr),
    Set {
        lhs: VariableRef,
        op: OperatorCode,
        rhs: Vec<Expr>,
        raw_str: Option<StrFormExpr>,
        is_array_set: bool,
    },
    Call {
        name: Expr,
        args: Vec<Option<Expr>>,
        is_form: bool,
        converted: Option<ConvertedCallArgs>,
    },
    Goto {
        label: Expr,
        is_form: bool,
    },
    CallEvent {
        sub_name: String,
    },
    PrintV(Vec<PrintVItem>),
    PrintButton {
        text: Expr,
        val: Expr,
    },
    Times {
        var: VariableRef,
        coeff: f64,
    },
    Bar {
        val: Expr,
        max: Expr,
        width: Expr,
    },
    Swap {
        lhs: VariableRef,
        rhs: VariableRef,
    },
    BitOp {
        var: VariableRef,
        bits: Vec<Expr>,
    },
    VarSet {
        var: VariableRef,
        val: Option<Expr>,
        start: Option<Expr>,
        end: Option<Expr>,
    },
    CVarSet {
        var: VariableRef,
        index: Option<Expr>,
        val: Option<Expr>,
        start: Option<Expr>,
        end: Option<Expr>,
    },
    ArrayShift {
        var: VariableRef,
        shift: Expr,
        fill: Expr,
        start: Option<Expr>,
        count: Option<Expr>,
    },
    ArrayRemove {
        var: VariableRef,
        start: Expr,
        count: Expr,
    },
    ArraySort {
        var: VariableRef,
        order: SortOrder,
        start: Option<Expr>,
        count: Option<Expr>,
        /// ARRAYSORTLOCALE の言語名 ("ja-JP" など)。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        locale: Option<Expr>,
    },
    /// Emuera.NET (VVII) MATCHALL: `var(, 要素番号), 値(, 開始, 終了)`。
    MatchAll {
        var: VariableRef,
        /// 1 次元キャラクタ変数の要素番号 (キャラ番号を走査する)。
        index: Option<i64>,
        value: Expr,
        start: Option<Expr>,
        end: Option<Expr>,
    },
    ArrayCopy {
        src: Expr,
        dst: Expr,
    },
    Split {
        src: Expr,
        sep: Expr,
        dst: VariableRef,
        count_var: Option<VariableRef>,
    },
    HtmlTagSplit {
        src: Expr,
        dst: VariableRef,
        count_var: Option<VariableRef>,
    },
    HtmlPrint {
        html: Expr,
        no_newline: Option<Expr>,
    },
    SortChara {
        sort_key: Option<(VariableRef, bool)>,
        order: SortOrder,
    },
    For {
        var: VariableRef,
        start: Expr,
        end: Expr,
        step: Option<Expr>,
    },
    SelectCase(Expr),
    Case(Vec<CaseExpr>),
    PrintData(Option<VariableRef>),
    StrData(VariableRef),
    Return(Vec<Expr>),
    ReturnForm(Vec<StrFormExpr>),
    ReturnF(Option<Expr>),
    Input {
        default_val: Option<Expr>,
        mouse: Option<Expr>,
        can_skip: Option<Expr>,
        is_str: bool,
    },
    TInput {
        timeout: Expr,
        default_val: Expr,
        disp_time: Expr,
        timeout_msg: Option<Expr>,
        mouse: Option<Expr>,
        can_skip: Option<Expr>,
        is_str: bool,
    },
    TWait {
        time: Expr,
        force: Expr,
    },
    Color {
        args: Vec<Expr>,
    },
    ColorByName(String),
    TooltipColor {
        fg: Expr,
        bg: Expr,
    },
    SaveData {
        slot: Expr,
        desc: Expr,
    },
    SaveChara {
        filename: Expr,
        desc: Expr,
        charas: Vec<Expr>,
    },
    SaveVar {
        filename: Expr,
        desc: Expr,
        vars: Vec<VariableRef>,
    },
    Ref {
        dst: VariableRef,
        src: RefSource,
    },
    Alignment(TextAlignment),
    Power {
        dst: VariableRef,
        base: Expr,
        exp: Expr,
    },
    LlmRequest {
        prompt: Expr,
        schema: Option<Expr>,
        system: Option<Expr>,
        max_tokens: Option<Expr>,
        profile: Option<Expr>,
        /// Conversation thread: its history is sent before the prompt and the exchange is
        /// appended to it on success.
        thread: Option<Expr>,
    },
    LlmHistoryAdd {
        thread: Expr,
        role: Expr,
        text: Expr,
    },
    LlmHistoryClear {
        thread: Option<Expr>,
    },
    LlmHistoryPop {
        thread: Expr,
        count: Option<Expr>,
    },
    LlmMemAdd {
        key: Expr,
        text: Expr,
        importance: Option<Expr>,
    },
    LlmMemSearch {
        query: Expr,
        top_k: Option<Expr>,
        scope: Option<Expr>,
    },
    DtColumnOptions {
        dt: Expr,
        column: Expr,
        options: Vec<(DtColumnOption, Expr)>,
    },
    BgImage {
        sprite: Expr,
        depth: Option<Expr>,
        opacity: Option<Expr>,
    },
}

/// Validates passing `arg_var` into a `REF` formal parameter (`ReferenceToken.MatchType`).
pub fn match_ref_type(
    expected_type: ValueType,
    expected_dims: u8,
    expected_is_chara: bool,
    arg_var: &VariableRef,
) -> Result<(), EmueraError> {
    if arg_var.is_calc {
        return Err(EmueraError::code(format!(
            "疑似変数{}は参照型引数に渡せません",
            arg_var.name
        )));
    }
    if arg_var.is_const {
        return Err(EmueraError::code(format!(
            "定数{}は参照型引数に渡せません",
            arg_var.name
        )));
    }
    if arg_var.value_type != expected_type {
        return Err(EmueraError::code(format!(
            "参照型引数の型が変数{}と一致しません",
            arg_var.name
        )));
    }
    if arg_var.is_chara != expected_is_chara {
        return Err(EmueraError::code(format!(
            "参照型引数と変数{}でキャラクタ変数かどうかが一致しません",
            arg_var.name
        )));
    }
    if arg_var.dimensions != expected_dims {
        return Err(EmueraError::code(format!(
            "参照型引数({expected_dims}次元)と変数{}({}次元)の次元数が一致しません",
            arg_var.name, arg_var.dimensions
        )));
    }
    // C# ReferenceToken.MatchType は変数トークン同士しか比較せず、添字は無視して配列全体を参照させる
    // (eraTW: `TRYCALL F(2, iRand:1)` が `#DIM REF pRand` に iRand 全体を渡す)。
    // キャラ変数だけは添字がキャラ番号の束縛に使われるため従来どおり検査する。
    if expected_dims > 0 && expected_is_chara && !arg_var.is_no_arg {
        return Err(EmueraError::code(format!(
            "参照型引数に渡す配列変数{}の引数を指定することはできません",
            arg_var.name
        )));
    }
    Ok(())
}

/// Validates and converts `CALL`/`JUMP`/`TRY*` arguments (`CalledFunction.ConvertArg`).
pub fn convert_call_args(
    params: &[FunctionParam],
    raw_args: &[Option<Expr>],
    func_name: &str,
    config: &Config,
) -> Result<ConvertedCallArgs, EmueraError> {
    if raw_args.len() > params.len() {
        if params.is_empty() {
            return Err(EmueraError::code(format!(
                "関数@{func_name}には引数が定義されていませんが、{}個の引数が渡されました",
                raw_args.len()
            )));
        }
        return Err(EmueraError::code(format!(
            "関数@{func_name}に指定された引数が多すぎます({}/{})",
            raw_args.len(),
            params.len()
        )));
    }

    let mut bindings = Vec::with_capacity(params.len());
    for (idx, param) in params.iter().enumerate() {
        let arg_opt = raw_args.get(idx).and_then(|a| a.as_ref());
        let val = match arg_opt {
            Some(arg_expr) => {
                if param.is_ref {
                    let Expr::Var(arg_var) = arg_expr else {
                        return Err(EmueraError::code(format!(
                            "関数@{func_name}の第{}引数は参照型変数のため変数を指定してください",
                            idx + 1
                        )));
                    };
                    match_ref_type(
                        param.value_type(),
                        param.ref_dims,
                        param.ref_is_chara,
                        arg_var,
                    )?;
                    CallArgValue::RefVar((**arg_var).clone())
                } else if arg_expr.value_type() == param.value_type() {
                    CallArgValue::Expr(arg_expr.clone())
                } else if config.compati_func_arg_auto_convert
                    && param.value_type() == ValueType::Str
                    && arg_expr.value_type() == ValueType::Int
                {
                    CallArgValue::AutoToStr(arg_expr.clone())
                } else {
                    return Err(EmueraError::code(format!(
                        "関数@{func_name}の第{}引数の型が一致しません",
                        idx + 1
                    )));
                }
            }
            None => {
                if let Some(def) = &param.default_val {
                    match def {
                        Value::Int(i) => CallArgValue::DefaultInt(*i),
                        Value::Str(s) => CallArgValue::DefaultStr(s.clone()),
                    }
                } else if !param.is_ref && config.compati_func_arg_optional {
                    match param.value_type() {
                        ValueType::Int => CallArgValue::DefaultInt(0),
                        ValueType::Str => CallArgValue::DefaultStr(String::new()),
                    }
                } else {
                    return Err(EmueraError::code(format!(
                        "関数@{func_name}の第{}引数が省略されています",
                        idx + 1
                    )));
                }
            }
        };
        bindings.push(CallArgBinding {
            param_var: param.var.clone(),
            value: val,
        });
    }

    Ok(ConvertedCallArgs { bindings })
}

/// Validates expression `#FUNCTION` / `#FUNCTIONS` call arguments against a registered signature
/// and materializes omitted defaults and `CompatiFuncArgAutoConvert` wrappers.
pub fn convert_user_method_args(
    sig: &UserMethodSignature,
    raw_args: &[Option<Expr>],
    func_name: &str,
    config: &Config,
) -> Result<Vec<Expr>, EmueraError> {
    if sig.unchecked_args {
        let mut out = Vec::with_capacity(raw_args.len());
        for (idx, opt) in raw_args.iter().enumerate() {
            let expr = opt.as_ref().ok_or_else(|| {
                EmueraError::code(format!("関数{func_name}の第{}引数が省略されています", idx + 1))
            })?;
            out.push(expr.clone());
        }
        return Ok(out);
    }

    if raw_args.len() > sig.params.len() {
        return Err(EmueraError::code(format!(
            "関数@{func_name}に指定された引数が多すぎます({}/{})",
            raw_args.len(),
            sig.params.len()
        )));
    }

    let mut out = Vec::with_capacity(sig.params.len());
    for (idx, param) in sig.params.iter().enumerate() {
        match raw_args.get(idx).and_then(|a| a.as_ref()) {
            Some(arg_expr) => {
                if param.is_ref {
                    let Expr::Var(arg_var) = arg_expr else {
                        return Err(EmueraError::code(format!(
                            "関数@{func_name}の第{}引数は参照型変数のため変数を指定してください",
                            idx + 1
                        )));
                    };
                    match_ref_type(param.value_type, param.ref_dims, param.ref_is_chara, arg_var)?;
                    out.push(arg_expr.clone());
                } else if arg_expr.value_type() == param.value_type {
                    out.push(arg_expr.clone());
                } else if config.compati_func_arg_auto_convert
                    && param.value_type == ValueType::Str
                    && arg_expr.value_type() == ValueType::Int
                {
                    out.push(Expr::StrForm(StrFormExpr {
                        literals: vec![String::new(), String::new()],
                        parts: vec![crate::ast::StrFormPart::IntExpr {
                            expr: Box::new(arg_expr.clone()),
                            width: None,
                            align: Align::Right,
                        }],
                    }));
                } else {
                    return Err(EmueraError::code(format!(
                        "関数@{func_name}の第{}引数の型が一致しません",
                        idx + 1
                    )));
                }
            }
            None => {
                if let Some(def) = &param.default_val {
                    out.push(match def {
                        Value::Int(i) => Expr::Int(*i),
                        Value::Str(s) => Expr::Str(s.clone()),
                    });
                } else if !param.is_ref && config.compati_func_arg_optional {
                    out.push(match param.value_type {
                        ValueType::Int => Expr::Int(0),
                        ValueType::Str => Expr::Str(String::new()),
                    });
                } else {
                    return Err(EmueraError::code(format!(
                        "関数@{func_name}の第{}引数が省略されています",
                        idx + 1
                    )));
                }
            }
        }
    }
    Ok(out)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum DtColumnOption {
    Default,
}
