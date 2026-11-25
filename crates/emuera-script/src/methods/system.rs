use crate::ast::Expr;
use crate::eval::{eval_int, eval_str};
use crate::methods::id::BuiltinMethodId;
use crate::methods::{check_fixed_types, check_min_max, optional_arg, require_arg};
use crate::value::{EvalContext, Value, ValueType};
use chrono::{Datelike, Local, NaiveDate, Timelike};
use emuera_core::{EmueraError, ErbConfigValue, encode_era_str, read_era_file};
use std::path::PathBuf;

pub fn check_args(
    id: BuiltinMethodId,
    name: &str,
    args: &[Option<Expr>],
) -> Result<(), EmueraError> {
    match id {
        BuiltinMethodId::PrintCPerLine
        | BuiltinMethodId::PrintCLength
        | BuiltinMethodId::SaveNos
        | BuiltinMethodId::GetTime
        | BuiltinMethodId::GetTimes
        | BuiltinMethodId::GetMillisecond
        | BuiltinMethodId::GetSecond => check_fixed_types(name, args, &[]),

        BuiltinMethodId::GetConfig
        | BuiltinMethodId::GetConfigS
        | BuiltinMethodId::ColorFromName => check_fixed_types(name, args, &[ValueType::Str]),

        BuiltinMethodId::ColorFromRgb => {
            check_fixed_types(name, args, &[ValueType::Int, ValueType::Int, ValueType::Int])
        }

        BuiltinMethodId::SaveText => {
            check_min_max(name, args, 2, 4)?;
            require_arg(name, args, 0, ValueType::Str)?;
            require_arg(name, args, 1, ValueType::Int)?;
            optional_arg(name, args, 2, ValueType::Int)?;
            optional_arg(name, args, 3, ValueType::Int)
        }
        BuiltinMethodId::LoadText => check_fixed_types(name, args, &[ValueType::Int]),

        _ => Err(EmueraError::exe(format!(
            "system::check_args called with non-system method {name}"
        ))),
    }
}

