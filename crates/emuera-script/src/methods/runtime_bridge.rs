use crate::ast::Expr;
use crate::eval::{eval_int, eval_str};
use crate::methods::id::BuiltinMethodId;
use crate::methods::{check_fixed_types, check_min_max, optional_arg, require_arg};
use crate::value::{EvalContext, Value, ValueType};
use emuera_core::{EmueraError, ScriptPosition, WarningLevel};

pub fn check_args(
    id: BuiltinMethodId,
    name: &str,
    args: &[Option<Expr>],
) -> Result<(), EmueraError> {
    match id {
        BuiltinMethodId::IsSkip
        | BuiltinMethodId::MouseSkip
        | BuiltinMethodId::MesSkip
        | BuiltinMethodId::GetColor
        | BuiltinMethodId::GetDefColor
        | BuiltinMethodId::GetFocusColor
        | BuiltinMethodId::GetBgColor
        | BuiltinMethodId::GetDefBgColor
        | BuiltinMethodId::GetStyle
        | BuiltinMethodId::GetFont
        | BuiltinMethodId::CurrentAlign
        | BuiltinMethodId::CurrentRedraw
        | BuiltinMethodId::LineIsEmpty
        | BuiltinMethodId::HtmlPopPrintingStr
        | BuiltinMethodId::ClientWidth
        | BuiltinMethodId::ClientHeight
        | BuiltinMethodId::MouseX
        | BuiltinMethodId::MouseY
        | BuiltinMethodId::IsActive
        | BuiltinMethodId::CbgClear
        | BuiltinMethodId::CbgClearButton => check_fixed_types(name, args, &[]),

        BuiltinMethodId::ChkFont | BuiltinMethodId::GetLineStr => {
            check_fixed_types(name, args, &[ValueType::Str])
        }

        BuiltinMethodId::HtmlGetPrintedStr => check_fixed_types(name, args, &[ValueType::Int]),

        // Phase 6/7 bridge methods: validate well-known signatures cleanly
        BuiltinMethodId::ChkData => check_fixed_types(name, args, &[ValueType::Int]),
        BuiltinMethodId::ChkCharaData => check_fixed_types(name, args, &[ValueType::Str]),
        BuiltinMethodId::FindCharaData => {
            check_min_max(name, args, 0, 1)?;
            if let Some(Some(_)) = args.first() {
                require_arg(name, args, 0, ValueType::Str)?;
            }
            Ok(())
        }
        BuiltinMethodId::GetKey
        | BuiltinMethodId::GetKeyTriggered
        | BuiltinMethodId::SetAnimeTimer
        | BuiltinMethodId::GCreated
        | BuiltinMethodId::GWidth
        | BuiltinMethodId::GHeight
        | BuiltinMethodId::GDispose => check_fixed_types(name, args, &[ValueType::Int]),

        BuiltinMethodId::SpriteCreated
        | BuiltinMethodId::SpriteWidth
        | BuiltinMethodId::SpriteHeight
        | BuiltinMethodId::SpritePosX
        | BuiltinMethodId::SpritePosY
        | BuiltinMethodId::SpriteDispose => check_fixed_types(name, args, &[ValueType::Str]),

        BuiltinMethodId::SpriteMove | BuiltinMethodId::SpriteSetPos => {
            check_fixed_types(name, args, &[ValueType::Str, ValueType::Int, ValueType::Int])
        }
        BuiltinMethodId::SpriteGetColor => {
            check_fixed_types(name, args, &[ValueType::Str, ValueType::Int, ValueType::Int])
        }
        BuiltinMethodId::GGetColor => {
            check_fixed_types(name, args, &[ValueType::Int, ValueType::Int, ValueType::Int])
        }
        BuiltinMethodId::GCreate => {
            check_fixed_types(name, args, &[ValueType::Int, ValueType::Int, ValueType::Int])
        }
        BuiltinMethodId::GCreateFromFile => {
            check_fixed_types(name, args, &[ValueType::Int, ValueType::Str])
        }
        BuiltinMethodId::GClear | BuiltinMethodId::GSetColor => {
            check_fixed_types(name, args, &[ValueType::Int, ValueType::Int])
        }
        BuiltinMethodId::GFillRectangle => check_fixed_types(
            name,
            args,
            &[
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
            ],
        ),
        BuiltinMethodId::GSetBrush | BuiltinMethodId::GSetPen => {
            check_min_max(name, args, 2, 3)?;
            require_arg(name, args, 0, ValueType::Int)?;
            require_arg(name, args, 1, ValueType::Int)?;
            optional_arg(name, args, 2, ValueType::Int)
        }
        BuiltinMethodId::GSetFont => {
            check_min_max(name, args, 3, 4)?;
            require_arg(name, args, 0, ValueType::Int)?;
            require_arg(name, args, 1, ValueType::Str)?;
            require_arg(name, args, 2, ValueType::Int)?;
            optional_arg(name, args, 3, ValueType::Int)
        }
        BuiltinMethodId::GDrawSprite => {
            check_min_max(name, args, 6, 7)?;
            require_arg(name, args, 0, ValueType::Int)?;
            require_arg(name, args, 1, ValueType::Str)?;
            for i in 2..6 {
                require_arg(name, args, i, ValueType::Int)?;
            }
            if let Some(Some(arg6)) = args.get(6) {
                let Expr::Var(v) = arg6 else {
                    return Err(EmueraError::code(format!(
                        "{name}関数の7番目の引数が変数ではありません"
                    )));
                };
                if v.value_type != ValueType::Int || v.dimensions == 0 {
                    return Err(EmueraError::code(format!(
                        "{name}関数の7番目の引数が数値配列変数ではありません"
                    )));
                }
            }
            Ok(())
        }
        BuiltinMethodId::GDrawG => {
            check_min_max(name, args, 10, 11)?;
            for i in 0..10 {
                require_arg(name, args, i, ValueType::Int)?;
            }
            if let Some(Some(arg10)) = args.get(10) {
                let Expr::Var(v) = arg10 else {
                    return Err(EmueraError::code(format!(
                        "{name}関数の11番目の引数が変数ではありません"
                    )));
                };
                if v.value_type != ValueType::Int || v.dimensions == 0 {
                    return Err(EmueraError::code(format!(
                        "{name}関数の11番目の引数が数値配列変数ではありません"
                    )));
                }
            }
            Ok(())
        }
        BuiltinMethodId::GDrawGWithMask => {
            check_min_max(name, args, 7, 7)?;
            for i in 0..7 {
                require_arg(name, args, i, ValueType::Int)?;
            }
            Ok(())
        }
        BuiltinMethodId::SpriteCreate => {
            check_min_max(name, args, 2, 6)?;
            require_arg(name, args, 0, ValueType::Str)?;
            require_arg(name, args, 1, ValueType::Int)?;
            for i in 2..6 {
                optional_arg(name, args, i, ValueType::Int)?;
            }
            Ok(())
        }
        BuiltinMethodId::SpriteAnimeCreate => {
            check_fixed_types(name, args, &[ValueType::Str, ValueType::Int, ValueType::Int])
        }
        BuiltinMethodId::SpriteAnimeAddFrame => check_fixed_types(
            name,
            args,
            &[
                ValueType::Str,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
            ],
        ),
        BuiltinMethodId::CbgSetG => check_fixed_types(
            name,
            args,
            &[ValueType::Int, ValueType::Int, ValueType::Int, ValueType::Int],
        ),
        BuiltinMethodId::CbgSetSprite => check_fixed_types(
            name,
            args,
            &[ValueType::Str, ValueType::Int, ValueType::Int, ValueType::Int],
        ),
        BuiltinMethodId::CbgSetBMapG => check_fixed_types(
            name,
            args,
            &[ValueType::Int, ValueType::Int, ValueType::Int, ValueType::Int],
        ),
        BuiltinMethodId::CbgSetButtonSprite => check_fixed_types(
            name,
            args,
            &[
                ValueType::Int,
                ValueType::Str,
                ValueType::Str,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
            ],
        ),
        BuiltinMethodId::CbgRemoveRange => {
            check_fixed_types(name, args, &[ValueType::Int, ValueType::Int])
        }
        BuiltinMethodId::CbgRemoveBMap => check_fixed_types(name, args, &[ValueType::Int]),
        BuiltinMethodId::GSave | BuiltinMethodId::GLoad => {
            check_fixed_types(name, args, &[ValueType::Int, ValueType::Int])
        }
        _ => Err(EmueraError::exe(format!(
            "runtime_bridge::check_args called with unknown method {name}"
        ))),
    }
}

