use crate::dim::parse_dim_line;
use crate::ident::IdentifierDictionary;
use crate::value::{EvalContext, HeadlessConsoleQuery};
use emuera_core::{
    Config, DiagnosticSink, EmueraError, EraStreamReader, LexAnalyzeFlag, LexEndWith, LexOptions,
    LexicalAnalyzer, RenameMap, ReplaceConfig, ScriptPosition, Sfmt19937, StringStream,
    WarningLevel, Word, WordCollection, discover_files, DefineMacro,
};
use emuera_data::{ConstantData, VariableData};
use std::collections::VecDeque;
use std::path::Path;

#[derive(Debug, Clone, Default)]
pub struct HeaderLoadResult {
    pub files_loaded: usize,
    pub macros_added: usize,
    pub vars_added: usize,
    pub had_error: bool,
}

struct QueuedDimLine {
    wc: WordCollection,
    dims: bool,
    position: ScriptPosition,
}

pub struct HeaderFileLoader;

impl HeaderFileLoader {
    /// Discovers and loads all `*.ERH` files under `header_dir` (`HeaderFileLoader.cs`).
    #[allow(clippy::too_many_arguments)]
    pub fn load_header_files(
        header_dir: &Path,
        config: &Config,
        replace: &ReplaceConfig,
        rename: &RenameMap,
        constant: &ConstantData,
        vars: &mut VariableData,
        idents: &mut IdentifierDictionary,
        diag: &mut DiagnosticSink,
    ) -> Result<HeaderLoadResult, EmueraError> {
        let mut result = HeaderLoadResult::default();
        if !header_dir.is_dir() {
            return Ok(result);
        }

        let header_files = discover_files(
            header_dir,
            ".ERH",
            None,
            config.search_subdirectory,
            config.sort_with_filename,
        )?;

        let mut no_error = true;
        let mut dim_queue: VecDeque<QueuedDimLine> = VecDeque::new();
        let macros_before = idents.macro_count();
        let vars_before = idents.user_global_var_count() + idents.user_chara_var_count();

        for (filename, path) in header_files {
            result.files_loaded += 1;
            let ok = load_single_header(
                &path,
                &filename,
                config,
                rename,
                idents,
                diag,
                &mut dim_queue,
            );
            if !ok {
                no_error = false;
                break;
            }
        }

        if !dim_queue.is_empty() {
            // Private mod v7: `&=`, so errors during deferred #DIM resolution propagate cleanly.
            no_error &= analyze_sharp_dim_lines(
                &mut dim_queue,
                config,
                replace,
                constant,
                vars,
                idents,
                diag,
            );
        }

        result.macros_added = idents.macro_count().saturating_sub(macros_before);
        result.vars_added =
            (idents.user_global_var_count() + idents.user_chara_var_count()).saturating_sub(vars_before);
        result.had_error = !no_error;
        Ok(result)
    }
}