pub fn eval(
    id: BuiltinMethodId,
    args: &[Option<Expr>],
    ctx: &mut EvalContext<'_>,
) -> Result<Value, EmueraError> {
    match id {
        BuiltinMethodId::PrintCPerLine => Ok(Value::Int(i64::from(ctx.config.print_c_per_line))),
        BuiltinMethodId::PrintCLength => Ok(Value::Int(i64::from(ctx.config.print_c_length))),
        BuiltinMethodId::SaveNos => Ok(Value::Int(i64::from(ctx.config.save_data_nos))),
        BuiltinMethodId::GetTime => {
            let now = Local::now();
            let packed = i64::from(now.year()) * 10_000_000_000_000
                + i64::from(now.month()) * 100_000_000_000
                + i64::from(now.day()) * 1_000_000_000
                + i64::from(now.hour()) * 10_000_000
                + i64::from(now.minute()) * 100_000
                + i64::from(now.second()) * 1000
                + i64::from(now.timestamp_subsec_millis().min(999));
            Ok(Value::Int(packed))
        }
        BuiltinMethodId::GetTimes => {
            let now = Local::now();
            Ok(Value::Str(format!(
                "{:04}/{:02}/{:02} {:02}:{:02}:{:02}",
                now.year(),
                now.month(),
                now.day(),
                now.hour(),
                now.minute(),
                now.second()
            )))
        }
        BuiltinMethodId::GetMillisecond => Ok(Value::Int(ticks_since_0001().num_milliseconds())),
        BuiltinMethodId::GetSecond => Ok(Value::Int(ticks_since_0001().num_seconds())),
        BuiltinMethodId::GetConfig => {
            let key = eval_str(args[0].as_ref().unwrap(), ctx)?;
            match ctx.config.get_config_in_erb(ctx.replace, &key) {
                Ok(ErbConfigValue::Int(v)) => Ok(Value::Int(v)),
                Ok(ErbConfigValue::Str(_)) => Err(EmueraError::code(format!(
                    "コンフィグ\"{key}\"は整数型ではありません"
                ))),
                Err(msg) => Err(EmueraError::code(msg)),
            }
        }
        BuiltinMethodId::GetConfigS => {
            let key = eval_str(args[0].as_ref().unwrap(), ctx)?;
            match ctx.config.get_config_in_erb(ctx.replace, &key) {
                Ok(ErbConfigValue::Str(s)) => Ok(Value::Str(s)),
                Ok(ErbConfigValue::Int(_)) => Err(EmueraError::code(format!(
                    "コンフィグ\"{key}\"は文字列型ではありません"
                ))),
                Err(msg) => Err(EmueraError::code(msg)),
            }
        }
        BuiltinMethodId::ColorFromRgb => {
            let r = eval_int(args[0].as_ref().unwrap(), ctx)?;
            let g = eval_int(args[1].as_ref().unwrap(), ctx)?;
            let b = eval_int(args[2].as_ref().unwrap(), ctx)?;
            if !(0..=255).contains(&r) || !(0..=255).contains(&g) || !(0..=255).contains(&b) {
                return Err(EmueraError::code(
                    "COLOR_FROMRGB関数の引数は0から255の間で指定してください",
                ));
            }
            Ok(Value::Int((r << 16) | (g << 8) | b))
        }
        BuiltinMethodId::ColorFromName => {
            let name = eval_str(args[0].as_ref().unwrap(), ctx)?;
            if name.eq_ignore_ascii_case("transparent") {
                return Err(EmueraError::code(
                    "COLOR_FROMNAME関数にTransparentを指定することはできません",
                ));
            }
            let Some(rgb) = lookup_named_color(&name) else {
                return Err(EmueraError::code(format!(
                    "色名\"{name}\"を解釈できません"
                )));
            };
            Ok(Value::Int(i64::from(rgb)))
        }
        BuiltinMethodId::SaveText => {
            let text = eval_str(args[0].as_ref().unwrap(), ctx)?;
            let no = eval_int(args[1].as_ref().unwrap(), ctx)?;
            let force = opt_int(args, 2, ctx)?.unwrap_or(0) != 0;
            let force_utf8 = opt_int(args, 3, ctx)?.unwrap_or(0) != 0;
            let path = resolve_text_file_path(no, ctx)?;
            if !force && path.exists() {
                return Ok(Value::Int(0));
            }
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let use_utf8 = force_utf8 || ctx.config.system_save_in_utf8;
            let bytes = encode_era_str(&text, use_utf8, ctx.config.use_language);
            match std::fs::write(&path, bytes) {
                Ok(()) => Ok(Value::Int(1)),
                Err(_) => Ok(Value::Int(0)),
            }
        }
        BuiltinMethodId::LoadText => {
            let no = eval_int(args[0].as_ref().unwrap(), ctx)?;
            let path = resolve_text_file_path(no, ctx)?;
            if !path.exists() {
                return Ok(Value::Str(String::new()));
            }
            let text = read_era_file(&path, ctx.config.use_language)?;
            // Private mod v15: normalize CRLF to LF on LOADTEXT
            Ok(Value::Str(text.replace('\r', "")))
        }
        _ => Err(EmueraError::exe("system::eval called with non-system method")),
    }
}

fn ticks_since_0001() -> chrono::TimeDelta {
    let now = Local::now().naive_local();
    let epoch = NaiveDate::from_ymd_opt(1, 1, 1)
        .unwrap()
        .and_hms_opt(0, 0, 0)
        .unwrap();
    now.signed_duration_since(epoch)
}

fn resolve_text_file_path(no: i64, ctx: &EvalContext<'_>) -> Result<PathBuf, EmueraError> {
    if no < 0 {
        return Err(EmueraError::code(format!(
            "テキストファイル番号に負の値({no})は指定できません"
        )));
    }
    let Some(game_dir) = ctx.game_dir else {
        return Err(EmueraError::exe(
            "ゲームディレクトリが指定されていないためテキストファイルにアクセスできません",
        ));
    };
    let dir = if ctx.config.use_save_folder {
        game_dir.join("sav")
    } else {
        game_dir.to_path_buf()
    };
    Ok(dir.join(format!("txt{no:02}.txt")))
}

