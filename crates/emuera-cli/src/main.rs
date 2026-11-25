use emuera_core::{
    Config, DiagnosticSink, RenameMap, ReplaceConfig, Sfmt19937, Warning,
};
use emuera_data::{ConstantData, GameBase, VariableData};
use emuera_script::{
    EvalContext, HeaderFileLoader, HeaderLoadResult, HeadlessConsoleQuery, IdentifierDictionary,
    ParseContext, Value, eval_expr, eval_str_form, parse_expression_str, parse_str_form_str,
    restructure,
};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Debug, Serialize)]
struct InspectReport {
    game_dir: String,
    title: String,
    author: String,
    year: String,
    version_text: String,
    unique_code: i64,
    window_title: String,
    ignore_case: bool,
    use_rename_file: bool,
    use_replace_file: bool,
    max_log: i32,
    rename_entries: usize,
    item_count: usize,
    character_template_count: usize,
    erh_files_loaded: usize,
    macros_count: usize,
    user_global_vars_count: usize,
    user_chara_vars_count: usize,
    erh_had_error: bool,
    characters: Vec<CharaSummary>,
    warnings: Vec<Warning>,
}

#[derive(Debug, Serialize)]
struct CharaSummary {
    no: i64,
    csv_no: i64,
    is_sp_chara: bool,
    name: String,
    callname: String,
}

#[derive(Debug, Serialize)]
struct EvalReport {
    value_type: &'static str,
    int_value: Option<i64>,
    str_value: Option<String>,
    warnings: Vec<Warning>,
}

struct LoadedGame {
    config: Config,
    replace: ReplaceConfig,
    constant: ConstantData,
    var_data: VariableData,
    idents: IdentifierDictionary,
    rename: RenameMap,
    erh_result: HeaderLoadResult,
    diag: DiagnosticSink,
}

fn load_game(
    exe_dir: &Path,
    analysis_mode: bool,
) -> Result<LoadedGame, Box<dyn std::error::Error>> {
    let csv_dir = exe_dir.join("csv");
    let erb_dir = exe_dir.join("erb");
    if !csv_dir.is_dir() {
        return Err(format!("csv folder not found: {}", csv_dir.display()).into());
    }
    if !erb_dir.is_dir() {
        return Err(format!("erb folder not found: {}", erb_dir.display()).into());
    }

    let mut diag = DiagnosticSink::new(1, analysis_mode);
    let config = Config::load_from_dir(exe_dir, &csv_dir, analysis_mode, &mut diag)?;
    diag.min_level = config.display_warning_level;

    let mut replace = ReplaceConfig::default();
    if config.use_replace_file && !analysis_mode {
        replace.load_from_file(&csv_dir.join("_Replace.csv"), config.use_language, &mut diag)?;
    }

    let rename = if config.use_rename_file {
        RenameMap::load_from_file(&csv_dir.join("_Rename.csv"), config.use_language)?
    } else {
        RenameMap::default()
    };

    let game_base = GameBase::load_from_csv(&csv_dir.join("GAMEBASE.CSV"), &config, &mut diag)?;
    let constant = ConstantData::load_data(&csv_dir, &config, &mut diag)?;
    let mut var_data = VariableData::new(game_base, &constant, &replace);
    let mut idents = IdentifierDictionary::new(&config, &constant);
    let erh_result = HeaderFileLoader::load_header_files(
        &erb_dir,
        &config,
        &replace,
        &rename,
        &constant,
        &mut var_data,
        &mut idents,
        &mut diag,
    )?;

    Ok(LoadedGame {
        config,
        replace,
        constant,
        var_data,
        idents,
        rename,
        erh_result,
        diag,
    })
}