fn load_single_header(
    filepath: &Path,
    filename: &str,
    config: &Config,
    rename: &RenameMap,
    idents: &mut IdentifierDictionary,
    diag: &mut DiagnosticSink,
    dim_queue: &mut VecDeque<QueuedDimLine>,
) -> bool {
    let use_rename = config.use_rename_file && !rename.is_empty();
    let mut reader = match EraStreamReader::open(
        filepath,
        Some(filename),
        config.use_language,
        use_rename,
    ) {
        Ok(r) => r,
        Err(e) => {
            diag.warn(
                format!("{filename}のオープンに失敗しました: {e}"),
                Some(ScriptPosition::file_only(filename)),
                WarningLevel::Error,
            );
            return false;
        }
    };

    let rename_ref = if use_rename { Some(rename) } else { None };
    let mut no_error = true;

    loop {
        let lex_opts = LexOptions {
            system_allow_full_space: config.system_allow_full_space,
            system_ignore_triple_symbol: config.system_ignore_triple_symbol,
            debug_mode: false,
            use_macro: idents.use_macro(),
            has_rename_dic: use_rename,
        };
        let line_opt = match reader.read_enabled_line(false, rename_ref, &lex_opts) {
            Ok(v) => v,
            Err(e) => {
                diag.warn(
                    e.to_string(),
                    Some(
                        e.position()
                            .cloned()
                            .unwrap_or_else(|| ScriptPosition::new(filename, reader.line_no())),
                    ),
                    WarningLevel::Error,
                );
                return false;
            }
        };
        let Some(mut st) = line_opt else {
            break;
        };
        if !no_error {
            return false;
        }
        let pos = ScriptPosition::new(filename, reader.line_no());
        LexicalAnalyzer::skip_white_space(&mut st, &lex_opts);
        if st.current() != '#' {
            diag.warn(
                "ヘッダーの中に#で始まらない行があります",
                Some(pos),
                WarningLevel::Error,
            );
            return false;
        }
        st.shift_next();
        let sharp_id = match LexicalAnalyzer::read_single_identifier(&mut st, &lex_opts) {
            Ok(s) if !s.is_empty() => s,
            Ok(_) => {
                diag.warn("解釈できない#行です", Some(pos), WarningLevel::Warn);
                return false;
            }
            Err(e) => {
                diag.warn(e.to_string(), Some(pos), WarningLevel::Error);
                return false;
            }
        };
        let sharp_upper = if idents.ic_function() {
            sharp_id.to_ascii_uppercase()
        } else {
            sharp_id
        };
        LexicalAnalyzer::skip_white_space(&mut st, &lex_opts);

        match sharp_upper.as_str() {
            "DEFINE" => {
                if let Err(e) = analyze_sharp_define(&mut st, &pos, config, idents, diag) {
                    diag.warn(
                        e.to_string(),
                        Some(e.position().cloned().unwrap_or(pos)),
                        WarningLevel::Error,
                    );
                    no_error = false;
                }
            }
            "FUNCTION" | "FUNCTIONS" => {
                diag.warn(
                    "ヘッダー内での#FUNCTION/#FUNCTIONS宣言は未実装です",
                    Some(pos),
                    WarningLevel::Error,
                );
                no_error = false;
            }
            "DIM" | "DIMS" => {
                let mut err_pos = Some(pos.clone());
                match LexicalAnalyzer::analyse(
                    &mut st,
                    LexEndWith::EoL,
                    LexAnalyzeFlag::ALLOW_ASSIGNMENT,
                    &lex_opts,
                    idents,
                    Some((diag, err_pos.as_ref())),
                ) {
                    Ok(wc) => {
                        dim_queue.push_back(QueuedDimLine {
                            wc,
                            dims: sharp_upper == "DIMS",
                            position: pos,
                        });
                    }
                    Err(e) => {
                        if let Some(p) = e.position() {
                            err_pos = Some(p.clone());
                        }
                        diag.warn(e.to_string(), err_pos, WarningLevel::Error);
                        no_error = false;
                    }
                }
            }
            other => {
                diag.warn(
                    format!("#{other}は解釈できないプリプロセッサです"),
                    Some(pos),
                    WarningLevel::Error,
                );
                return false;
            }
        }
    }

    no_error
}

