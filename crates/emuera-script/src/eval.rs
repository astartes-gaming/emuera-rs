use crate::ast::{Align, CaseExpr, Expr, StrFormExpr, StrFormPart, TripleSymbolKind, VarTarget, VariableRef};
use crate::methods;
use crate::parser::make_binary_expr;
use crate::value::{EvalContext, UserCallArg, Value, ValueType};
use crate::var_eval;
use emuera_core::{EmueraError, OperatorCode, WarningLevel, strlen_lang};
use emuera_data::VariableCode;

pub fn eval_expr(expr: &Expr, ctx: &mut EvalContext<'_>) -> Result<Value, EmueraError> {
    match expr.value_type() {
        ValueType::Int => Ok(Value::Int(eval_int(expr, ctx)?)),
        ValueType::Str => Ok(Value::Str(eval_str(expr, ctx)?)),
    }
}

pub fn eval_int(expr: &Expr, ctx: &mut EvalContext<'_>) -> Result<i64, EmueraError> {
    match expr {
        Expr::Int(v) => Ok(*v),
        Expr::Null => Ok(0),
        Expr::Var(v) => var_eval::get_var_int(v, ctx),
        Expr::VarStrArg {
            parent_code,
            arg_index,
            str_expr,
        } => {
            let key = eval_str(str_expr, ctx)?;
            ctx.constant.keyword_to_int(*parent_code, &key, *arg_index)
        }
        Expr::ErdStrArg { var_name, dim, str_expr } => {
            let key = eval_str(str_expr, ctx)?;
            erd_subscript(var_name, *dim, &key, ctx)
        }
        Expr::Unary { op, operand, .. } => match op {
            OperatorCode::Plus => eval_int(operand, ctx),
            OperatorCode::Minus => {
                let v = eval_int(operand, ctx)?;
                // Private mod v16: warn on negating i64::MIN and wrap without panic
                if v == i64::MIN {
                    ctx.diag.warn(
                        "最小値(-9223372036854775808)の符号反転が行われました",
                        ctx.position.cloned(),
                        WarningLevel::Warn,
                    );
                }
                Ok(v.wrapping_neg())
            }
            OperatorCode::BitNot => Ok(!eval_int(operand, ctx)?),
            OperatorCode::Not => Ok(i64::from(eval_int(operand, ctx)? == 0)),
            OperatorCode::Increment => {
                let Expr::Var(v) = operand.as_ref() else {
                    return Err(EmueraError::exe("++オペランドが変数ではありません"));
                };
                var_eval::plus_var_int(v, 1, ctx)
            }
            OperatorCode::Decrement => {
                let Expr::Var(v) = operand.as_ref() else {
                    return Err(EmueraError::exe("--オペランドが変数ではありません"));
                };
                var_eval::plus_var_int(v, -1, ctx)
            }
            _ => Err(EmueraError::exe(format!("不正な単項演算子: {}", op.as_str()))),
        },
        Expr::UnaryAfter { op, operand } => {
            let Expr::Var(v) = operand.as_ref() else {
                return Err(EmueraError::exe("後置演算子のオペランドが変数ではありません"));
            };
            match op {
                OperatorCode::Increment => {
                    let after = var_eval::plus_var_int(v, 1, ctx)?;
                    Ok(after.wrapping_sub(1))
                }
                OperatorCode::Decrement => {
                    let after = var_eval::plus_var_int(v, -1, ctx)?;
                    Ok(after.wrapping_add(1))
                }
                _ => Err(EmueraError::exe(format!("不正な後置演算子: {}", op.as_str()))),
            }
        }
        Expr::Binary { op, lhs, rhs, ty } => {
            if *ty != ValueType::Int {
                return Err(EmueraError::code("文字列式を整数として使用することはできません"));
            }
            eval_binary_int(*op, lhs, rhs, ctx)
        }
        Expr::Ternary {
            cond,
            then_expr,
            else_expr,
            ..
        } => {
            if eval_int(cond, ctx)? != 0 {
                eval_int(then_expr, ctx)
            } else {
                eval_int(else_expr, ctx)
            }
        }
        Expr::BuiltinCall { id, args, .. } => match methods::eval_builtin(*id, args, ctx)? {
            Value::Int(v) => Ok(v),
            Value::Str(_) => Err(EmueraError::exe("組み込み関数の戻り値型不整合")),
        },
        Expr::UserCall { name, args, .. } => eval_user_call(name, args, ctx)?.as_int(),
        Expr::Str(_) | Expr::StrForm(_) => {
            Err(EmueraError::code("文字列式を整数として使用することはできません"))
        }
    }
}

