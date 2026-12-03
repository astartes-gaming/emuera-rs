use emuera_core::EmueraError;
use emuera_data::em_ext::{EmDataTable, datatable::{DtCell, DtColumnType, DtError}};
use crate::{ast::Expr, eval::eval_expr, value::{EvalContext, Value, ValueType}, var_eval::{get_var_int_at, get_var_str_at, set_var_str, var_lengths}};
use super::{check_min_max, optional_arg, require_arg, id::BuiltinMethodId as M};
use super::em_args::{arg, array, code, int_arg, str_arg, write_ints, write_strings};

fn row_arrays(args: &[Option<Expr>], start: usize) -> bool {
    args.len() == start + 3
        && (start..start + 2).all(|i| matches!(arg(args, i), Some(Expr::Var(v)) if v.dimensions > 0))
        && arg(args, start + 2).is_some_and(|e| e.value_type() == ValueType::Int)
}

pub(super) fn check_args(id: M, name: &str, args: &[Option<Expr>]) -> Result<(), EmueraError> {
    use ValueType::{Int, Str};
    let (min, max) = match id {
        M::DtColumnAdd => (2, 4),
        M::DtColumnExist | M::DtColumnRemove | M::DtNoCase => (2, 2),
        M::DtColumnNames | M::DtToXml => (1, 2),
        M::DtRowAdd => (1, usize::MAX),
        M::DtRowSet => (2, usize::MAX),
        M::DtRowRemove => (2, 3),
        M::DtCellSet => (3, 5),
        M::DtCellGet | M::DtCellGetS | M::DtCellIsNull => (3, 4),
        M::DtSelect => (1, 4),
        M::DtFromXml => (3, 3),
        _ => (1, 1),
    };
    check_min_max(name, args, min, max)?;
    require_arg(name, args, 0, Str)?;
    match id {
        M::DtNoCase => require_arg(name, args, 1, Int)?,
        M::DtColumnAdd | M::DtColumnExist | M::DtColumnRemove => {
            require_arg(name, args, 1, Str)?;
            optional_arg(name, args, 3, Int)?;
        }
        M::DtColumnNames if arg(args, 1).is_some() => {
            array(arg(args, 1), Some(Str), true)?;
        }
        M::DtToXml if arg(args, 1).is_some() => {
            if !matches!(arg(args, 1), Some(Expr::Var(v)) if super::em_args::writable(v) && !v.is_no_arg && v.value_type == Str) {
                return Err(code("Expected a writable schema string variable"));
            }
        }
        M::DtRowAdd | M::DtRowSet => {
            let start = if id == M::DtRowSet {
                require_arg(name, args, 1, Int)?;
                2
            } else { 1 };
            if row_arrays(args, start) {
                array(arg(args, start), Some(Str), false)?;
                array(arg(args, start + 1), None, false)?;
            } else {
                if !(args.len() - start).is_multiple_of(2) {
                    return Err(code("Expected column/value pairs"));
                }
                for i in (start..args.len()).step_by(2) {
                    require_arg(name, args, i, Str)?;
                }
            }
        }
        M::DtRowRemove if args.len() == 3 => {
            array(arg(args, 1), Some(Int), false)?;
            require_arg(name, args, 2, Int)?;
        }
        M::DtRowRemove => require_arg(name, args, 1, Int)?,
        M::DtCellGet | M::DtCellGetS | M::DtCellIsNull | M::DtCellSet => {
            require_arg(name, args, 1, Int)?;
            require_arg(name, args, 2, Str)?;
            optional_arg(name, args, if id == M::DtCellSet { 4 } else { 3 }, Int)?;
        }
        M::DtSelect => {
            optional_arg(name, args, 1, Str)?;
            optional_arg(name, args, 2, Str)?;
            if arg(args, 3).is_some() {
                array(arg(args, 3), Some(Int), true)?;
            }
        }
        M::DtFromXml => {
            require_arg(name, args, 1, Str)?;
            require_arg(name, args, 2, Str)?;
        }
        _ => {}
    }
    Ok(())
}

fn cell(value: Value) -> DtCell {
    match value { Value::Int(n) => DtCell::Int(n), Value::Str(s) => DtCell::Str(s) }
}

fn optional_cell(args: &[Option<Expr>], i: usize, ctx: &mut EvalContext<'_>) -> Result<Option<DtCell>, EmueraError> {
    Ok(arg(args, i).map(|expr| eval_expr(expr, ctx)).transpose()?.map(cell))
}