fn new_empty_game() -> LoadedGame {
    let config = Config::default();
    let replace = ReplaceConfig::default();
    let constant = ConstantData::new();
    let var_data = VariableData::new(GameBase::default(), &constant, &replace);
    let idents = IdentifierDictionary::new(&config, &constant);
    LoadedGame {
        config,
        replace,
        constant,
        var_data,
        idents,
        rename: RenameMap::default(),
        erh_result: HeaderLoadResult::default(),
        diag: DiagnosticSink::new(1, false),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args[0] == "-h" || args[0] == "--help" {
        print_usage();
        return ExitCode::SUCCESS;
    }

    match args[0].as_str() {
        "inspect" => run_inspect_cmd(&args[1..]),
        "eval" => run_eval_cmd(&args[1..]),
        other => {
            eprintln!("Unknown subcommand: {other}");
            print_usage();
            ExitCode::from(2)
        }
    }
}

fn run_inspect_cmd(args: &[String]) -> ExitCode {
    let mut game_dir: Option<PathBuf> = None;
    let mut json_output = false;
    let mut debug_mode = false;
    let mut analysis_mode = false;

    for arg in args {
        match arg.as_str() {
            "--json" => json_output = true,
            "--debug" => debug_mode = true,
            "--analysis" => analysis_mode = true,
            "-h" | "--help" => {
                print_usage();
                return ExitCode::SUCCESS;
            }
            s if s.starts_with('-') => {
                eprintln!("Unknown flag: {s}");
                return ExitCode::from(2);
            }
            path => {
                if game_dir.is_some() {
                    eprintln!("Multiple <game_dir> arguments provided");
                    return ExitCode::from(2);
                }
                game_dir = Some(PathBuf::from(path));
            }
        }
    }

    let Some(dir) = game_dir else {
        eprintln!("Missing <game_dir> argument");
        print_usage();
        return ExitCode::from(2);
    };

    match run_inspect(&dir, json_output, debug_mode, analysis_mode) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("Error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run_eval_cmd(args: &[String]) -> ExitCode {
    let mut expr: Option<String> = None;
    let mut game_dir: Option<PathBuf> = None;
    let mut strform_mode = false;
    let mut json_output = false;
    let mut add_charas: Vec<i64> = Vec::new();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                print_usage();
                return ExitCode::SUCCESS;
            }
            "--strform" => strform_mode = true,
            "--json" => json_output = true,
            "--game" => {
                i += 1;
                let Some(dir) = args.get(i) else {
                    eprintln!("Missing directory argument for --game");
                    return ExitCode::from(2);
                };
                game_dir = Some(PathBuf::from(dir));
            }
            "--add-chara" => {
                i += 1;
                let Some(raw) = args.get(i) else {
                    eprintln!("Missing character number for --add-chara");
                    return ExitCode::from(2);
                };
                match raw.parse::<i64>() {
                    Ok(no) => add_charas.push(no),
                    Err(_) => {
                        eprintln!("Invalid character number for --add-chara: {raw}");
                        return ExitCode::from(2);
                    }
                }
            }
            s if s.starts_with('-') => {
                eprintln!("Unknown flag: {s}");
                return ExitCode::from(2);
            }
            s => {
                if expr.is_some() {
                    eprintln!("Multiple <expr> arguments provided");
                    return ExitCode::from(2);
                }
                expr = Some(s.to_string());
            }
        }
        i += 1;
    }

    let Some(expr_str) = expr else {
        eprintln!("Missing <expr> argument");
        print_usage();
        return ExitCode::from(2);
    };

    match run_eval(
        &expr_str,
        game_dir.as_deref(),
        strform_mode,
        &add_charas,
        json_output,
    ) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("Error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run_inspect(
    exe_dir: &Path,
    json_output: bool,
    _debug_mode: bool,
    analysis_mode: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut loaded = load_game(exe_dir, analysis_mode)?;

    let defined_items = loaded.constant.names[emuera_data::CsvNameTable::Item as usize]
        .iter()
        .filter(|n| n.as_deref().is_some_and(|s| !s.is_empty()))
        .count();

    let characters: Vec<CharaSummary> = loaded
        .constant
        .character_templates
        .iter()
        .map(|c| CharaSummary {
            no: c.no,
            csv_no: c.csv_no,
            is_sp_chara: c.is_sp_chara,
            name: c.name.clone().unwrap_or_default(),
            callname: c.callname.clone().unwrap_or_default(),
        })
        .collect();

    let report = InspectReport {
        game_dir: exe_dir.display().to_string(),
        title: loaded.var_data.game_base.title.clone(),
        author: loaded.var_data.game_base.author.clone(),
        year: loaded.var_data.game_base.year.clone(),
        version_text: loaded.var_data.game_base.version_text(),
        unique_code: loaded.var_data.game_base.unique_code,
        window_title: loaded.var_data.game_base.window_title.clone(),
        ignore_case: loaded.config.ignore_case,
        use_rename_file: loaded.config.use_rename_file,
        use_replace_file: loaded.config.use_replace_file,
        max_log: loaded.config.max_log,
        rename_entries: loaded.rename.len(),
        item_count: defined_items,
        character_template_count: characters.len(),
        erh_files_loaded: loaded.erh_result.files_loaded,
        macros_count: loaded.idents.macro_count(),
        user_global_vars_count: loaded.idents.user_global_var_count(),
        user_chara_vars_count: loaded.idents.user_chara_var_count(),
        erh_had_error: loaded.erh_result.had_error,
        characters,
        warnings: loaded.diag.drain(),
    };

    if json_output {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!("Game Dir   : {}", report.game_dir);
        println!("Title      : {} ({})", report.title, report.version_text);
        println!("Author     : {} ({})", report.author, report.year);
        println!("Window     : {}", report.window_title);
        println!("UniqueCode : {}", report.unique_code);
        println!(
            "Config     : ignore_case={}, rename={} ({} entries), replace={}, max_log={}",
            report.ignore_case,
            report.use_rename_file,
            report.rename_entries,
            report.use_replace_file,
            report.max_log
        );
        println!(
            "CSV Data   : {} defined items, {} character templates",
            report.item_count, report.character_template_count
        );
        println!(
            "ERH Data   : {} files, {} macros, {} global vars, {} chara vars, had_error={}",
            report.erh_files_loaded,
            report.macros_count,
            report.user_global_vars_count,
            report.user_chara_vars_count,
            report.erh_had_error
        );
        for c in &report.characters {
            println!(
                "  - Chara #{:<4} (csv={}, sp={}): {} / {}",
                c.no, c.csv_no, c.is_sp_chara, c.name, c.callname
            );
        }
        println!("Warnings   : {}", report.warnings.len());
        for w in &report.warnings {
            println!("  {w}");
        }
    }
    Ok(())
}

