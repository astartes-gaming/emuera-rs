use crate::ast::Expr;
use crate::dim::parse_dim_line;
use crate::eval::restructure;
use crate::ident::IdentifierDictionary;
use crate::instruction::FunctionCode;
use crate::parser::{parse_integer_expression, ParseContext, TermEndWith};
use crate::value::EvalContext;
use emuera_core::{
    DiagnosticSink, EmueraError, LexAnalyzeFlag, LexEndWith, LexOptions, LexicalAnalyzer,
    PositionRef, ScriptPosition, StringStream, WarningLevel,
};
use emuera_data::UserDefinedVarDef;

#[derive(Debug, Clone)]
pub enum SharpDirective {
    Pri,
    Later,
    Only,
    Single,
    Function,
    Functions,
    LocalSize(usize),
    LocalsSize(usize),
    Dim(UserDefinedVarDef),
    DimS(UserDefinedVarDef),
}

#[derive(Debug, Clone)]
pub struct ParsedLabel {
    pub is_dollar: bool,
    pub name: String,
    pub arg_text: String,
    pub warn_msg: Option<String>,
    pub is_error: bool,
}

#[derive(Debug, Clone)]
pub enum ParsedLine {
    Null,
    Label(ParsedLabel),
    Sharp(String),
    Instruction {
        code: FunctionCode,
        raw_arg: String,
    },
    Invalid {
        raw: String,
        message: String,
    },
}

fn lex_opts(config: &emuera_core::Config, idents: &IdentifierDictionary, debug_mode: bool) -> LexOptions {
    LexOptions {
        system_allow_full_space: config.system_allow_full_space,
        system_ignore_triple_symbol: config.system_ignore_triple_symbol,
        debug_mode,
        use_macro: idents.use_macro(),
        has_rename_dic: false,
    }
}

/// Parses an ERB `#...` directive line (`LogicalLineParser.ParseSharpLine`).
/// `after_sharp` starts right after `#`.
pub fn parse_sharp_line(
    after_sharp: &str,
    eval_ctx: &mut EvalContext<'_>,
    debug_mode: bool,
) -> Result<SharpDirective, EmueraError> {
    let mut st = StringStream::new(after_sharp);
    let opts = lex_opts(eval_ctx.config, eval_ctx.idents, debug_mode);
    LexicalAnalyzer::skip_white_space(&mut st, &opts);
    let kw = LexicalAnalyzer::read_first_identifier(&mut st, &opts)?;
    let upper = kw.to_ascii_uppercase();
    LexicalAnalyzer::skip_white_space(&mut st, &opts);

    match upper.as_str() {
        "PRI" | "LATER" | "ONLY" | "SINGLE" | "FUNCTION" | "FUNCTIONS" => {
            if !st.eos() && st.current() != ';' {
                eval_ctx.diag.warn(
                    format!("#{upper}の後に余分な文字があります"),
                    eval_ctx.position.map(PositionRef::to_owned),
                    WarningLevel::Warn,
                );
            }
            Ok(match upper.as_str() {
                "PRI" => SharpDirective::Pri,
                "LATER" => SharpDirective::Later,
                "ONLY" => SharpDirective::Only,
                "SINGLE" => SharpDirective::Single,
                "FUNCTION" => SharpDirective::Function,
                "FUNCTIONS" => SharpDirective::Functions,
                _ => unreachable!(),
            })
        }
        "LOCALSIZE" | "LOCALSSIZE" => {
            let pos = eval_ctx.position.map(PositionRef::to_owned);
            let mut wc = LexicalAnalyzer::analyse(
                &mut st,
                LexEndWith::EoL,
                LexAnalyzeFlag::NONE,
                &opts,
                eval_ctx.idents,
                Some((eval_ctx.diag, pos.as_ref())),
            )?;
            if wc.eol() {
                return Err(EmueraError::Code {
                    message: format!("#{upper}に引数が指定されていません"),
                    position: pos,
                });
            }
            let expr = {
                let mut pctx = ParseContext {
                    config: eval_ctx.config,
                    constant: eval_ctx.constant,
                    idents: eval_ctx.idents,
                    diag: eval_ctx.diag,
                    allow_private_vars: eval_ctx.private_var_defs,
                    position: pos.clone(),
                };
                parse_integer_expression(&mut wc, TermEndWith::EOL, &mut pctx)?
            };
            if !wc.eol() {
                return Err(EmueraError::Code {
                    message: format!("#{upper}に余分な引数があります"),
                    position: pos,
                });
            }
            let folded = restructure(expr, eval_ctx)?;
            let Expr::Int(sz) = folded else {
                return Err(EmueraError::Code {
                    message: format!("#{upper}の引数が定数ではありません"),
                    position: pos,
                });
            };
            if !(0..=1_000_000).contains(&sz) {
                return Err(EmueraError::Code {
                    message: format!("#{upper}のサイズ({sz})は0以上1000000以下で指定してください"),
                    position: pos,
                });
            }
            let val = sz as usize;
            Ok(if upper == "LOCALSIZE" {
                SharpDirective::LocalSize(val)
            } else {
                SharpDirective::LocalsSize(val)
            })
        }
        "DIM" | "DIMS" => {
            let is_str = upper == "DIMS";
            let pos = eval_ctx.position.map(PositionRef::to_owned);
            let mut wc = LexicalAnalyzer::analyse(
                &mut st,
                LexEndWith::EoL,
                LexAnalyzeFlag::ALLOW_ASSIGNMENT,
                &opts,
                eval_ctx.idents,
                Some((eval_ctx.diag, pos.as_ref())),
            )?;
            let def = parse_dim_line(&mut wc, is_str, true, pos, eval_ctx)?;
            Ok(if is_str {
                SharpDirective::DimS(def)
            } else {
                SharpDirective::Dim(def)
            })
        }
        _ => Err(EmueraError::Code {
            message: format!("解釈できない#命令\"#{kw}\"です"),
            position: eval_ctx.position.map(PositionRef::to_owned),
        }),
    }
}