fn opt_int(
    args: &[Option<Expr>],
    idx: usize,
    ctx: &mut EvalContext<'_>,
) -> Result<Option<i64>, EmueraError> {
    match args.get(idx).and_then(|a| a.as_ref()) {
        Some(e) => Ok(Some(eval_int(e, ctx)?)),
        None => Ok(None),
    }
}

fn lookup_named_color(name: &str) -> Option<u32> {
    match name.to_ascii_lowercase().as_str() {
        "aliceblue" => Some(0xF0F8FF),
        "antiquewhite" => Some(0xFAEBD7),
        "aqua" => Some(0x00FFFF),
        "aquamarine" => Some(0x7FFFD4),
        "azure" => Some(0xF0FFFF),
        "beige" => Some(0xF5F5DC),
        "bisque" => Some(0xFFE4C4),
        "black" => Some(0x000000),
        "blanchedalmond" => Some(0xFFEBCD),
        "blue" => Some(0x0000FF),
        "blueviolet" => Some(0x8A2BE2),
        "brown" => Some(0xA52A2A),
        "burlywood" => Some(0xDEB887),
        "cadetblue" => Some(0x5F9EA0),
        "chartreuse" => Some(0x7FFF00),
        "chocolate" => Some(0xD2691E),
        "coral" => Some(0xFF7F50),
        "cornflowerblue" => Some(0x6495ED),
        "cornsilk" => Some(0xFFF8DC),
        "crimson" => Some(0xDC143C),
        "cyan" => Some(0x00FFFF),
        "darkblue" => Some(0x00008B),
        "darkcyan" => Some(0x008B8B),
        "darkgoldenrod" => Some(0xB8860B),
        "darkgray" | "darkgrey" => Some(0xA9A9A9),
        "darkgreen" => Some(0x006400),
        "darkkhaki" => Some(0xBDB76B),
        "darkmagenta" => Some(0x8B008B),
        "darkolivegreen" => Some(0x556B2F),
        "darkorange" => Some(0xFF8C00),
        "darkorchid" => Some(0x9932CC),
        "darkred" => Some(0x8B0000),
        "darksalmon" => Some(0xE9967A),
        "darkseagreen" => Some(0x8FBC8B),
        "darkslateblue" => Some(0x483D8B),
        "darkslategray" | "darkslategrey" => Some(0x2F4F4F),
        "darkturquoise" => Some(0x00CED1),
        "darkviolet" => Some(0x9400D3),
        "deeppink" => Some(0xFF1493),
        "deepskyblue" => Some(0x00BFFF),
        "dimgray" | "dimgrey" => Some(0x696969),
        "dodgerblue" => Some(0x1E90FF),
        "firebrick" => Some(0xB22222),
        "floralwhite" => Some(0xFFFAF0),
        "forestgreen" => Some(0x228B22),
        "fuchsia" => Some(0xFF00FF),
        "gainsboro" => Some(0xDCDCDC),
        "ghostwhite" => Some(0xF8F8FF),
        "gold" => Some(0xFFD700),
        "goldenrod" => Some(0xDAA520),
        "gray" | "grey" => Some(0x808080),
        "green" => Some(0x008000),
        "greenyellow" => Some(0xADFF2F),
        "honeydew" => Some(0xF0FFF0),
        "hotpink" => Some(0xFF69B4),
        "indianred" => Some(0xCD5C5C),
        "indigo" => Some(0x4B0082),
        "ivory" => Some(0xFFFFF0),
        "khaki" => Some(0xF0E68C),
        "lavender" => Some(0xE6E6FA),
        "lavenderblush" => Some(0xFFF0F5),
        "lawngreen" => Some(0x7CFC00),
        "lemonchiffon" => Some(0xFFFACD),
        "lightblue" => Some(0xADD8E6),
        "lightcoral" => Some(0xF08080),
        "lightcyan" => Some(0xE0FFFF),
        "lightgoldenrodyellow" => Some(0xFAFAD2),
        "lightgray" | "lightgrey" => Some(0xD3D3D3),
        "lightgreen" => Some(0x90EE90),
        "lightpink" => Some(0xFFB6C1),
        "lightsalmon" => Some(0xFFA07A),
        "lightseagreen" => Some(0x20B2AA),
        "lightskyblue" => Some(0x87CEFA),
        "lightslategray" | "lightslategrey" => Some(0x778899),
        "lightsteelblue" => Some(0xB0C4DE),
        "lightyellow" => Some(0xFFFFE0),
        "lime" => Some(0x00FF00),
        "limegreen" => Some(0x32CD32),
        "linen" => Some(0xFAF0E6),
        "magenta" => Some(0xFF00FF),
        "maroon" => Some(0x800000),
        "mediumaquamarine" => Some(0x66CDAA),
        "mediumblue" => Some(0x0000CD),
        "mediumorchid" => Some(0xBA55D3),
        "mediumpurple" => Some(0x9370DB),
        "mediumseagreen" => Some(0x3CB371),
        "mediumslateblue" => Some(0x7B68EE),
        "mediumspringgreen" => Some(0x00FA9A),
        "mediumturquoise" => Some(0x48D1CC),
        "mediumvioletred" => Some(0xC71585),
        "midnightblue" => Some(0x191970),
        "mintcream" => Some(0xF5FFFA),
        "mistyrose" => Some(0xFFE4E1),
        "moccasin" => Some(0xFFE4B5),
        "navajowhite" => Some(0xFFDEAD),
        "navy" => Some(0x000080),
        "oldlace" => Some(0xFDF5E6),
        "olive" => Some(0x808000),
        "olivedrab" => Some(0x6B8E23),
        "orange" => Some(0xFFA500),
        "orangered" => Some(0xFF4500),
        "orchid" => Some(0xDA70D6),
        "palegoldenrod" => Some(0xEEE8AA),
        "palegreen" => Some(0x98FB98),
        "paleturquoise" => Some(0xAFEEEE),
        "palevioletred" => Some(0xDB7093),
        "papayawhip" => Some(0xFFEFD5),
        "peachpuff" => Some(0xFFDAB9),
        "peru" => Some(0xCD853F),
        "pink" => Some(0xFFC0CB),
        "plum" => Some(0xDDA0DD),
        "powderblue" => Some(0xB0E0E6),
        "purple" => Some(0x800080),
        "rebeccapurple" => Some(0x663399),
        "red" => Some(0xFF0000),
        "rosybrown" => Some(0xBC8F8F),
        "royalblue" => Some(0x4169E1),
        "saddlebrown" => Some(0x8B4513),
        "salmon" => Some(0xFA8072),
        "sandybrown" => Some(0xF4A460),
        "seagreen" => Some(0x2E8B57),
        "seashell" => Some(0xFFF5EE),
        "sienna" => Some(0xA0522D),
        "silver" => Some(0xC0C0C0),
        "skyblue" => Some(0x87CEEB),
        "slateblue" => Some(0x6A5ACD),
        "slategray" | "slategrey" => Some(0x708090),
        "snow" => Some(0xFFFAFA),
        "springgreen" => Some(0x00FF7F),
        "steelblue" => Some(0x4682B4),
        "tan" => Some(0xD2B48C),
        "teal" => Some(0x008080),
        "thistle" => Some(0xD8BFD8),
        "tomato" => Some(0xFF6347),
        "turquoise" => Some(0x40E0D0),
        "violet" => Some(0xEE82EE),
        "wheat" => Some(0xF5DEB3),
        "white" => Some(0xFFFFFF),
        "whitesmoke" => Some(0xF5F5F5),
        "yellow" => Some(0xFFFF00),
        "yellowgreen" => Some(0x9ACD32),
        _ => None,
    }
}