/// Evaluates a user-defined expression-function call, passing `REF` parameters as unevaluated variables.
pub(crate) fn eval_user_call(
    name: &str,
    args: &[Option<Expr>],
    ctx: &mut EvalContext<'_>,
) -> Result<Value, EmueraError> {
    let ref_flags: Vec<bool> = ctx
        .idents
        .get_user_method_sig(name)
        .map(|sig| sig.params.iter().map(|p| p.is_ref).collect())
        .unwrap_or_default();
    let mut eval_args = Vec::with_capacity(args.len());
    for (i, a) in args.iter().enumerate() {
        match a {
            Some(Expr::Var(v)) if ref_flags.get(i).copied().unwrap_or(false) => {
                eval_args.push(Some(UserCallArg::Ref((**v).clone())));
            }
            Some(e) => eval_args.push(Some(UserCallArg::Val(eval_expr(e, ctx)?))),
            None => eval_args.push(None),
        }
    }
    let (invoker, mut env) = ctx.split_user();
    let Some(invoker) = invoker else {
        return Err(EmueraError::NotImpl {
            message: format!("ユーザー定義式中関数{name}()はこのコンテキストでは呼び出せません"),
            position: env.position.cloned(),
        });
    };
    invoker.call_user_method(name, &eval_args, &mut env)
}
pub fn eval_str(expr: &Expr, ctx: &mut EvalContext<'_>) -> Result<String, EmueraError> {
    match expr {
        Expr::Str(s) => Ok(s.clone()),
        Expr::Null => Ok(String::new()),
        Expr::Var(v) => var_eval::get_var_str(v, ctx),
        Expr::StrForm(sf) => eval_str_form(sf, ctx),
        Expr::Binary { op, lhs, rhs, ty } => {
            if *ty != ValueType::Str {
                return Err(EmueraError::code("数値式を文字列として使用することはできません"));
            }
            match op {
                OperatorCode::Plus => {
                    let mut a = eval_str(lhs, ctx)?;
                    let b = eval_str(rhs, ctx)?;
                    a.push_str(&b);
                    Ok(a)
                }
                OperatorCode::Mult => {
                    let (s, count) = if lhs.value_type() == ValueType::Str {
                        (eval_str(lhs, ctx)?, eval_int(rhs, ctx)?)
                    } else {
                        let c = eval_int(lhs, ctx)?;
                        (eval_str(rhs, ctx)?, c)
                    };
                    if count < 0 {
                        return Err(EmueraError::code("文字列に負の数を掛けることはできません"));
                    }
                    if count >= 10000 {
                        return Err(EmueraError::code(
                            "文字列に10000以上の数を掛けることはできません",
                        ));
                    }
                    Ok(s.repeat(count as usize))
                }
                _ => Err(EmueraError::exe(format!("不正な文字列演算子: {}", op.as_str()))),
            }
        }
        Expr::Ternary {
            cond,
            then_expr,
            else_expr,
            ..
        } => {
            if eval_int(cond, ctx)? != 0 {
                eval_str(then_expr, ctx)
            } else {
                eval_str(else_expr, ctx)
            }
        }
        Expr::BuiltinCall { id, args, .. } => match methods::eval_builtin(*id, args, ctx)? {
            Value::Str(s) => Ok(s),
            Value::Int(_) => Err(EmueraError::exe("組み込み関数の戻り値型不整合")),
        },
        Expr::UserCall { name, args, .. } => eval_user_call(name, args, ctx)?.into_str(),
        _ => Err(EmueraError::code("数値式を文字列として使用することはできません")),
    }
}