/// Parses an `@...` or `$...` label line (`LogicalLineParser.ParseLabelLine`).
pub fn parse_label_line(
    line: &str,
    config: &emuera_core::Config,
    idents: &IdentifierDictionary,
    debug_mode: bool,
) -> Result<ParsedLabel, EmueraError> {
    let mut st = StringStream::new(line);
    let opts = lex_opts(config, idents, debug_mode);
    let marker = st.current();
    let is_dollar = marker == '$';
    st.shift_next();
    LexicalAnalyzer::skip_white_space(&mut st, &opts);

    let name = read_label_identifier(&mut st, &opts);
    let (warn_msg, is_error) = idents.check_user_label_name(&name, is_dollar);
    if is_error && let Some(msg) = warn_msg {
        return Err(EmueraError::code(msg));
    }

    LexicalAnalyzer::skip_white_space(&mut st, &opts);
    if is_dollar {
        if !st.eos() && st.current() != ';' {
            return Err(EmueraError::code(format!(
                "ラベル\"${name}\"の後に余分な文字が存在します"
            )));
        }
        return Ok(ParsedLabel {
            is_dollar: true,
            name,
            arg_text: String::new(),
            warn_msg,
            is_error: false,
        });
    }

    let rest = st.substring_from_current().trim_end().to_string();
    Ok(ParsedLabel {
        is_dollar: false,
        name,
        arg_text: rest,
        warn_msg,
        is_error: false,
    })
}

fn read_label_identifier(st: &mut StringStream, opts: &LexOptions) -> String {
    let mut out = String::new();
    while !st.eos() {
        let c = st.current();
        if matches!(
            c,
            '(' | '[' | ',' | ';' | ':' | ' ' | '\t' | '\n' | '\0'
        ) || (c == '　' && opts.system_allow_full_space)
        {
            break;
        }
        out.push(c);
        st.shift_next();
    }
    out
}