fn run_eval(
    expr_str: &str,
    game_dir: Option<&Path>,
    strform_mode: bool,
    add_charas: &[i64],
    json_output: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut loaded = match game_dir {
        Some(dir) => load_game(dir, false)?,
        None => new_empty_game(),
    };
    if loaded.erh_result.had_error {
        return Err("header (.ERH) loading reported errors".into());
    }

    for &no in add_charas {
        loaded
            .var_data
            .add_character_from_template(no, &loaded.constant, &loaded.replace)?;
    }

    let mut rng = Sfmt19937::from_seed(1);
    let mut console = HeadlessConsoleQuery::default();

    let value = if strform_mode {
        let sf = {
            let mut pctx = ParseContext {
                config: &loaded.config,
                constant: &loaded.constant,
                idents: &loaded.idents,
                diag: &mut loaded.diag,
                allow_private_vars: None,
                position: None,
            };
            parse_str_form_str(expr_str, &mut pctx)?
        };
        let mut ectx = EvalContext {
            config: &loaded.config,
            replace: &loaded.replace,
            constant: &loaded.constant,
            vars: &mut loaded.var_data,
            rng: &mut rng,
            idents: &loaded.idents,
            diag: &mut loaded.diag,
            console: &mut console,
            user_methods: None,
            current_function_key: None,
            game_dir,
            position: None,
        };
        Value::Str(eval_str_form(&sf, &mut ectx)?)
    } else {
        let ast = {
            let mut pctx = ParseContext {
                config: &loaded.config,
                constant: &loaded.constant,
                idents: &loaded.idents,
                diag: &mut loaded.diag,
                allow_private_vars: None,
                position: None,
            };
            parse_expression_str(expr_str, &mut pctx)?
        };
        let mut ectx = EvalContext {
            config: &loaded.config,
            replace: &loaded.replace,
            constant: &loaded.constant,
            vars: &mut loaded.var_data,
            rng: &mut rng,
            idents: &loaded.idents,
            diag: &mut loaded.diag,
            console: &mut console,
            user_methods: None,
            current_function_key: None,
            game_dir,
            position: None,
        };
        let folded = restructure(ast, &mut ectx)?;
        eval_expr(&folded, &mut ectx)?
    };

    let warnings = loaded.diag.drain();
    if json_output {
        let report = match value {
            Value::Int(v) => EvalReport {
                value_type: "int",
                int_value: Some(v),
                str_value: None,
                warnings,
            },
            Value::Str(s) => EvalReport {
                value_type: "str",
                int_value: None,
                str_value: Some(s),
                warnings,
            },
        };
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!("{value}");
        for w in &warnings {
            eprintln!("Warning: {w}");
        }
    }
    Ok(())
}

fn print_usage() {
    println!("Usage:");
    println!("  emuera-cli inspect <game_dir> [--json] [--debug] [--analysis]");
    println!("  emuera-cli eval <expr> [--game <dir>] [--strform] [--add-chara <no>] [--json]");
}