fn analyze_sharp_define(
    st: &mut StringStream,
    pos: &ScriptPosition,
    config: &Config,
    idents: &mut IdentifierDictionary,
    diag: &mut DiagnosticSink,
) -> Result<(), EmueraError> {
    let lex_opts = LexOptions {
        system_allow_full_space: config.system_allow_full_space,
        system_ignore_triple_symbol: config.system_ignore_triple_symbol,
        debug_mode: false,
        use_macro: idents.use_macro(),
        has_rename_dic: false,
    };
    let raw_id = LexicalAnalyzer::read_single_identifier(st, &lex_opts)?;
    if raw_id.is_empty() {
        return Err(EmueraError::code_at(
            "置換元の識別子がありません",
            pos.clone(),
        ));
    }
    let src_id = idents.norm_var(&raw_id);
    idents.check_user_macro_name(&src_id)?;

    let has_arg = st.current() == '(';
    let mut wc = LexicalAnalyzer::analyse(
        st,
        LexEndWith::EoL,
        LexAnalyzeFlag::ALLOW_ASSIGNMENT,
        &lex_opts,
        idents,
        Some((diag, Some(pos))),
    )?;
    if wc.eol() {
        idents.add_macro(DefineMacro::new(src_id, WordCollection::new(), 0))?;
        return Ok(());
    }

    if has_arg {
        wc.shift_next();
        if wc.current_word().word_type() == ')' {
            return Err(EmueraError::code_at(
                "関数型マクロの引数を0個にすることはできません",
                pos.clone(),
            ));
        }
        let mut arg_ids: Vec<String> = Vec::new();
        while !wc.eol() {
            let Word::Identifier(id) = wc.current_word().clone() else {
                return Err(EmueraError::code_at(
                    "置換元の引数指定の書式が間違っています",
                    pos.clone(),
                ));
            };
            if arg_ids.contains(&id) {
                return Err(EmueraError::code_at(
                    "置換元の引数に同じ文字が2回以上使われています",
                    pos.clone(),
                ));
            }
            arg_ids.push(id);
            wc.shift_next();
            match wc.current_word().word_type() {
                ',' => wc.shift_next(),
                ')' => break,
                _ => {
                    return Err(EmueraError::code_at(
                        "置換元の引数指定の書式が間違っています",
                        pos.clone(),
                    ));
                }
            }
        }
        if wc.eol() {
            return Err(EmueraError::code_at(
                "')'が閉じられていません",
                pos.clone(),
            ));
        }
        wc.shift_next();
        if wc.eol() {
            return Err(EmueraError::code_at(
                "置換先の式がありません",
                pos.clone(),
            ));
        }
        return Err(EmueraError::code_at(
            "関数型マクロは宣言できません",
            pos.clone(),
        ));
    }

    let mut dest_wc = WordCollection::new();
    while let Some(entry) = wc.current().cloned() {
        if wc.eol() {
            break;
        }
        dest_wc.add_entry(entry);
        wc.shift_next();
    }
    idents.add_macro(DefineMacro::new(src_id, dest_wc, 0))?;
    Ok(())
}

fn analyze_sharp_dim_lines(
    dim_queue: &mut VecDeque<QueuedDimLine>,
    config: &Config,
    replace: &ReplaceConfig,
    constant: &ConstantData,
    vars: &mut VariableData,
    idents: &mut IdentifierDictionary,
    diag: &mut DiagnosticSink,
) -> bool {
    let mut no_error = true;
    let mut try_again = true;
    let mut rng = Sfmt19937::from_seed(0);
    let mut console = HeadlessConsoleQuery::default();

    while !dim_queue.is_empty() {
        let count = dim_queue.len();
        for _ in 0..count {
            let mut item = dim_queue.pop_front().unwrap();
            let parsed = {
                let mut eval_ctx = EvalContext {
                    config,
                    replace,
                    constant,
                    vars,
                    rng: &mut rng,
                    idents,
                    diag,
                    console: &mut console,
                    user_methods: None,
                    current_function_key: None,
                    private_var_defs: None,
                    game_dir: None,
                    position: Some(item.position.clone()),
                };
                parse_dim_line(
                    &mut item.wc,
                    item.dims,
                    false,
                    Some(item.position.clone()),
                    &mut eval_ctx,
                )
            };
            match parsed {
                Ok(def) => {
                    if let Err(e) = idents.add_user_var(def, vars) {
                        diag.warn(e.to_string(), Some(item.position), WarningLevel::Error);
                        no_error = false;
                    }
                }
                Err(EmueraError::IdentifierNotFound { message, .. }) => {
                    if try_again {
                        item.wc.pointer = 0;
                        dim_queue.push_back(item);
                    } else {
                        diag.warn(message, Some(item.position), WarningLevel::Error);
                        no_error = false;
                    }
                }
                Err(e) => {
                    diag.warn(e.to_string(), Some(item.position), WarningLevel::Error);
                    no_error = false;
                }
            }
        }
        if dim_queue.len() == count {
            try_again = false;
        }
    }
    no_error
}