/// Parses a single ERB source line into a structural `ParsedLine` (`LogicalLineParser.ParseLine`).
pub fn parse_line(
    raw: &str,
    config: &emuera_core::Config,
    idents: &IdentifierDictionary,
    diag: &mut DiagnosticSink,
    position: Option<&ScriptPosition>,
    debug_mode: bool,
) -> ParsedLine {
    let mut st = StringStream::new(raw);
    loop {
        match st.current() {
            ' ' | '\t' => st.shift_next(),
            '　' => {
                if !config.system_allow_full_space {
                    diag.warn(
                        "行頭に予期しない全角スペースを発見しました(SystemAllowFullSpaceオプションで許可できます)",
                        position.cloned(),
                        WarningLevel::Warn,
                    );
                    break;
                }
                st.shift_next();
            }
            _ => break,
        }
    }

    if st.current_equal_to(";#;") && debug_mode {
        st.jump(3);
        while matches!(st.current(), ' ' | '\t') {
            st.shift_next();
        }
    } else if st.current_equal_to(";!;") || st.current_equal_to(";^;") {
        st.jump(3);
        while matches!(st.current(), ' ' | '\t') {
            st.shift_next();
        }
    }

    match st.current() {
        '\0' | '\n' | ';' => return ParsedLine::Null,
        '@' | '$' => {
            let sub = st.substring_from_current();
            return match parse_label_line(&sub, config, idents, debug_mode) {
                Ok(lbl) => ParsedLine::Label(lbl),
                Err(e) => ParsedLine::Invalid {
                    raw: raw.to_string(),
                    message: e.to_string(),
                },
            };
        }
        '#' => {
            st.shift_next();
            return ParsedLine::Sharp(st.substring_from_current());
        }
        '+' | '-' => {
            let rest = st.substring_from_current();
            if rest.starts_with("++") || rest.starts_with("--") {
                return ParsedLine::Instruction {
                    code: FunctionCode::Set,
                    raw_arg: rest,
                };
            }
            return ParsedLine::Invalid {
                raw: raw.to_string(),
                message: format!("解釈できない行です: {}", rest.trim()),
            };
        }
        _ => {}
    }

    let line_start = st.position();
    let opts = lex_opts(config, idents, debug_mode);
    let Ok(cmd) = LexicalAnalyzer::read_first_identifier(&mut st, &opts) else {
        // Fallback: might be an expression/variable assignment starting strangely
        return ParsedLine::Instruction {
            code: FunctionCode::Set,
            raw_arg: st.substring(line_start, st.len().saturating_sub(line_start)),
        };
    };

    if cmd.is_empty() {
        return ParsedLine::Invalid {
            raw: raw.to_string(),
            message: format!("解釈できない文字\"{}\"から始まる行です", st.current()),
        };
    }

    let cmd_upper = cmd.to_ascii_uppercase();
    if let Some(code) = FunctionCode::lookup(&cmd_upper)
        && (!code.is_llm_opt_in() || idents.llm_enabled())
    {
        let sep = st.current();
        match sep {
            '\0' | '\n' => {
                return ParsedLine::Instruction {
                    code,
                    raw_arg: String::new(),
                };
            }
            ' ' | '\t' => {
                st.shift_next();
                return ParsedLine::Instruction {
                    code,
                    raw_arg: st.substring_from_current(),
                };
            }
            '　' => {
                if config.system_allow_full_space {
                    st.shift_next();
                    return ParsedLine::Instruction {
                        code,
                        raw_arg: st.substring_from_current(),
                    };
                }
                return ParsedLine::Invalid {
                    raw: raw.to_string(),
                    message: format!(
                        "命令{cmd}の直後に全角スペースがあります(SystemAllowFullSpaceオプションで許可できます)"
                    ),
                };
            }
            ';' => {
                return ParsedLine::Instruction {
                    code,
                    raw_arg: st.substring_from_current(),
                };
            }
            _ => {
                // e.g. a variable or label starting differently? Not a valid instruction separator.
                return ParsedLine::Invalid {
                    raw: raw.to_string(),
                    message: format!("命令{cmd}の後の文字\"{sep}\"が解釈できません"),
                };
            }
        }
    }

    if idents.get_builtin_method(&cmd).is_some() {
        let sep = st.current();
        if matches!(sep, '(' | ' ' | '\t' | '\0' | '\n' | ';')
            || (sep == '　' && config.system_allow_full_space)
        {
            return ParsedLine::Instruction {
                code: FunctionCode::Method,
                raw_arg: st.substring(line_start, st.len().saturating_sub(line_start)),
            };
        }
    }

    ParsedLine::Instruction {
        code: FunctionCode::Set,
        raw_arg: st.substring(line_start, st.len().saturating_sub(line_start)),
    }
}
