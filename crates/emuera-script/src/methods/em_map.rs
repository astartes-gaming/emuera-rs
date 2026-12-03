use emuera_core::EmueraError;
use emuera_data::em_ext::EmMap;
use crate::{ast::Expr, value::{EvalContext, Value, ValueType}};
use super::{id::BuiltinMethodId as M, check_min_max, require_arg};
use super::em_args::{arg, array, str_arg, int_arg, write_strings, code};

pub(super) fn check_args(id: M, name: &str, args: &[Option<Expr>]) -> Result<(), EmueraError> {
    use ValueType::{Int, Str};
    let max = match id {
        M::MapSet | M::MapGetKeys => 3,
        M::MapGet | M::MapHas | M::MapRemove | M::MapFromXml => 2,
        _ => 1,
    };
    check_min_max(name, args, if id == M::MapGetKeys { 1 } else { max }, max)?;
    require_arg(name, args, 0, Str)?;
    if id == M::MapGetKeys {
        if args.len() == 3 {
            array(arg(args, 1), Some(Str), true)?;
        }
        if args.len() > 1 {
            require_arg(name, args, args.len() - 1, Int)?;
        }
    } else {
        for i in 1..max {
            require_arg(name, args, i, Str)?;
        }
    }
    Ok(())
}

pub(super) fn eval(id: M, args: &[Option<Expr>], ctx: &mut EvalContext<'_>) -> Result<Value, EmueraError> {
    use std::collections::hash_map::Entry;
    let name = str_arg(args, 0, ctx)?;
    if id == M::MapGetKeys {
        let output = args.len() > 1 && int_arg(args, args.len() - 1, 0, ctx)? != 0;
        let keys = ctx.vars.em_ext.maps.get(&name).map_or_else(Vec::new, EmMap::keys);
        if args.len() == 3 {
            if output {
                ctx.vars.as_mut()?.set_result(keys.len() as i64);
                write_strings(array(arg(args, 1), Some(ValueType::Str), true)?, keys, ctx)?;
            }
            return Ok(Value::Str(String::new()));
        }
        if output {
            let vars = ctx.vars.as_mut()?;
            vars.set_result(keys.len() as i64);
            vars.set_results_x(&keys);
            return Ok(Value::Str(keys.into_iter().next().unwrap_or_default()));
        }
        return Ok(Value::Str(keys.join(",")));
    }
    let key = arg(args, 1).map(|_| str_arg(args, 1, ctx)).transpose()?.unwrap_or_default();
    let value = arg(args, 2).map(|_| str_arg(args, 2, ctx)).transpose()?.unwrap_or_default();
    let maps = &mut ctx.vars.as_mut()?.em_ext.maps;
    let result = match id {
        M::MapCreate => match maps.entry(name) {
            Entry::Occupied(_) => 0,
            Entry::Vacant(slot) => { slot.insert(EmMap::new()); 1 }
        },
        M::MapExist => i64::from(maps.contains_key(&name)),
        M::MapRelease => { maps.remove(&name); 1 }
        _ => {
            let Some(map) = maps.get_mut(&name) else {
                return Ok(match id {
                    M::MapGet | M::MapToXml => Value::Str(String::new()),
                    M::MapFromXml => Value::Int(0),
                    _ => Value::Int(-1),
                });
            };
            match id {
                M::MapGet => return Ok(Value::Str(map.get(&key).unwrap_or_default().to_owned())),
                M::MapHas => i64::from(map.has(&key)),
                M::MapSet => { map.set(key, value); 1 }
                M::MapRemove => { map.remove(&key); 1 }
                M::MapSize => map.len() as i64,
                M::MapClear => { map.clear(); 1 }
                M::MapToXml => return Ok(Value::Str(map.to_xml())),
                M::MapFromXml => { *map = EmMap::from_xml(&key).map_err(code)?; 1 }
                _ => unreachable!(),
            }
        }
    };
    Ok(Value::Int(result))
}