fn eval_binary_int(
    op: OperatorCode,
    lhs: &Expr,
    rhs: &Expr,
    ctx: &mut EvalContext<'_>,
) -> Result<i64, EmueraError> {
    if matches!(
        op,
        OperatorCode::Equal
            | OperatorCode::NotEqual
            | OperatorCode::Less
            | OperatorCode::Greater
            | OperatorCode::LessEqual
            | OperatorCode::GreaterEqual
    ) && lhs.value_type() == ValueType::Str
    {
        let a = eval_str(lhs, ctx)?;
        let b = eval_str(rhs, ctx)?;
        // Note: Intentionally implements proper lexicographical <= and >=, fixing the original
        // OperatorMethod.cs:487,518 copy-paste bug where both checked `(c < 0)`.
        let res = match op {
            OperatorCode::Equal => a == b,
            OperatorCode::NotEqual => a != b,
            OperatorCode::Less => a < b,
            OperatorCode::Greater => a > b,
            OperatorCode::LessEqual => a <= b,
            OperatorCode::GreaterEqual => a >= b,
            _ => unreachable!(),
        };
        return Ok(i64::from(res));
    }

    // Short-circuit logical operators
    match op {
        OperatorCode::And => {
            return Ok(i64::from(eval_int(lhs, ctx)? != 0 && eval_int(rhs, ctx)? != 0));
        }
        OperatorCode::Or => {
            return Ok(i64::from(eval_int(lhs, ctx)? != 0 || eval_int(rhs, ctx)? != 0));
        }
        OperatorCode::Nand => {
            if eval_int(lhs, ctx)? == 0 {
                return Ok(1);
            }
            return Ok(i64::from(eval_int(rhs, ctx)? == 0));
        }
        OperatorCode::Nor => {
            if eval_int(lhs, ctx)? != 0 {
                return Ok(0);
            }
            return Ok(i64::from(eval_int(rhs, ctx)? == 0));
        }
        _ => {}
    }

    let a = eval_int(lhs, ctx)?;
    let b = eval_int(rhs, ctx)?;
    Ok(match op {
        OperatorCode::Plus => a.wrapping_add(b),
        OperatorCode::Minus => a.wrapping_sub(b),
        OperatorCode::Mult => a.wrapping_mul(b),
        OperatorCode::Div => {
            if b == 0 {
                return Err(EmueraError::code("0による除算が行なわれました"));
            }
            a.wrapping_div(b)
        }
        OperatorCode::Mod => {
            if b == 0 {
                return Err(EmueraError::code("0による除算が行なわれました"));
            }
            a.wrapping_rem(b)
        }
        OperatorCode::LeftShift => a.wrapping_shl(b as u32),
        OperatorCode::RightShift => a.wrapping_shr(b as u32),
        OperatorCode::BitAnd => a & b,
        OperatorCode::BitOr => a | b,
        OperatorCode::BitXor => a ^ b,
        OperatorCode::Xor => i64::from((a != 0) ^ (b != 0)),
        OperatorCode::Equal => i64::from(a == b),
        OperatorCode::NotEqual => i64::from(a != b),
        OperatorCode::Less => i64::from(a < b),
        OperatorCode::Greater => i64::from(a > b),
        OperatorCode::LessEqual => i64::from(a <= b),
        OperatorCode::GreaterEqual => i64::from(a >= b),
        _ => return Err(EmueraError::exe(format!("不正な整数二項演算子: {}", op.as_str()))),
    })
}

pub fn eval_str_form(sf: &StrFormExpr, ctx: &mut EvalContext<'_>) -> Result<String, EmueraError> {
    if sf.parts.is_empty() {
        return Ok(sf.literals.first().cloned().unwrap_or_default());
    }
    let mut out = String::new();
    for (idx, part) in sf.parts.iter().enumerate() {
        if let Some(lit) = sf.literals.get(idx) {
            out.push_str(lit);
        }
        let formatted = match part {
            StrFormPart::IntExpr { expr, width, align } => {
                let s = eval_int(expr, ctx)?.to_string();
                if let Some(w_expr) = width {
                    let w = eval_int(w_expr, ctx)?.max(0) as usize;
                    pad_to_columns(&s, s.len(), w, *align)
                } else {
                    s
                }
            }
            StrFormPart::StrExpr { expr, width, align } => {
                let s = eval_str(expr, ctx)?;
                if let Some(w_expr) = width {
                    let w = eval_int(w_expr, ctx)?.max(0) as usize;
                    let cols = strlen_lang(&s, ctx.config.use_language);
                    pad_to_columns(&s, cols, w, *align)
                } else {
                    s
                }
            }
            StrFormPart::Ternary { cond, left, right } => {
                if eval_int(cond, ctx)? != 0 {
                    eval_str_form(left, ctx)?
                } else {
                    eval_str_form(right, ctx)?
                }
            }
            StrFormPart::TripleSymbol(kind) => eval_triple_symbol(*kind, ctx)?,
        };
        out.push_str(&formatted);
    }
    if let Some(tail) = sf.literals.last() {
        out.push_str(tail);
    }
    Ok(out)
}

