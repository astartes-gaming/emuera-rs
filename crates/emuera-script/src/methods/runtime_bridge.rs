use crate::ast::{Expr, VariableRef};
use crate::eval::{eval_int, eval_str};
use crate::value::{ColorMatrix, GraphicsCall};
use crate::var_eval;
use crate::methods::id::BuiltinMethodId;
use crate::methods::{check_fixed_types, check_min_max, optional_arg, require_arg};
use crate::value::{EvalContext, Value, ValueType};
use emuera_core::{EmueraError, ScriptPosition, WarningLevel};
use emuera_data::{ConstantData, UserDefCharaArray, UserDefinedVarStorage, VariableCode, VariableData};

pub fn check_args(
    id: BuiltinMethodId,
    name: &str,
    args: &[Option<Expr>],
) -> Result<(), EmueraError> {
    match id {
        BuiltinMethodId::MouseB | BuiltinMethodId::GetTextBox => {
            check_fixed_types(name, args, &[])
        }
        BuiltinMethodId::SetTextBox => check_fixed_types(name, args, &[ValueType::Str]),
        BuiltinMethodId::FlowInput => {
            check_min_max(name, args, 1, 4)?;
            require_arg(name, args, 0, ValueType::Int)?;
            (1..args.len()).try_for_each(|i| optional_arg(name, args, i, ValueType::Int))
        }
        BuiltinMethodId::FlowInputs => {
            check_min_max(name, args, 1, 2)?;
            require_arg(name, args, 0, ValueType::Int)?;
            optional_arg(name, args, 1, ValueType::Str)
        }
        BuiltinMethodId::LlmReady | BuiltinMethodId::LlmLastError => {
            check_fixed_types(name, args, &[])
        }
        BuiltinMethodId::LlmCharaBrief => check_fixed_types(name, args, &[ValueType::Int]),
        BuiltinMethodId::LlmEscapeHtml | BuiltinMethodId::LlmHistoryCount => check_fixed_types(name, args, &[ValueType::Str]),
        BuiltinMethodId::LlmJsonInt | BuiltinMethodId::LlmJsonStr | BuiltinMethodId::LlmJsonBool => {
            check_min_max(name, args, 1, 2)?;
            require_arg(name, args, 0, ValueType::Str)?;
            optional_arg(name, args, 1, id.return_type())
        }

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
        BuiltinMethodId::GClear | BuiltinMethodId::GSetBrush => {
            check_fixed_types(name, args, &[ValueType::Int, ValueType::Int])
        }
        BuiltinMethodId::GSetColor => check_fixed_types(
            name,
            args,
            &[ValueType::Int, ValueType::Int, ValueType::Int, ValueType::Int],
        ),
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
        BuiltinMethodId::GSetPen => {
            check_fixed_types(name, args, &[ValueType::Int, ValueType::Int, ValueType::Int])
        }
        BuiltinMethodId::GSetFont => {
            check_arg_counts(name, args, &[3, 4])?;
            require_arg(name, args, 0, ValueType::Int)?;
            require_arg(name, args, 1, ValueType::Str)?;
            (2..args.len()).try_for_each(|i| require_arg(name, args, i, ValueType::Int))
        }
        BuiltinMethodId::GDrawText => {
            check_arg_counts(name, args, &[2, 4])?;
            require_arg(name, args, 0, ValueType::Int)?;
            require_arg(name, args, 1, ValueType::Str)?;
            (2..args.len()).try_for_each(|i| require_arg(name, args, i, ValueType::Int))
        }
        BuiltinMethodId::GDrawLine => check_fixed_types(name, args, &[ValueType::Int; 5]),
        BuiltinMethodId::GDashStyle => check_fixed_types(name, args, &[ValueType::Int; 3]),
        BuiltinMethodId::GDrawGWithRotate => {
            check_arg_counts(name, args, &[3, 5])?;
            (0..args.len()).try_for_each(|i| require_arg(name, args, i, ValueType::Int))
        }
        BuiltinMethodId::GGetFont
        | BuiltinMethodId::GGetFontSize
        | BuiltinMethodId::GGetFontStyle
        | BuiltinMethodId::GGetPen
        | BuiltinMethodId::GGetPenWidth
        | BuiltinMethodId::GGetBrush => check_fixed_types(name, args, &[ValueType::Int]),
        BuiltinMethodId::GGetTextSize => {
            check_arg_counts(name, args, &[3, 4])?;
            require_arg(name, args, 0, ValueType::Str)?;
            require_arg(name, args, 1, ValueType::Str)?;
            (2..args.len()).try_for_each(|i| require_arg(name, args, i, ValueType::Int))
        }
        BuiltinMethodId::SpriteDisposeAll => {
            check_arg_counts(name, args, &[0, 1])?;
            (0..args.len()).try_for_each(|i| require_arg(name, args, i, ValueType::Int))
        }
        BuiltinMethodId::ExistSound => check_fixed_types(name, args, &[ValueType::Str]),
        BuiltinMethodId::GDrawSprite => {
            check_arg_counts(name, args, &[2, 4, 6, 7])?;
            require_arg(name, args, 0, ValueType::Int)?;
            require_arg(name, args, 1, ValueType::Str)?;
            for i in 2..args.len().min(6) {
                require_arg(name, args, i, ValueType::Int)?;
            }
            if args.len() == 7 {
                check_matrix_var_arg(name, args, 6)?;
            }
            Ok(())
        }
        BuiltinMethodId::GDrawG => {
            check_min_max(name, args, 10, 11)?;
            for i in 0..10 {
                require_arg(name, args, i, ValueType::Int)?;
            }
            if args.len() == 11 {
                check_matrix_var_arg(name, args, 10)?;
            }
            Ok(())
        }
        BuiltinMethodId::GDrawGWithMask => check_fixed_types(name, args, &[ValueType::Int; 5]),
        BuiltinMethodId::SpriteCreate => {
            check_arg_counts(name, args, &[2, 6])?;
            require_arg(name, args, 0, ValueType::Str)?;
            for i in 1..args.len() {
                require_arg(name, args, i, ValueType::Int)?;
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
        BuiltinMethodId::CbgSetBMapG => check_fixed_types(name, args, &[ValueType::Int]),
        BuiltinMethodId::CbgSetButtonSprite => {
            check_min_max(name, args, 6, 7)?;
            let types = [
                ValueType::Int,
                ValueType::Str,
                ValueType::Str,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
                ValueType::Str,
            ];
            for (i, ty) in types.iter().enumerate().take(args.len()) {
                require_arg(name, args, i, *ty)?;
            }
            Ok(())
        }
        BuiltinMethodId::CbgRemoveRange => {
            check_fixed_types(name, args, &[ValueType::Int, ValueType::Int])
        }
        BuiltinMethodId::CbgRemoveBMap => check_fixed_types(name, args, &[]),
        BuiltinMethodId::GSave | BuiltinMethodId::GLoad => {
            check_fixed_types(name, args, &[ValueType::Int, ValueType::Int])
        }
        _ => Err(EmueraError::exe(format!(
            "runtime_bridge::check_args called with unknown method {name}"
        ))),
    }
}

fn check_arg_counts(
    name: &str,
    args: &[Option<Expr>],
    allowed: &[usize],
) -> Result<(), EmueraError> {
    if allowed.contains(&args.len()) {
        return Ok(());
    }
    let list = allowed
        .iter()
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join("または");
    Err(EmueraError::code(format!(
        "{name}関数の引数の数が正しくありません({list}個必要ですが{}個指定されています)",
        args.len()
    )))
}

fn check_matrix_var_arg(name: &str, args: &[Option<Expr>], idx: usize) -> Result<(), EmueraError> {
    let Some(Some(arg)) = args.get(idx) else {
        return Err(EmueraError::code(format!(
            "{name}関数の{}番目の引数は省略できません",
            idx + 1
        )));
    };
    let Expr::Var(v) = arg else {
        return Err(EmueraError::code(format!(
            "{name}関数の{}番目の引数が変数ではありません",
            idx + 1
        )));
    };
    if v.value_type != ValueType::Int || !(v.dimensions == 2 || v.dimensions == 3) {
        return Err(EmueraError::code(format!(
            "{name}関数の{}番目の引数が2次元または3次元の数値配列変数ではありません",
            idx + 1
        )));
    }
    Ok(())
}

/// Reads a 5x5 color matrix (`cm[x][y] = value / 256.0`) from a 2D/3D Int array (`ReadColormatrix`).
pub fn read_color_matrix(
    name: &str,
    var: &VariableRef,
    ctx: &mut EvalContext<'_>,
) -> Result<ColorMatrix, EmueraError> {
    let indices = var_eval::eval_var_indices(var, ctx)?;
    let lengths = var_eval::var_lengths(var, ctx)?;
    let bad = || EmueraError::code(format!("{name}関数のカラーマトリクス配列の範囲が不正です"));
    let prefix: Vec<i64>;
    let (e1, e2): (i64, i64);
    let (dim0, dim1): (usize, usize);
    match (var.is_chara, var.dimensions) {
        (true, 2) => {
            if indices.len() != 3 || lengths.len() < 2 {
                return Err(bad());
            }
            var_eval::check_single_index(var, 0, indices[0], ctx)?;
            prefix = vec![indices[0]];
            (e1, e2) = (indices[1], indices[2]);
            (dim0, dim1) = (lengths[0], lengths[1]);
        }
        (false, 2) => {
            if indices.len() != 2 || lengths.len() < 2 {
                return Err(bad());
            }
            prefix = Vec::new();
            (e1, e2) = (indices[0], indices[1]);
            (dim0, dim1) = (lengths[0], lengths[1]);
        }
        (false, 3) => {
            if indices.len() != 3 || lengths.len() < 3 {
                return Err(bad());
            }
            if indices[0] < 0 || indices[0] as usize >= lengths[0] {
                return Err(bad());
            }
            prefix = vec![indices[0]];
            (e1, e2) = (indices[1], indices[2]);
            (dim0, dim1) = (lengths[1], lengths[2]);
        }
        (true, 3) => {
            return Err(EmueraError::NotImpl {
                message: format!("{name}関数は3次元キャラ配列のカラーマトリクスに対応していません"),
                position: ctx.position.cloned(),
            });
        }
        _ => return Err(bad()),
    }
    // For 3D globals `dim0`/`dim1` are the 2nd and 3rd dimension lengths (the 1st was checked above).
    // For 2D arrays `dim0`/`dim1` are the two dimension lengths.
    if e1 < 0 || e2 < 0 || e1 as usize + 5 > dim0 || e2 as usize + 5 > dim1 {
        return Err(bad());
    }
    let mut cm = [[0f32; 5]; 5];
    for (x, row) in cm.iter_mut().enumerate() {
        for (y, cell) in row.iter_mut().enumerate() {
            let mut idx = prefix.clone();
            idx.push(e1 + x as i64);
            idx.push(e2 + y as i64);
            *cell = var_eval::get_var_int_at(var, &idx, ctx)? as f32 / 256.0;
        }
    }
    Ok(cm)
}

fn arg_int(args: &[Option<Expr>], i: usize, ctx: &mut EvalContext<'_>) -> Result<i64, EmueraError> {
    match args.get(i).and_then(|a| a.as_ref()) {
        Some(e) => eval_int(e, ctx),
        None => Err(EmueraError::code(format!("{}番目の引数は省略できません", i + 1))),
    }
}

fn arg_str(
    args: &[Option<Expr>],
    i: usize,
    ctx: &mut EvalContext<'_>,
) -> Result<String, EmueraError> {
    match args.get(i).and_then(|a| a.as_ref()) {
        Some(e) => eval_str(e, ctx),
        None => Err(EmueraError::code(format!("{}番目の引数は省略できません", i + 1))),
    }
}

fn arg_matrix(
    id: BuiltinMethodId,
    args: &[Option<Expr>],
    i: usize,
    ctx: &mut EvalContext<'_>,
) -> Result<Option<ColorMatrix>, EmueraError> {
    match args.get(i).and_then(|a| a.as_ref()) {
        Some(Expr::Var(v)) => Ok(Some(read_color_matrix(id.canonical_name(), v, ctx)?)),
        Some(_) => Err(EmueraError::code(format!(
            "{}関数の{}番目の引数が変数ではありません",
            id.canonical_name(),
            i + 1
        ))),
        None => Ok(None),
    }
}

fn build_graphics_call(
    id: BuiltinMethodId,
    args: &[Option<Expr>],
    ctx: &mut EvalContext<'_>,
) -> Result<GraphicsCall, EmueraError> {
    use BuiltinMethodId as M;
    use GraphicsCall as G;
    macro_rules! i {
        ($n:expr) => {
            arg_int(args, $n, ctx)?
        };
    }
    macro_rules! s {
        ($n:expr) => {
            arg_str(args, $n, ctx)?
        };
    }
    Ok(match id {
        M::GCreated => G::GCreated { id: i!(0) },
        M::GCreate => G::GCreate { id: i!(0), width: i!(1), height: i!(2) },
        M::GCreateFromFile => G::GCreateFromFile { id: i!(0), path: s!(1) },
        M::GDispose => G::GDispose { id: i!(0) },
        M::GWidth => G::GWidth { id: i!(0) },
        M::GHeight => G::GHeight { id: i!(0) },
        M::GClear => G::GClear { id: i!(0), argb: i!(1) },
        M::GFillRectangle => G::GFillRectangle { id: i!(0), x: i!(1), y: i!(2), w: i!(3), h: i!(4) },
        M::GSetColor => G::GSetColor { id: i!(0), argb: i!(1), x: i!(2), y: i!(3) },
        M::GGetColor => G::GGetColor { id: i!(0), x: i!(1), y: i!(2) },
        M::GSetBrush => G::GSetBrush { id: i!(0), argb: i!(1) },
        M::GSetFont => G::GSetFont {
            id: i!(0),
            name: s!(1),
            size: i!(2),
            style: if args.len() > 3 { i!(3) } else { 0 },
        },
        M::GDrawText => G::GDrawText {
            id: i!(0),
            text: s!(1),
            x: if args.len() > 2 { i!(2) } else { 0 },
            y: if args.len() > 3 { i!(3) } else { 0 },
        },
        M::GDrawLine => G::GDrawLine { id: i!(0), x0: i!(1), y0: i!(2), x1: i!(3), y1: i!(4) },
        M::GDashStyle => G::GDashStyle { id: i!(0), style: i!(1), cap: i!(2) },
        M::GDrawGWithRotate => G::GDrawGWithRotate {
            id: i!(0),
            src_id: i!(1),
            angle: i!(2),
            x: if args.len() > 3 { Some(i!(3)) } else { None },
            y: if args.len() > 4 { Some(i!(4)) } else { None },
        },
        M::GGetFontSize => G::GGetFontSize { id: i!(0) },
        M::GGetFontStyle => G::GGetFontStyle { id: i!(0) },
        M::GGetPen => G::GGetPen { id: i!(0) },
        M::GGetPenWidth => G::GGetPenWidth { id: i!(0) },
        M::GGetBrush => G::GGetBrush { id: i!(0) },
        M::SpriteDisposeAll => G::SpriteDisposeAll { include_csv: args.first().is_some_and(Option::is_some) && i!(0) != 0 },
        M::GSetPen => G::GSetPen { id: i!(0), argb: i!(1), width: i!(2) },
        M::GDrawSprite => {
            let gid = i!(0);
            let name = s!(1);
            let (x, y) = if args.len() >= 4 { (i!(2), i!(3)) } else { (0, 0) };
            let size = if args.len() >= 6 { Some((i!(4), i!(5))) } else { None };
            let color_matrix = if args.len() >= 7 { arg_matrix(id, args, 6, ctx)? } else { None };
            G::GDrawSprite { id: gid, name, x, y, size, color_matrix }
        }
        M::GDrawG => {
            let gid = i!(0);
            let src_id = i!(1);
            let (dest_x, dest_y, dest_w, dest_h) = (i!(2), i!(3), i!(4), i!(5));
            let (src_x, src_y, src_w, src_h) = (i!(6), i!(7), i!(8), i!(9));
            let color_matrix = if args.len() >= 11 { arg_matrix(id, args, 10, ctx)? } else { None };
            G::GDrawG {
                id: gid,
                src_id,
                dest_x,
                dest_y,
                dest_w,
                dest_h,
                src_x,
                src_y,
                src_w,
                src_h,
                color_matrix,
            }
        }
        M::GDrawGWithMask => {
            G::GDrawGWithMask { id: i!(0), src_id: i!(1), mask_id: i!(2), dest_x: i!(3), dest_y: i!(4) }
        }
        M::GSave => G::GSave { id: i!(0), file_no: i!(1) },
        M::GLoad => G::GLoad { id: i!(0), file_no: i!(1) },
        M::SpriteCreate => {
            let name = s!(0);
            let gid = i!(1);
            let rect = if args.len() >= 6 { Some((i!(2), i!(3), i!(4), i!(5))) } else { None };
            G::SpriteCreate { name, gid, rect }
        }
        M::SpriteCreated => G::SpriteCreated { name: s!(0) },
        M::SpriteDispose => G::SpriteDispose { name: s!(0) },
        M::SpriteWidth => G::SpriteWidth { name: s!(0) },
        M::SpriteHeight => G::SpriteHeight { name: s!(0) },
        M::SpritePosX => G::SpritePosX { name: s!(0) },
        M::SpritePosY => G::SpritePosY { name: s!(0) },
        M::SpriteMove => G::SpriteMove { name: s!(0), x: i!(1), y: i!(2) },
        M::SpriteSetPos => G::SpriteSetPos { name: s!(0), x: i!(1), y: i!(2) },
        M::SpriteGetColor => G::SpriteGetColor { name: s!(0), x: i!(1), y: i!(2) },
        M::SpriteAnimeCreate => G::SpriteAnimeCreate { name: s!(0), width: i!(1), height: i!(2) },
        M::SpriteAnimeAddFrame => G::SpriteAnimeAddFrame {
            name: s!(0),
            gid: i!(1),
            x: i!(2),
            y: i!(3),
            w: i!(4),
            h: i!(5),
            offset_x: i!(6),
            offset_y: i!(7),
            delay: i!(8),
        },
        M::CbgSetG => G::CbgSetG { gid: i!(0), x: i!(1), y: i!(2), zdepth: i!(3) },
        M::CbgSetSprite => G::CbgSetSprite { name: s!(0), x: i!(1), y: i!(2), zdepth: i!(3) },
        M::CbgSetBMapG => G::CbgSetBMapG { gid: i!(0) },
        M::CbgSetButtonSprite => {
            let button = i!(0);
            let img_n = s!(1);
            let img_b = s!(2);
            let (x, y, zdepth) = (i!(3), i!(4), i!(5));
            let tooltip = if args.len() >= 7 { Some(s!(6)) } else { None };
            G::CbgSetButtonSprite { button, img_n, img_b, x, y, zdepth, tooltip }
        }
        M::CbgClear => G::CbgClear,
        M::CbgClearButton => G::CbgClearButton,
        M::CbgRemoveRange => G::CbgRemoveRange { zmin: i!(0), zmax: i!(1) },
        M::CbgRemoveBMap => G::CbgRemoveBMap,
        _ => return Err(not_impl_bridge(id, &ctx.position)),
    })
}

pub fn format_chara_brief(constant: &ConstantData, vars: &VariableData, chara_id: i64) -> String {
    let Some(exposure) = &vars.llm_chara_exposure else { return String::new() };
    let Ok(index) = usize::try_from(chara_id) else { return String::new() };
    let norm_var = |name: &str| crate::ident::normalize_key(name, exposure.ignore_case);
    let Some(chara) = vars.characters.get(index) else { return String::new() };
    let mut brief: String = if chara.callname().is_empty() { chara.name() } else { chara.callname() }
        .chars().take(800).collect();
    for (table, name) in &exposure.allowed_vars {
        if brief.chars().count() == 800 {
            break;
        }
        let Some(code) = VariableCode::from_name(table, true) else { continue };
        let value = if matches!(code, VariableCode::NAME | VariableCode::CALLNAME) {
            continue;
        } else if let Some(i) = constant.try_keyword_to_int(code, name, -1)
            .or_else(|| name.parse().ok()).and_then(|i| usize::try_from(i).ok())
        {
            let slot = code.slot_index();
            match (code.is_chara(), code.is_str()) {
                (true, false) => chara.data_integer_array.get(slot).and_then(|v| v.get(i)).map(i64::to_string),
                (true, true) => chara.data_string_array.get(slot).and_then(|v| v.get(i)).map(|s| s.as_deref().unwrap_or("").to_owned()),
                (false, false) => vars.data_integer_array.get(slot).and_then(|v| v.get(i)).map(i64::to_string),
                (false, true) => vars.data_string_array.get(slot).and_then(|v| v.get(i)).map(|s| s.as_deref().unwrap_or("").to_owned()),
            }
        } else {
            match (code, vars.user_def_storage.get(&norm_var(name))) {
                (VariableCode::GLOBAL, Some(UserDefinedVarStorage::Int1D(v))) => v.first().map(i64::to_string),
                (VariableCode::GLOBALS, Some(UserDefinedVarStorage::Str1D(v))) => v.first().map(|s| s.as_deref().unwrap_or("").to_owned()),
                (VariableCode::CFLAG | VariableCode::CSTR, _) => vars.user_def_chara_defs.iter()
                    .position(|def| norm_var(&def.name) == norm_var(name) && def.is_str == code.is_str())
                    .and_then(|slot| chara.user_def_vars.get(slot))
                    .and_then(|storage| match storage {
                        UserDefCharaArray::Int1D(v) => v.first().map(i64::to_string),
                        UserDefCharaArray::Str1D(v) => v.first().map(|s| s.as_deref().unwrap_or("").to_owned()),
                        UserDefCharaArray::Int2D(v) => v.get(0, 0).map(i64::to_string),
                        UserDefCharaArray::Str2D(v) => v.get(0, 0).map(|s| s.as_deref().unwrap_or("").to_owned()),
                    }),
                _ => None,
            }
        };
        if let Some(value) = value {
            let remaining = 800 - brief.chars().count();
            brief.extend(" ".chars().chain(name.chars()).chain("=".chars()).chain(value.chars()).take(remaining));
        }
    }
    brief
}

pub fn eval(
    id: BuiltinMethodId,
    args: &[Option<Expr>],
    ctx: &mut EvalContext<'_>,
) -> Result<Value, EmueraError> {
    match id {
        BuiltinMethodId::MouseB => Ok(Value::Str(ctx.console.mouse_b())),
        BuiltinMethodId::GetTextBox => Ok(Value::Str(ctx.console.get_text_box())),
        BuiltinMethodId::SetTextBox => {
            let text = arg_str(args, 0, ctx)?;
            ctx.console.set_text_box(&text);
            Ok(Value::Int(1))
        }
        BuiltinMethodId::FlowInput => {
            let default = arg_int(args, 0, ctx)?;
            let mut optional_bool = |i: usize| {
                args.get(i)
                    .and_then(Option::as_ref)
                    .map(|expr| eval_int(expr, ctx).map(|value| value != 0))
                    .transpose()
            };
            let mouse = optional_bool(1)?;
            let can_skip = optional_bool(2)?;
            let force_skip = optional_bool(3)?;
            ctx.console.set_flow_input(default, mouse, can_skip, force_skip);
            Ok(Value::Int(0))
        }
        BuiltinMethodId::FlowInputs => {
            let enable = arg_int(args, 0, ctx)? != 0;
            let default = args.get(1)
                .and_then(Option::as_ref)
                .map(|expr| eval_str(expr, ctx))
                .transpose()?;
            ctx.console.set_flow_inputs(enable, default.as_deref());
            Ok(Value::Int(0))
        }
        BuiltinMethodId::LlmReady => Ok(Value::Int(ctx.console.llm_ready())),
        BuiltinMethodId::LlmLastError => Ok(Value::Str(ctx.console.llm_last_error())),
        BuiltinMethodId::LlmHistoryCount => {
            let thread = arg_str(args, 0, ctx)?;
            Ok(Value::Int(ctx.console.llm_history_count(&thread)))
        }
        BuiltinMethodId::LlmCharaBrief => {
            let chara_id = arg_int(args, 0, ctx)?;
            Ok(Value::Str(format_chara_brief(ctx.constant, ctx.vars, chara_id)))
        }
        BuiltinMethodId::LlmJsonInt | BuiltinMethodId::LlmJsonBool => {
            let field = arg_str(args, 0, ctx)?;
            let default = match args.get(1).and_then(Option::as_ref) {
                Some(expr) => eval_int(expr, ctx)?,
                None => 0,
            };
            let value = if id == BuiltinMethodId::LlmJsonInt {
                ctx.console.llm_json_int(&field, default)
            } else {
                ctx.console.llm_json_bool(&field, default)
            };
            Ok(Value::Int(value))
        }
        BuiltinMethodId::LlmJsonStr => {
            let field = arg_str(args, 0, ctx)?;
            let default = match args.get(1).and_then(Option::as_ref) {
                Some(expr) => eval_str(expr, ctx)?,
                None => String::new(),
            };
            Ok(Value::Str(ctx.console.llm_json_str(&field, &default)))
        }
        BuiltinMethodId::LlmEscapeHtml => {
            let text = arg_str(args, 0, ctx)?;
            let escaped = super::string::html_escape(&text);
            Ok(Value::Str(escaped.replace("&apos;", "&#39;")))
        }
        BuiltinMethodId::ChkFont => {
            let font = eval_str(args[0].as_ref().unwrap(), ctx)?;
            Ok(Value::Int(ctx.console.chk_font(&font)))
        }
        BuiltinMethodId::IsSkip => Ok(Value::Int(i64::from(ctx.console.is_skip()))),
        BuiltinMethodId::MouseSkip => {
            ctx.diag.warn(
                "MOUSESKIP関数は非推奨です。MESSKIP関数を使用してください",
                ctx.position.cloned(),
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

        BuiltinMethodId::GetKey => {
            let vk = eval_int(args[0].as_ref().unwrap(), ctx)?;
            Ok(Value::Int(ctx.console.get_key(vk)))
        }
        BuiltinMethodId::GetKeyTriggered => {
            let vk = eval_int(args[0].as_ref().unwrap(), ctx)?;
            Ok(Value::Int(ctx.console.get_key_triggered(vk)))
        }
        BuiltinMethodId::SetAnimeTimer => {
            let ms = eval_int(args[0].as_ref().unwrap(), ctx)?;
            if ms < i64::from(i32::MIN) || ms > i64::from(i16::MAX) {
                return Err(EmueraError::code(format!(
                    "SETANIMETIMER関数の引数({ms})が範囲外です(-2147483648～32767)"
                )));
            }
            ctx.console.set_anime_timer(ms as i32);
            Ok(Value::Int(1))
        }

        BuiltinMethodId::GGetFont => {
            let gid = arg_int(args, 0, ctx)?;
            Ok(Value::Str(ctx.user_methods.as_deref().map(|u| u.graphics_font_name(gid)).unwrap_or_default()))
        }
        BuiltinMethodId::GGetTextSize => {
            // Width is the return value (RESULT); the height goes to RESULT:1.
            let text = arg_str(args, 0, ctx)?;
            let font = arg_str(args, 1, ctx)?;
            let size = arg_int(args, 2, ctx)?;
            let style = if args.len() > 3 { arg_int(args, 3, ctx)? } else { 0 };
            let (invoker, mut env) = ctx.split_user();
            let Some(invoker) = invoker else {
                return Err(not_impl_bridge(id, &env.position));
            };
            let mk = |height| GraphicsCall::GTextSize { text: text.clone(), font: font.clone(), size, style, height };
            let width = invoker.call_graphics(mk(false), &mut env)?;
            let height = invoker.call_graphics(mk(true), &mut env)?;
            ctx.vars.set_result_x(&[width, height]);
            Ok(Value::Int(width))
        }
        BuiltinMethodId::ExistSound => {
            let file = arg_str(args, 0, ctx)?;
            let exists = crate::methods::reflect::game_relative_path(ctx, &format!("sound/{file}"))
                .is_some_and(|p| p.is_file());
            Ok(Value::Int(i64::from(exists)))
        }
        _ => {
            let call = build_graphics_call(id, args, ctx)?;
            let (invoker, mut env) = ctx.split_user();
            let Some(invoker) = invoker else {
                return Err(not_impl_bridge(id, &env.position));
            };
            Ok(Value::Int(invoker.call_graphics(call, &mut env)?))
        }
    }
}

fn not_impl_bridge(id: BuiltinMethodId, position: &Option<&ScriptPosition>) -> EmueraError {
    EmueraError::NotImpl {
        message: format!(
            "{}関数は現フェーズでは未実装です(Phase 6/7で実装予定)",
            id.canonical_name()
        ),
        position: position.cloned(),
    }
}