pub fn eval(
    id: BuiltinMethodId,
    args: &[Option<Expr>],
    ctx: &mut EvalContext<'_>,
) -> Result<Value, EmueraError> {
    match id {
        BuiltinMethodId::ChkFont => {
            let font = eval_str(args[0].as_ref().unwrap(), ctx)?;
            Ok(Value::Int(ctx.console.chk_font(&font)))
        }
        BuiltinMethodId::IsSkip => Ok(Value::Int(i64::from(ctx.console.is_skip()))),
        BuiltinMethodId::MouseSkip => {
            ctx.diag.warn(
                "MOUSESKIP関数は非推奨です。MESSKIP関数を使用してください",
                ctx.position.clone(),
                WarningLevel::Warn,
            );
            Ok(Value::Int(i64::from(ctx.console.mouse_skip())))
        }
        BuiltinMethodId::MesSkip => Ok(Value::Int(i64::from(ctx.console.messkip()))),
        BuiltinMethodId::GetColor => Ok(Value::Int(ctx.console.color(ctx.config))),
        BuiltinMethodId::GetDefColor => Ok(Value::Int(ctx.console.def_color(ctx.config))),
        BuiltinMethodId::GetFocusColor => Ok(Value::Int(ctx.console.focus_color(ctx.config))),
        BuiltinMethodId::GetBgColor => Ok(Value::Int(ctx.console.bg_color(ctx.config))),
        BuiltinMethodId::GetDefBgColor => Ok(Value::Int(ctx.console.def_bg_color(ctx.config))),
        BuiltinMethodId::GetStyle => Ok(Value::Int(ctx.console.font_style())),
        BuiltinMethodId::GetFont => Ok(Value::Str(ctx.console.font(ctx.config))),
        BuiltinMethodId::CurrentAlign => Ok(Value::Str(ctx.console.current_align().to_string())),
        BuiltinMethodId::CurrentRedraw => Ok(Value::Int(ctx.console.current_redraw())),
        BuiltinMethodId::LineIsEmpty => Ok(Value::Int(i64::from(ctx.console.line_is_empty()))),
        BuiltinMethodId::GetLineStr => {
            let pat = eval_str(args[0].as_ref().unwrap(), ctx)?;
            Ok(Value::Str(ctx.console.get_st_bar(&pat, ctx.config)))
        }
        BuiltinMethodId::HtmlGetPrintedStr => {
            let line = eval_int(args[0].as_ref().unwrap(), ctx)?;
            Ok(Value::Str(ctx.console.html_get_printed_str(line)?))
        }
        BuiltinMethodId::HtmlPopPrintingStr => {
            Ok(Value::Str(ctx.console.html_pop_printing_str()?))
        }
        BuiltinMethodId::ClientWidth => Ok(Value::Int(ctx.console.client_width(ctx.config))),
        BuiltinMethodId::ClientHeight => Ok(Value::Int(ctx.console.client_height(ctx.config))),
        BuiltinMethodId::MouseX => Ok(Value::Int(ctx.console.mouse_x())),
        BuiltinMethodId::MouseY => Ok(Value::Int(ctx.console.mouse_y())),
        BuiltinMethodId::IsActive => Ok(Value::Int(i64::from(ctx.console.is_active()))),

        BuiltinMethodId::ChkData => {
            let slot = eval_int(args[0].as_ref().unwrap(), ctx)?;
            let (invoker, mut env) = ctx.split_user();
            let Some(invoker) = invoker else {
                return Err(not_impl_bridge(id, &env.position));
            };
            Ok(Value::Int(invoker.chk_data(slot, &mut env)?))
        }
        BuiltinMethodId::ChkCharaData => {
            let name = eval_str(args[0].as_ref().unwrap(), ctx)?;
            let (invoker, mut env) = ctx.split_user();
            let Some(invoker) = invoker else {
                return Err(not_impl_bridge(id, &env.position));
            };
            Ok(Value::Int(invoker.chk_chara_data(&name, &mut env)?))
        }
        BuiltinMethodId::FindCharaData => {
            let pattern = match args.first().and_then(|a| a.as_ref()) {
                Some(e) => eval_str(e, ctx)?,
                None => "*".to_string(),
            };
            let (invoker, mut env) = ctx.split_user();
            let Some(invoker) = invoker else {
                return Err(not_impl_bridge(id, &env.position));
            };
            Ok(Value::Int(invoker.find_chara_data(&pattern, &mut env)?))
        }

        _ => Err(not_impl_bridge(id, &ctx.position)),
    }
}

fn not_impl_bridge(id: BuiltinMethodId, position: &Option<ScriptPosition>) -> EmueraError {
    EmueraError::NotImpl {
        message: format!(
            "{}関数は現フェーズでは未実装です(Phase 6/7で実装予定)",
            id.canonical_name()
        ),
        position: position.clone(),
    }
}