fn pad_to_columns(s: &str, current_cols: usize, target_cols: usize, align: Align) -> String {
    if target_cols <= current_cols {
        return s.to_string();
    }
    let pad = target_cols - current_cols;
    let mut out = String::with_capacity(s.len() + pad);
    match align {
        Align::Left => {
            out.push_str(s);
            for _ in 0..pad {
                out.push(' ');
            }
        }
        Align::Right => {
            for _ in 0..pad {
                out.push(' ');
            }
            out.push_str(s);
        }
    }
    out
}

fn eval_triple_symbol(
    kind: TripleSymbolKind,
    ctx: &mut EvalContext<'_>,
) -> Result<String, EmueraError> {
    let (str_var, idx_var) = match kind {
        TripleSymbolKind::NameTarget => (VariableCode::NAME, VariableCode::TARGET),
        TripleSymbolKind::CallnameMaster => (VariableCode::CALLNAME, VariableCode::MASTER),
        TripleSymbolKind::CallnamePlayer => (VariableCode::CALLNAME, VariableCode::PLAYER),
        TripleSymbolKind::NameAssi => (VariableCode::NAME, VariableCode::ASSI),
        TripleSymbolKind::CallnameTarget => (VariableCode::CALLNAME, VariableCode::TARGET),
    };
    let chara_idx = ctx.vars.int_1d(idx_var).first().copied().unwrap_or(0);
    let vref = VariableRef {
        name: str_var.canonical_name().to_string(),
        target: VarTarget::Builtin(str_var),
        args: vec![Expr::Int(chara_idx)],
        is_no_arg: false,
        value_type: ValueType::Str,
        is_const: false,
        is_calc: false,
        is_chara: true,
        is_ref: false,
        dimensions: 0,
    };
    var_eval::get_var_str(&vref, ctx)
}

pub fn eval_case_match(
    target: &Value,
    case_expr: &CaseExpr,
    ctx: &mut EvalContext<'_>,
) -> Result<bool, EmueraError> {
    match (target, case_expr) {
        (Value::Int(v), CaseExpr::Normal(e)) => Ok(*v == eval_int(e, ctx)?),
        (Value::Int(v), CaseExpr::To { left, right }) => {
            Ok(eval_int(left, ctx)? <= *v && *v <= eval_int(right, ctx)?)
        }
        (Value::Int(v), CaseExpr::Is { op, rhs }) => {
            let cmp = make_binary_expr(*op, Expr::Int(*v), rhs.clone())?;
            Ok(eval_int(&cmp, ctx)? != 0)
        }
        (Value::Str(s), CaseExpr::Normal(e)) => Ok(s == &eval_str(e, ctx)?),
        (Value::Str(s), CaseExpr::To { left, right }) => {
            let l = eval_str(left, ctx)?;
            let r = eval_str(right, ctx)?;
            if ctx.config.ignore_case {
                Ok(l.to_ascii_uppercase() <= s.to_ascii_uppercase()
                    && s.to_ascii_uppercase() <= r.to_ascii_uppercase())
            } else {
                Ok(&l <= s && s <= &r)
            }
        }
        (Value::Str(s), CaseExpr::Is { op, rhs }) => {
            let cmp = make_binary_expr(*op, Expr::Str(s.clone()), rhs.clone())?;
            Ok(eval_int(&cmp, ctx)? != 0)
        }
    }
}

fn erd_subscript(
    var_name: &str,
    dim: u8,
    key: &str,
    ctx: &EvalContext<'_>,
) -> Result<i64, EmueraError> {
    ctx.constant.erd_keyword_to_int(var_name, dim, key).ok_or_else(|| {
        EmueraError::code(format!("ERD変数{var_name}に\"{key}\"の定義がありません"))
    })
}

