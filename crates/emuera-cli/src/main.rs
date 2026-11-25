use emuera_core::{Config, DiagnosticSink, RenameMap, ReplaceConfig, Warning};
use emuera_data::{ConstantData, GameBase, VariableData};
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

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args[0] == "-h" || args[0] == "--help" {
        print_usage();
        return ExitCode::SUCCESS;
    }

    if args[0] != "inspect" {
        eprintln!("Unknown subcommand: {}", args[0]);
        print_usage();
        return ExitCode::from(2);
    }

    let mut game_dir: Option<PathBuf> = None;
    let mut json_output = false;
    let mut debug_mode = false;
    let mut analysis_mode = false;

    for arg in &args[1..] {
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

fn run_inspect(
    exe_dir: &Path,
    json_output: bool,
    _debug_mode: bool,
    analysis_mode: bool,
) -> Result<(), Box<dyn std::error::Error>> {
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
    let var_data = VariableData::new(game_base.clone(), &constant, &replace);

    let defined_items = constant
        .names[emuera_data::CsvNameTable::Item as usize]
        .iter()
        .filter(|n| n.as_deref().is_some_and(|s| !s.is_empty()))
        .count();

    let characters: Vec<CharaSummary> = constant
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
        title: var_data.game_base.title.clone(),
        author: var_data.game_base.author.clone(),
        year: var_data.game_base.year.clone(),
        version_text: var_data.game_base.version_text(),
        unique_code: var_data.game_base.unique_code,
        window_title: var_data.game_base.window_title.clone(),
        ignore_case: config.ignore_case,
        use_rename_file: config.use_rename_file,
        use_replace_file: config.use_replace_file,
        max_log: config.max_log,
        rename_entries: rename.len(),
        item_count: defined_items,
        character_template_count: characters.len(),
        characters,
        warnings: diag.drain(),
    };

    if json_output {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!("Game Dir   : {}", report.game_dir);
        println!(
            "Title      : {} ({})",
            report.title, report.version_text
        );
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

fn print_usage() {
    println!("Usage: emuera-cli inspect <game_dir> [--json] [--debug] [--analysis]");
}
