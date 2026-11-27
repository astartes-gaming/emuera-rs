use emuera_core::EmueraError;
use crate::{ast::{Expr, VariableRef}, value::{EvalContext, ValueType}};
use crate::var_eval::{var_lengths, set_var_str_at, set_var_int_at};
pub(super) use super::reflect::{str_arg, int_arg};

pub(super) fn arg(args: &[Option<Expr>], i: usize) -> Option<&Expr> {
    args.get(i).and_then(Option::as_ref)
}

pub(super) fn array(expr: Option<&Expr>, ty: Option<ValueType>, write: bool) -> Result<&VariableRef, EmueraError> {
    match expr {
        Some(Expr::Var(v)) if v.dimensions == 1 && !v.is_chara
            && (!write || writable(v)) && ty.is_none_or(|ty| ty == v.value_type) => Ok(v),
        _ => Err(EmueraError::code("Expected a one-dimensional array variable")),
    }
}

pub(super) fn write_strings(var: &VariableRef, values: Vec<String>, ctx: &mut EvalContext<'_>) -> Result<(), EmueraError> {
    let len = var_lengths(var, ctx)?[0];
    for (i, value) in values.into_iter().take(len).enumerate() {
        set_var_str_at(var, &[i as i64], value, ctx)?;
    }
    Ok(())
}

pub(super) fn write_ints(var: &VariableRef, values: &[i64], ctx: &mut EvalContext<'_>) -> Result<(), EmueraError> {
    let len = var_lengths(var, ctx)?[0];
    for (i, &value) in values.iter().take(len).enumerate() {
        set_var_int_at(var, &[i as i64], value, ctx)?;
    }
    Ok(())
}

pub(super) fn code(error: impl std::fmt::Display) -> EmueraError {
    EmueraError::code(error.to_string())
}


pub(super) fn writable(var: &VariableRef) -> bool {
    !var.is_const && !var.is_calc && !var.var_code().is_some_and(|code| code.is_unchangeable())
}