/// Constant-folds pure subexpressions (`IOperandTerm.Restructure`).
pub fn restructure(expr: Expr, ctx: &mut EvalContext<'_>) -> Result<Expr, EmueraError> {
    match expr {
        Expr::Int(_) | Expr::Str(_) | Expr::Null => Ok(expr),
        Expr::ErdStrArg { var_name, dim, str_expr } => {
            let inner = restructure(*str_expr, ctx)?;
            if let Expr::Str(key) = inner {
                return Ok(Expr::Int(erd_subscript(&var_name, dim, &key, ctx)?));
            }
            Ok(Expr::ErdStrArg { var_name, dim, str_expr: Box::new(inner) })
        }
        Expr::VarStrArg {
            parent_code,
            arg_index,
            str_expr,
        } => {
            let inner = restructure(*str_expr, ctx)?;
            if let Expr::Str(ref key) = inner {
                let resolved = ctx.constant.keyword_to_int(parent_code, key, arg_index)?;
                return Ok(Expr::Int(resolved));
            }
            Ok(Expr::VarStrArg {
                parent_code,
                arg_index,
                str_expr: Box::new(inner),
            })
        }
        Expr::Var(mut v) => {
            let mut all_const = true;
            for i in 0..v.args.len() {
                let taken = std::mem::replace(&mut v.args[i], Expr::Null);
                let folded = restructure(taken, ctx)?;
                if let Expr::Int(val) = folded {
                    let check = !(i == 0 && v.is_chara)
                        && !matches!(
                            v.target,
                            VarTarget::Local {
                                code: VariableCode::ARG | VariableCode::ARGS,
                                ..
                            }
                        );
                    if check {
                        var_eval::check_single_index(&v, i, val, ctx)?;
                    }
                } else {
                    all_const = false;
                }
                v.args[i] = folded;
            }
            // C# __INT_MAX__Token / __INT_MIN__Token は CanRestructure = true (定数畳み込み対象)。
            // これを畳まないと `#DIM CONST X, 2 = 0, __INT_MAX__` が「配列の初期値には定数のみ」になる。
            match v.target {
                VarTarget::Builtin(VariableCode::__INT_MAX__) => return Ok(Expr::Int(i64::MAX)),
                VarTarget::Builtin(VariableCode::__INT_MIN__) => return Ok(Expr::Int(i64::MIN)),
                _ => {}
            }
            if v.is_const && !v.is_calc && all_const && !v.is_no_arg {
                return Ok(value_to_literal(var_eval::get_var_value(&v, ctx)?));
            }
            Ok(Expr::Var(v))
        }
        Expr::Unary { op, operand, ty } => {
            let inner = restructure(*operand, ctx)?;
            if !matches!(op, OperatorCode::Increment | OperatorCode::Decrement)
                && inner.is_const_literal()
            {
                let folded = Expr::Unary {
                    op,
                    operand: Box::new(inner),
                    ty,
                };
                return Ok(Expr::Int(eval_int(&folded, ctx)?));
            }
            Ok(Expr::Unary {
                op,
                operand: Box::new(inner),
                ty,
            })
        }
        Expr::UnaryAfter { op, operand } => {
            let inner = restructure(*operand, ctx)?;
            Ok(Expr::UnaryAfter {
                op,
                operand: Box::new(inner),
            })
        }
        Expr::Binary { op, lhs, rhs, ty } => {
            let l = restructure(*lhs, ctx)?;
            let r = restructure(*rhs, ctx)?;
            if l.is_const_literal() && r.is_const_literal() {
                let rebuilt = Expr::Binary {
                    op,
                    lhs: Box::new(l),
                    rhs: Box::new(r),
                    ty,
                };
                return Ok(value_to_literal(eval_expr(&rebuilt, ctx)?));
            }
            Ok(Expr::Binary {
                op,
                lhs: Box::new(l),
                rhs: Box::new(r),
                ty,
            })
        }
        Expr::Ternary {
            cond,
            then_expr,
            else_expr,
            ty,
        } => {
            let c = restructure(*cond, ctx)?;
            let t = restructure(*then_expr, ctx)?;
            let e = restructure(*else_expr, ctx)?;
            if let Expr::Int(cv) = c {
                return Ok(if cv != 0 { t } else { e });
            }
            Ok(Expr::Ternary {
                cond: Box::new(c),
                then_expr: Box::new(t),
                else_expr: Box::new(e),
                ty,
            })
        }
        Expr::StrForm(sf) => {
            let folded_sf = restructure_str_form(sf, ctx)?;
            if let Some(s) = folded_sf.as_const_str() {
                Ok(Expr::Str(s.to_string()))
            } else {
                Ok(Expr::StrForm(folded_sf))
            }
        }
        Expr::BuiltinCall {
            id,
            name,
            mut args,
            return_type,
        } => {
            let can_fold = if id.has_unique_restructure() {
                methods::unique_restructure_builtin(id, &mut args, ctx)?
            } else {
                let mut all_const = id.can_restructure();
                for arg in &mut args {
                    if let Some(inner) = arg.take() {
                        let folded = restructure(inner, ctx)?;
                        if !folded.is_const_literal() {
                            all_const = false;
                        }
                        *arg = Some(folded);
                    }
                }
                all_const
            };
            if can_fold {
                return Ok(value_to_literal(methods::eval_builtin(id, &args, ctx)?));
            }
            Ok(Expr::BuiltinCall {
                id,
                name,
                args,
                return_type,
            })
        }
        Expr::UserCall {
            name,
            mut args,
            return_type,
        } => {
            for arg in &mut args {
                if let Some(inner) = arg.take() {
                    *arg = Some(restructure(inner, ctx)?);
                }
            }
            Ok(Expr::UserCall {
                name,
                args,
                return_type,
            })
        }
    }
}