type RowPairs = Vec<(String, Option<DtCell>)>;

fn row_pairs(args: &[Option<Expr>], start: usize, ctx: &mut EvalContext<'_>) -> Result<RowPairs, EmueraError> {
    if row_arrays(args, start) {
        let names = array(arg(args, start), Some(ValueType::Str), false)?;
        let values = array(arg(args, start + 1), None, false)?;
        let count = int_arg(args, start + 2, 0, ctx)?.max(0) as usize;
        let count = count.min(var_lengths(names, ctx)?[0]).min(var_lengths(values, ctx)?[0]);
        (0..count).map(|i| {
            let index = &[i as i64];
            let name = get_var_str_at(names, index, ctx)?;
            let value = match values.value_type {
                ValueType::Int => DtCell::Int(get_var_int_at(values, index, ctx)?),
                ValueType::Str => DtCell::Str(get_var_str_at(values, index, ctx)?),
            };
            Ok((name, Some(value)))
        }).collect()
    } else {
        (start..args.len()).step_by(2).map(|i| Ok((str_arg(args, i, ctx)?, optional_cell(args, i + 1, ctx)?))).collect()
    }
}

pub(super) fn eval(id: M, args: &[Option<Expr>], ctx: &mut EvalContext<'_>) -> Result<Value, EmueraError> {
    use std::collections::hash_map::Entry;
    let name = str_arg(args, 0, ctx)?;
    if id == M::DtFromXml {
        let schema = str_arg(args, 1, ctx)?;
        let data = str_arg(args, 2, ctx)?;
        let Ok(table) = EmDataTable::from_xml_pair(&name, &schema, &data) else { return Ok(Value::Int(0)); };
        ctx.vars.as_mut()?.em_ext.data_tables.insert(name, table);
        return Ok(Value::Int(1));
    }
    let tables = &mut ctx.vars.as_mut()?.em_ext.data_tables;
    match id {
        M::DtCreate => return Ok(Value::Int(match tables.entry(name.clone()) {
            Entry::Occupied(_) => 0,
            Entry::Vacant(slot) => { slot.insert(EmDataTable::new(name)); 1 }
        })),
        M::DtExist => return Ok(Value::Int(i64::from(tables.contains_key(&name)))),
        M::DtRelease => { tables.remove(&name); return Ok(Value::Int(1)); }
        _ => {}
    }
    if !tables.contains_key(&name) {
        return Ok(match id {
            M::DtColumnExist | M::DtColumnNames | M::DtCellGet => Value::Int(0),
            M::DtCellGetS | M::DtToXml => Value::Str(String::new()),
            _ => Value::Int(-1),
        });
    }
    let result = match id {
        M::DtClear => { tables.get_mut(&name).unwrap().clear_rows(); 1 }
        M::DtNoCase => {
            let sensitive = int_arg(args, 1, 0, ctx)? == 0;
            table_mut(ctx, &name)?.set_case_sensitive(sensitive);
            1
        }
        M::DtColumnAdd => {
            let col = str_arg(args, 1, ctx)?;
            if table_mut(ctx, &name)?.column_type_int(&col).is_some() {
                return Ok(Value::Int(0));
            }
            let ty = match arg(args, 2).map(|e| eval_expr(e, ctx)).transpose()? {
                // EE リファレンス: type 省略時は 5 (string) がデフォルト。
                None => Some(DtColumnType::Str),
                Some(Value::Int(n)) => DtColumnType::from_int(n),
                Some(Value::Str(s)) => DtColumnType::from_name(&s),
            }.ok_or_else(|| code("Invalid data table column type"))?;
            let nullable = int_arg(args, 3, 1, ctx)? != 0;
            i64::from(table_mut(ctx, &name)?.add_column_with_nullable(col, ty, nullable).map_err(code)?)
        }
        M::DtColumnExist | M::DtColumnRemove => {
            let col = str_arg(args, 1, ctx)?;
            let table = table_mut(ctx, &name)?;
            if id == M::DtColumnExist { table.column_type_int(&col).unwrap_or(0) } else { table.remove_column(&col) as i64 }
        }
        M::DtColumnLength => tables[&name].columns().len() as i64,
        M::DtColumnNames => {
            let names: Vec<_> = tables[&name].columns().iter().map(|col| col.name.clone()).collect();
            let count = names.len();
            if let Some(out) = arg(args, 1) {
                write_strings(array(Some(out), Some(ValueType::Str), true)?, names, ctx)?;
            } else {
                ctx.vars.as_mut()?.set_results_x(&names);
            }
            count as i64
        }
        M::DtRowLength => tables[&name].row_count() as i64,
        M::DtRowAdd => {
            let pairs = row_pairs(args, 1, ctx)?;
            table_mut(ctx, &name)?.add_row(&pairs).map_err(code)?
        }
        M::DtRowSet => {
            let row = int_arg(args, 1, 0, ctx)?;
            if !table_mut(ctx, &name)?.has_row_id(row) { return Ok(Value::Int(0)); }
            let pairs = row_pairs(args, 2, ctx)?;
            if table_mut(ctx, &name)?.set_row_by_id(row, &pairs).map_err(code)? { pairs.len() as i64 } else { 0 }
        }
        M::DtRowRemove => {
            let ids = if args.len() == 3 {
                let var = array(arg(args, 1), Some(ValueType::Int), false)?;
                let count = (int_arg(args, 2, 0, ctx)?.max(0) as usize).min(var_lengths(var, ctx)?[0]);
                (0..count).map(|i| get_var_int_at(var, &[i as i64], ctx)).collect::<Result<Vec<_>, _>>()?
            } else {
                vec![int_arg(args, 1, 0, ctx)?]
            };
            let table = table_mut(ctx, &name)?;
            ids.into_iter().filter(|&row| table.remove_row_by_id(row)).count() as i64
        }
        M::DtCellGet | M::DtCellGetS | M::DtCellIsNull | M::DtCellSet => {
            let row = int_arg(args, 1, 0, ctx)?;
            let col = str_arg(args, 2, ctx)?;
            if id == M::DtCellSet {
                let value = optional_cell(args, 3, ctx)?.unwrap_or(DtCell::Null);
                let by_id = int_arg(args, 4, 0, ctx)? != 0;
                match table_mut(ctx, &name)?.set_cell(row, &col, by_id, value) {
                    Ok(()) => 1,
                    Err(DtError::ReadOnlyId) => 0,
                    Err(DtError::InvalidType(_) | DtError::Constraint(_)) => -2,
                    Err(_) => -3,
                }
            } else {
                let by_id = int_arg(args, 3, 0, ctx)? != 0;
                let value = table_mut(ctx, &name)?.get_cell(row, &col, by_id);
                match id {
                    M::DtCellGet => if let Ok(DtCell::Int(n)) = value { *n } else { 0 },
                    M::DtCellGetS => return Ok(Value::Str(match value {
                        Ok(DtCell::Int(n)) => n.to_string(),
                        Ok(DtCell::Str(s)) => s.clone(),
                        _ => String::new(),
                    })),
                    _ => value.map_or(-2, |v| i64::from(*v == DtCell::Null)),
                }
            }
        }
        M::DtSelect => {
            let filter = arg(args, 1).map(|_| str_arg(args, 1, ctx)).transpose()?.unwrap_or_default();
            let sort = arg(args, 2).map(|_| str_arg(args, 2, ctx)).transpose()?.unwrap_or_default();
            let ids = table_mut(ctx, &name)?.select(&filter, &sort).map_err(code)?;
            if let Some(out) = arg(args, 3) {
                write_ints(array(Some(out), Some(ValueType::Int), true)?, &ids, ctx)?;
            } else {
                let result = ctx.vars.as_mut()?.int_1d_mut(emuera_data::VariableCode::RESULT);
                for (slot, &row) in result.iter_mut().skip(1).zip(&ids) { *slot = row; }
            }
            ids.len() as i64
        }
        M::DtToXml => {
            let (schema, data) = tables[&name].to_xml_pair();
            if let Some(Expr::Var(out)) = arg(args, 1) {
                set_var_str(out, schema, ctx)?;
            } else if let Some(slot) = ctx.vars.as_mut()?.str_1d_mut(emuera_data::VariableCode::RESULTS).get_mut(1) {
                *slot = Some(schema);
            }
            return Ok(Value::Str(data));
        }
        _ => unreachable!(),
    };
    Ok(Value::Int(result))
}

fn table_mut<'a>(ctx: &'a mut EvalContext<'_>, name: &str) -> Result<&'a mut EmDataTable, EmueraError> {
    ctx.vars.as_mut()?.em_ext.data_tables.get_mut(name).ok_or_else(|| code("Data table was released during argument evaluation"))
}