fn restructure_str_form(
    sf: StrFormExpr,
    ctx: &mut EvalContext<'_>,
) -> Result<StrFormExpr, EmueraError> {
    if sf.parts.is_empty() {
        return Ok(sf);
    }
    let mut new_literals = Vec::with_capacity(sf.literals.len());
    let mut new_parts = Vec::new();
    let mut pending_lit = sf.literals.first().cloned().unwrap_or_default();

    for (idx, part) in sf.parts.into_iter().enumerate() {
        let folded_part = match part {
            StrFormPart::IntExpr { expr, width, align } => {
                let e = restructure(*expr, ctx)?;
                let w = match width {
                    Some(we) => Some(Box::new(restructure(*we, ctx)?)),
                    None => None,
                };
                if e.is_const_literal() && w.as_ref().is_none_or(|x| x.is_const_literal()) {
                    let s = eval_str_form(
                        &StrFormExpr {
                            literals: vec![String::new(), String::new()],
                            parts: vec![StrFormPart::IntExpr {
                                expr: Box::new(e),
                                width: w,
                                align,
                            }],
                        },
                        ctx,
                    )?;
                    pending_lit.push_str(&s);
                    pending_lit.push_str(sf.literals.get(idx + 1).map(String::as_str).unwrap_or(""));
                    continue;
                }
                StrFormPart::IntExpr {
                    expr: Box::new(e),
                    width: w,
                    align,
                }
            }
            StrFormPart::StrExpr { expr, width, align } => {
                let e = restructure(*expr, ctx)?;
                let w = match width {
                    Some(we) => Some(Box::new(restructure(*we, ctx)?)),
                    None => None,
                };
                if e.is_const_literal() && w.as_ref().is_none_or(|x| x.is_const_literal()) {
                    let s = eval_str_form(
                        &StrFormExpr {
                            literals: vec![String::new(), String::new()],
                            parts: vec![StrFormPart::StrExpr {
                                expr: Box::new(e),
                                width: w,
                                align,
                            }],
                        },
                        ctx,
                    )?;
                    pending_lit.push_str(&s);
                    pending_lit.push_str(sf.literals.get(idx + 1).map(String::as_str).unwrap_or(""));
                    continue;
                }
                StrFormPart::StrExpr {
                    expr: Box::new(e),
                    width: w,
                    align,
                }
            }
            StrFormPart::Ternary { cond, left, right } => {
                let c = restructure(*cond, ctx)?;
                let l = restructure_str_form(left, ctx)?;
                let r = restructure_str_form(right, ctx)?;
                if let Expr::Int(cv) = c {
                    let branch = if cv != 0 { l } else { r };
                    if let Some(s) = branch.as_const_str() {
                        pending_lit.push_str(s);
                        pending_lit
                            .push_str(sf.literals.get(idx + 1).map(String::as_str).unwrap_or(""));
                        continue;
                    }
                    let empty = StrFormExpr {
                        literals: vec![String::new()],
                        parts: Vec::new(),
                    };
                    let (left, right) = if cv != 0 {
                        (branch, empty)
                    } else {
                        (empty, branch)
                    };
                    StrFormPart::Ternary {
                        cond: Box::new(Expr::Int(cv)),
                        left,
                        right,
                    }
                } else {
                    StrFormPart::Ternary {
                        cond: Box::new(c),
                        left: l,
                        right: r,
                    }
                }
            }
            StrFormPart::TripleSymbol(k) => StrFormPart::TripleSymbol(k),
        };
        new_literals.push(std::mem::take(&mut pending_lit));
        new_parts.push(folded_part);
        pending_lit = sf.literals.get(idx + 1).cloned().unwrap_or_default();
    }
    new_literals.push(pending_lit);
    Ok(StrFormExpr {
        literals: new_literals,
        parts: new_parts,
    })
}

fn value_to_literal(v: Value) -> Expr {
    match v {
        Value::Int(i) => Expr::Int(i),
        Value::Str(s) => Expr::Str(s),
    }
}
