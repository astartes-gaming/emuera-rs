use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use emuera_core::{Config, DiagnosticSink, RenameMap, ReplaceConfig, Sfmt19937, WarningLevel};
use emuera_data::{ConstantData, GameBase, VariableCode, VariableData};
use emuera_runtime::{
    HeadlessConsole, InputResponse, InputType, Process, RunOutcome, RuntimeGame, SystemStateCode,
};
use emuera_script::{ErbLoadOptions, ErbLoader, HeaderFileLoader, IdentifierDictionary};

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        loop {
            let path = std::env::temp_dir().join(format!(
                "emuera-runtime-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("create {}: {error}", path.display()),
            }
        }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).expect("remove test directory");
    }
}

fn boot(root: &Path, saves: &TempDir, binary: Option<bool>) -> Process {
    let csv = root.join("csv");
    let erb = root.join("erb");
    let mut diag = DiagnosticSink::new(1, false);
    let mut config = Config::load_from_dir(root, &csv, false, &mut diag).unwrap();
    if let Some(binary) = binary {
        config.auto_save = false;
        config.system_save_in_binary = binary;
    }
    let mut replace = ReplaceConfig::default();
    if config.use_replace_file {
        replace
            .load_from_file(&csv.join("_Replace.csv"), config.use_language, &mut diag)
            .unwrap();
    }
    let rename = if config.use_rename_file {
        RenameMap::load_from_file(&csv.join("_Rename.csv"), config.use_language).unwrap()
    } else {
        RenameMap::default()
    };
    let base = GameBase::load_from_csv(&csv.join("GAMEBASE.CSV"), &config, &mut diag).unwrap();
    let constant = ConstantData::load_data(&csv, &config, &mut diag).unwrap();
    let mut var_data = VariableData::new(base, &constant, &replace);
    let mut idents = IdentifierDictionary::new(&config, &constant);
    let headers = HeaderFileLoader::load_header_files(
        &erb, &config, &replace, &rename, &constant, &mut var_data, &mut idents, &mut diag,
    )
    .unwrap();
    let (program, _) = ErbLoader::load_erb_dir(
        &erb, &config, &replace, &rename, &constant, &mut var_data, &mut idents, &mut diag,
        ErbLoadOptions::default(),
    )
    .unwrap();
    assert!(!headers.had_error);
    let game = RuntimeGame {
        config,
        replace,
        constant,
        var_data,
        idents,
        program,
        diag,
        rng: Sfmt19937::from_seed(42),
        game_dir: root.to_owned(),
        save_dir: Some(saves.0.clone()),
        debug_mode: false,
    };
    let mut process = Process::new(game, Box::new(HeadlessConsole::new()));
    process.begin_title().unwrap();
    process
}

fn assert_no_errors(process: &Process) {
    let errors: Vec<_> = process
        .game()
        .diag
        .warnings()
        .iter()
        .filter(|warning| warning.level >= WarningLevel::Error)
        .collect();
    assert!(errors.is_empty(), "{errors:#?}");
}

fn fixture(script: &str, header: &str, binary: bool) -> (TempDir, TempDir, Process) {
    let root = TempDir::new();
    let saves = TempDir::new();
    fs::create_dir(root.0.join("csv")).unwrap();
    fs::create_dir(root.0.join("erb")).unwrap();
    for (file, content) in [
        ("csv/GAMEBASE.CSV", "コード,12345\nバージョン,1000\n"),
        ("csv/TRAIN.CSV", "0,Train\n"),
        ("csv/CHARA0.CSV", "番号,0\n名前,Master\n"),
        ("csv/CHARA1.CSV", "番号,1\n名前,Guest\n"),
        ("erb/test.erh", header),
        ("erb/test.erb", script),
    ] {
        // A UTF-8 BOM makes the fixture independent of the machine's configured code page.
        fs::write(root.0.join(file), format!("\u{feff}{content}")).unwrap();
    }
    let process = boot(&root.0, &saves, Some(binary));
    (root, saves, process)
}

fn run(process: &mut Process) -> RunOutcome {
    assert_no_errors(process);
    let outcome = process.run(1_000_000).unwrap();
    assert_no_errors(process);
    outcome
}

fn wait(process: &mut Process, response: InputResponse) {
    let RunOutcome::WaitInput(request) = run(process) else {
        panic!("expected input in {:?}", process.state().system_state());
    };
    assert!(
        request.accepts(&response),
        "{request:?} rejected {response:?}"
    );
    process.submit_input(response).unwrap();
}

fn quit(process: &mut Process) {
    assert_eq!(run(process), RunOutcome::Quit);
}

fn flags(process: &Process, count: usize) -> &[i64] {
    &process.game().var_data.int_1d(VariableCode::FLAG)[..count]
}

#[test]
fn default_title_through_turn_end() {
    let (_root, _saves, mut process) = fixture(
        r"
@EVENTFIRST
FLAG:0 = 1
ADDCHARA 0
BEGIN SHOP
@EVENTSHOP
FLAG:0 = FLAG:0 * 10 + 2
@SHOW_SHOP
FLAG:0 = FLAG:0 * 10 + 3
@USERSHOP
FLAG:0 = FLAG:0 * 10 + 4
BEGIN TRAIN
@EVENTTRAIN
FLAG:0 = FLAG:0 * 10 + 5
@SHOW_STATUS
FLAG:1++
@COM_ABLE0
FLAG:2++
RETURN 1
@SHOW_USERCOM
FLAG:3++
@COM0
FLAG:0 = FLAG:0 * 10 + 6
RETURN 1
@SOURCE_CHECK
FLAG:0 = FLAG:0 * 10 + 7
@EVENTCOMEND
FLAG:0 = FLAG:0 * 10 + 8
@USERCOM
BEGIN AFTERTRAIN
@EVENTEND
FLAG:0 = FLAG:0 * 10 + 9
BEGIN ABLUP
@SHOW_JUEL
FLAG:4++
@SHOW_ABLUP_SELECT
FLAG:5++
@USERABLUP
BEGIN TURNEND
@EVENTTURNEND
FLAG:6++
QUIT
",
        "",
        false,
    );
    wait(&mut process, InputResponse::Int(0));
    wait(&mut process, InputResponse::Int(999));
    assert_eq!(process.state().system_state(), SystemStateCode::ShopWaitInput);
    wait(&mut process, InputResponse::Int(0));
    wait(&mut process, InputResponse::AnyKey);
    wait(&mut process, InputResponse::Int(999));
    wait(&mut process, InputResponse::Int(999));
    quit(&mut process);
    assert_eq!(flags(&process, 7), [123456789, 2, 2, 2, 1, 1, 1]);
}

#[test]
fn calls_jumps_conditionals_and_loops() {
    let (_root, _saves, mut process) = fixture(
        r#"
@SYSTEM_TITLE
FLAG:0++
SIF FLAG:0 == 1
    RESTART
CALL CHAIN
CALLFORM %"WORK"%
TRYCALL MISSING
TRYCCALL WORK
    FLAG:1++
CATCH
    THROW unexpected catch
ENDCATCH
TRYCCALL MISSING
    THROW missing label executed
CATCH
    FLAG:1++
ENDCATCH
TRYCALLLIST
    FUNC MISSING
    FUNC WORK
ENDFUNC
TRYGOTOLIST
    FUNC MISSING
    FUNC PICKED
ENDFUNC
THROW list did not jump
$PICKED
GOTO RUN_LOOPS
THROW goto did not jump
$RUN_LOOPS
IF FLAG:0 == 1
    THROW unexpected if
ELSEIF FLAG:0 == 2
    FLAG:2++
ELSE
    THROW unexpected else
ENDIF
SELECTCASE FLAG:2
CASE 0
    THROW unexpected case
CASE 1 TO 3
    FLAG:2++
CASEELSE
    THROW unexpected caseelse
ENDSELECT
SELECTCASE FLAG:2
CASE 0
    THROW unexpected case
CASEELSE
    FLAG:2++
ENDSELECT
FOR LOCAL, 0, 5
    SIF LOCAL == 1
        CONTINUE
    SIF LOCAL == 4
        BREAK
    FLAG:3 += LOCAL
NEXT
FOR LOCAL, 5, 0, -2
    FLAG:4 += LOCAL
NEXT
WHILE FLAG:5 < 3
    FLAG:5++
WEND
REPEAT 4
    FLAG:6 = FLAG:6 * 10 + COUNT
REND
DO
    FLAG:7++
LOOP FLAG:7 < 2
QUIT
@CHAIN
JUMP CHAIN2
THROW returned to first JUMP
@CHAIN2
TRYJUMPLIST
    FUNC MISSING
    FUNC WORK
ENDFUNC
THROW returned to second JUMP
@WORK
FLAG:8++
RETURN
"#,
        "",
        false,
    );
    quit(&mut process);
    assert_eq!(flags(&process, 9), [2, 2, 3, 5, 9, 3, 123, 2, 4]);
}


#[test]
fn methods_have_isolated_dynamic_and_persistent_static_storage() {
    let (_root, _saves, mut process) = fixture(
        r#"
@SYSTEM_TITLE
FLAG:0 = RECURSE(5)
FLAG:1 = RECURSE(2)
FLAG:2 = STATIC_COUNTER()
FLAG:3 = STATIC_COUNTER()
FLAG:4 = STRLENS(MESSAGE())
CALLF SIDE_EFFECT()
CALLFORMF %"SIDE_EFFECT"%()
QUIT
@RECURSE(ARG)
#FUNCTION
#DIM DYNAMIC SNAPSHOT
SNAPSHOT = ARG
IF ARG > 0
    RETURNF RECURSE(ARG - 1) + SNAPSHOT
ENDIF
RETURNF SNAPSHOT
@STATIC_COUNTER
#FUNCTION
#DIM STATIC ACCUMULATOR
ACCUMULATOR++
RETURNF ACCUMULATOR
@MESSAGE
#FUNCTIONS
RETURNF "hello"
@SIDE_EFFECT
#FUNCTION
FLAG:5++
RETURNF 99
"#,
        "",
        false,
    );
    quit(&mut process);
    assert_eq!(flags(&process, 6), [15, 3, 1, 2, 5, 2]);
}

#[test]
fn method_recursion_is_bounded() {
    let script = r"
@SYSTEM_TITLE
FLAG:0 = RECURSE(99)
FLAG:1 = RECURSE(100)
QUIT
@RECURSE(ARG)
#FUNCTION
IF ARG > 0
    RETURNF RECURSE(ARG - 1)
ENDIF
RETURNF 42
";
    // Recursive evaluation uses the host stack as well as the runtime's own stack.
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(move || {
            let (_root, _saves, mut process) = fixture(script, "", false);
            assert_no_errors(&process);
            let error = process.run(10_000).unwrap_err();
            assert!(error.to_string().contains("呼び出しスタック"), "{error}");
            assert_eq!(flags(&process, 2), [42, 0]);
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn methods_reject_wait_and_input() {
    for instruction in ["WAIT", "INPUT"] {
        let script = format!(
            "@SYSTEM_TITLE\nCALLF BLOCKING()\nQUIT\n@BLOCKING\n#FUNCTION\n{instruction}\nRETURNF 1\n"
        );
        let (_root, _saves, process) = fixture(&script, "", false);
        assert!(process.game().diag.warnings().iter().any(|warning| {
            warning.level >= WarningLevel::Error && warning.message.contains(instruction)
        }));
        assert!(process.pending_input().is_none());
    }
}

#[test]
fn references_alias_private_and_builtin_arrays() {
    let (_root, _saves, mut process) = fixture(
        r#"
@SYSTEM_TITLE
#DIM DYNAMIC PRIVATE_ARRAY, 3
#DIM REF ALIAS, 0
REF ALIAS, PRIVATE_ARRAY
ALIAS:1 = 10
REFBYNAME ALIAS, "PRIVATE_ARRAY"
ALIAS:1 += 1
FLAG:0 = PRIVATE_ARRAY:1
REF ALIAS, FLAG
ALIAS:1 = 20
REFBYNAME ALIAS, "FLAG"
ALIAS:1 += 2
REFBYNAME ALIAS, "MISSING"
FLAG:2 = RESULT
QUIT
"#,
        "",
        false,
    );
    quit(&mut process);
    assert_eq!(flags(&process, 3), [11, 22, 0]);
}

#[test]
fn print_data_styles_and_wait() {
    let (_root, _saves, mut process) = fixture(
        r#"
@SYSTEM_TITLE
PRINT Hello
PRINTL  world
PRINTFORML formatted {2 + 3}
PRINTDATAL
    DATA shown
ENDDATA
STRDATA STR:0
    DATAFORM stored {2 + 3}
ENDDATA
SIF STR:0 != "stored 5"
    THROW STRDATA did not store the formatted row
SKIPDISP 1
PRINTL hidden
NOSKIP
    PRINTL visible
ENDNOSKIP
PRINTL hidden again
SKIPDISP 0
SETCOLOR 0x123456
FONTSTYLE 1
ALIGNMENT CENTER
BAR 2, 4, 8
PRINTL
DRAWLINE
PRINTW ready
FLAG:0 = 1
QUIT
"#,
        "",
        false,
    );
    wait(&mut process, InputResponse::AnyKey);
    let style = process.console().style();
    assert_eq!(style.fore_color, Some(0x123456));
    assert_eq!(style.font_style, 1);
    assert_eq!(style.align, emuera_runtime::ConsoleAlign::Center);
    assert_eq!(flags(&process, 1), [0]);
    let lines: Vec<_> = (0..process.console().line_count())
        .rev()
        .map(|i| process.console().html_get_printed_str(i).unwrap())
        .collect();
    assert!(lines.iter().any(|line| line.contains("Hello")));
    assert!(lines.iter().any(|line| line.contains("world")));
    assert!(lines.iter().any(|line| line.contains("formatted 5")));
    assert!(lines.iter().any(|line| line.contains("shown")));
    assert!(lines.iter().any(|line| line.contains("visible")));
    assert!(lines.iter().any(|line| line.contains("ready")));
    let replacement = &process.game().replace;
    let bar = format!(
        "[{}{}]",
        replacement.bar_char1.to_string().repeat(4),
        replacement.bar_char2.to_string().repeat(4)
    );
    assert!(lines.contains(&bar));
    assert!(lines.iter().any(|line| {
        line.chars().count() > 8 && line.chars().all(|character| character == '-')
    }));
    assert!(!lines.iter().any(|line| line.contains("hidden")));
    quit(&mut process);
    assert_eq!(flags(&process, 1), [1]);
}

#[test]
fn arithmetic_and_array_instructions() {
    let (_root, _saves, mut process) = fixture(
        r#"
@SYSTEM_TITLE
#DIM VALUES, 4
#DIM OTHER_VALUES, 4
#DIMS PARTS, 8
FLAG:0 = 3
TIMES FLAG:0, 2.5
POWER FLAG:1, 2, 5
SWAP FLAG:0, FLAG:1
SETBIT FLAG:1, 3
CLEARBIT FLAG:1, 0
INVERTBIT FLAG:1, 1
VARSET VALUES, 7
VALUES:0 = 4
VALUES:2 = 2
ARRAYSORT VALUES, FORWARD
ARRAYSHIFT VALUES, 1, 9
ARRAYREMOVE VALUES, 2, 1
ARRAYCOPY "VALUES", "OTHER_VALUES"
FLAG:2 = OTHER_VALUES:0 * 1000 + OTHER_VALUES:1 * 100 + OTHER_VALUES:2 * 10 + OTHER_VALUES:3
SPLIT "a,b,c", ",", PARTS, FLAG:3
SIF PARTS:1 != "b"
    THROW SPLIT did not write its second field
HTML_TAGSPLIT "a<b>c</b>", PARTS, FLAG:4
SIF PARTS:1 != "<b>"
    THROW HTML_TAGSPLIT did not preserve the tag
QUIT
"#,
        "",
        false,
    );
    quit(&mut process);
    assert_eq!(flags(&process, 5), [32, 12, 9270, 3, 4]);
}

#[test]
fn character_instructions_preserve_identity_and_data() {
    let (_root, _saves, mut process) = fixture(
        r"
@SYSTEM_TITLE
ADDCHARA 0, 1
CVARSET CFLAG, 0, 8
SWAPCHARA 0, 1
FLAG:0 = NO:0
FLAG:1 = CFLAG:1:0
ADDCOPYCHARA 0
COPYCHARA 1, 0
FLAG:2 = NO:0
DELCHARA 1
SORTCHARA NO, BACK
FLAG:3 = NO:0
PICKUPCHARA 1
FLAG:4 = CHARANUM
FLAG:5 = NO:0
TARGET = 0
UP:0 = 3
UPCHECK
CUP:0:0 = 4
CUPCHECK 0
STAIN:0:0 = 63
RESET_STAIN 0
FLAG:6 = STAIN:0:0
FLAG:7 = PALAM:0:0
FLAG:8 = CUP:0:0 + UP:0
QUIT
",
        "",
        false,
    );
    quit(&mut process);
    assert_eq!(flags(&process, 9), [1, 8, 0, 0, 1, 1, 0, 7, 0]);
}

fn save_roundtrip(binary: bool) {
    let (_root, _saves, mut process) = fixture(
        r#"
@SYSTEM_TITLE
ADDCHARA 1
CFLAG:0:0 = 42
GLOBAL:0 = 71
SAVEGLOBAL
GLOBAL:0 = 0
LOADGLOBAL
SIF RESULT != 1 || GLOBAL:0 != 71
    THROW global roundtrip failed
SAVECHARA "guest", "character roundtrip", 0
SIF CHKCHARADATA("guest") != 0
    THROW character save is invalid
SIF FIND_CHARADATA("*") != 1
    THROW character save is missing from search
DELCHARA 0
LOADCHARA "guest"
SIF RESULT != 1 || CHARANUM != 1 || NO:0 != 1 || CFLAG:0:0 != 42
    THROW character roundtrip failed
FLAG:0 = 73
SAVEDATA 3, "slot roundtrip"
SIF CHKDATA(3) != 0
    THROW slot is invalid
FLAG:0 = 0
DELCHARA 0
LOADDATA 3
THROW LOADDATA returned to the caller
@SYSTEM_LOADEND
SIF FLAG:0 != 73 || CHARANUM != 1 || NO:0 != 1 || CFLAG:0:0 != 42
    THROW slot roundtrip failed
DELDATA 3
FLAG:1 = CHKDATA(3)
QUIT
"#,
        "",
        binary,
    );
    quit(&mut process);
    assert_eq!(flags(&process, 2), [73, 1]);
}

#[test]
fn script_save_roundtrip_text() {
    save_roundtrip(false);
}

#[test]
fn script_save_roundtrip_binary() {
    save_roundtrip(true);
}

#[test]
fn real_variant_reaches_shop_headlessly() {
    let root = Path::new(r"E:\AI_temp\Emuera1824+v24\era紅魔館protoNTR");
    if !root.try_exists().unwrap() {
        eprintln!("skipping real-variant smoke test: {} is missing", root.display());
        return;
    }
    let saves = TempDir::new();
    let mut process = boot(root, &saves, None);
    assert_no_errors(&process);
    let mut choices = 0;
    for _ in 0..256 {
        match run(&mut process) {
            RunOutcome::WaitInput(request) => {
                if process.state().system_state() == SystemStateCode::ShopWaitInput {
                    assert!(choices >= 2, "title/mode input was not consumed");
                    return;
                }
                let function = process.console().current_function();
                let response = match request.input_type {
                    InputType::EnterKey => InputResponse::Enter,
                    InputType::AnyKey => InputResponse::AnyKey,
                    InputType::IntButton | InputType::IntValue => {
                        choices += 1;
                        assert!(
                            choices <= 64,
                            "too many choices before shop: {function} {request:?}"
                        );
                        let last_line = process.console().html_get_printed_str(0).unwrap();
                        InputResponse::Int(match function {
                            "CUSTOM_TERMINAL" => 1000,
                            "CHARA_CUSTUM" | "体詳細設定１" | "CLOTHES_EX"
                                if last_line.contains("設定完了") =>
                            {
                                999
                            }
                            "日付初期設定" => 2,
                            "寝間着設定" if last_line.contains("[999] OK") => 999,
                            "体詳細設定２" if last_line.contains("[99] 完了") => 99,
                            "CLOTHES_SYSTEM" => 100,
                            _ => 0,
                        })
                    }
                    InputType::StrValue => {
                        InputResponse::Str("SmokeTest".into())
                    }
                    _ => panic!("unexpected request before shop: {request:?}"),
                };
                process.submit_input(response).unwrap();
            }
            RunOutcome::Await { .. } => {}
            outcome => panic!("stopped before shop: {outcome:?}"),
        }
    }
    panic!("did not reach shop within 256 headless interactions");
}


#[test]
fn character_array_reference_declaration_is_rejected() {
    let (_root, _saves, process) = fixture(
        r#"
@SYSTEM_TITLE
#DIM CHARADATA REF ALIAS, 0
REF ALIAS, CUSTOM
REFBYNAME ALIAS, "CUSTOM"
QUIT
"#,
        "#DIM CHARADATA CUSTOM, 3\n",
        false,
    );
    assert!(process.game().diag.warnings().iter().any(|warning| {
        warning.level >= WarningLevel::Error
            && warning.message.contains("CHARADATA")
            && warning.message.contains("ローカル変数")
    }));
}

#[test]
fn save_dir_isolation_for_savetext_and_outputlog() {
    let (root, saves, mut process) = fixture(
        r#"
@SYSTEM_TITLE
SIF SAVETEXT("secret text", 2, 1) != 1 || LOADTEXT(2) != "secret text"
    THROW savetext roundtrip failed
PRINTL hello log
OUTPUTLOG
QUIT
"#,
        "",
        true,
    );
    quit(&mut process);
    let sav_dir = emuera_runtime::save_load::resolve_sav_dir(&saves.0, &process.game().config);
    assert!(sav_dir.join("txt02.txt").is_file());
    assert!(!root.0.join("txt02.txt").exists());
    assert!(!root.0.join("sav").join("txt02.txt").exists());
    assert!(saves.0.join("emuera.log").is_file());
    assert!(!root.0.join("emuera.log").exists());
}

#[test]
fn times_uses_decimal_precision_and_config_fallback() {
    let (_root, _saves, mut exact) = fixture(
        r#"
@SYSTEM_TITLE
FLAG:0 = 100
TIMES FLAG:0, 0.29
FLAG:1 = -100
TIMES FLAG:1, 0.29
QUIT
"#,
        "",
        true,
    );
    quit(&mut exact);
    assert_eq!(flags(&exact, 2), [29, -29]);

    let (_root2, _saves2, mut approx) = fixture(
        r#"
@SYSTEM_TITLE
FLAG:0 = 100
TIMES FLAG:0, 0.29
QUIT
"#,
        "",
        true,
    );
    approx.game_mut().config.times_not_rigorous_calculation = true;
    quit(&mut approx);
    assert_eq!(flags(&approx, 1), [28]);
}

#[test]
fn calltrain_snapshots_commands_and_stopcalltrain_calls_end() {
    let (_root, _saves, mut proc) = fixture(
        r#"
@EVENTFIRST
ADDCHARA 0
BEGIN TRAIN
@EVENTTRAIN
SELECTCOM:1 = 0
SELECTCOM:2 = 0
CALLTRAIN 2
SELECTCOM:1 = 99
SELECTCOM:2 = 99
@COM_ABLE0
RETURN 1
@SHOW_STATUS
@SHOW_USERCOM
@COM0
FLAG:0 += 1
IF FLAG:0 == 2
    STOPCALLTRAIN
    FLAG:1 = 10
ENDIF
RETURN 1
@CALLTRAINEND
FLAG:2 += 20
@SOURCE_CHECK
@EVENTCOMEND
SIF FLAG:0 == 2
    QUIT
"#,
        "",
        true,
    );
    wait(&mut proc, InputResponse::Int(0));
    // @EVENTCOMEND waits after command 1 unless WAIT runs; command 2 triggers QUIT cleanly.
    wait(&mut proc, InputResponse::Enter);
    quit(&mut proc);
    assert_eq!(flags(&proc, 3), [2, 10, 20]);

    let (_root2, _saves2, mut neg_proc) = fixture(
        r#"
@SYSTEM_TITLE
CALLTRAIN -1
QUIT
"#,
        "",
        true,
    );
    assert!(neg_proc.run(1_000_000).is_err());
}

#[test]
fn eventcomend_wait_suppresses_duplicate_system_wait() {
    let (_root, _saves, mut proc) = fixture(
        r#"
@EVENTFIRST
ADDCHARA 0
BEGIN TRAIN
@SHOW_STATUS
FLAG:3 += 1
@COM_ABLE0
RETURN 1
@SHOW_USERCOM
@COM0
FLAG:0 += 1
RETURN 1
@SOURCE_CHECK
@EVENTCOMEND
FLAG:1 += 1
WAIT
FLAG:2 += 1
"#,
        "",
        true,
    );
    // Choose New Game at default Title screen.
    wait(&mut proc, InputResponse::Int(0));
    // Select COM0 at TrainWaitInput.
    wait(&mut proc, InputResponse::Int(0));
    // Answer the WAIT inside @EVENTCOMEND; there must NOT be a second wait before the next turn.
    wait(&mut proc, InputResponse::Enter);
    assert_eq!(flags(&proc, 4), [1, 1, 0, 1]);
    // Next run must immediately reach TrainWaitInput for turn 2 (FLAG:3 incremented to 2).
    let RunOutcome::WaitInput(req) = run(&mut proc) else {
        panic!("expected TrainWaitInput on next turn");
    };
    assert_eq!(req.input_type, InputType::IntValue);
    assert_eq!(flags(&proc, 4), [1, 1, 1, 2]);
}

#[test]
fn malformed_or_oversized_save_is_rejected_atomically() {
    let (_root, saves, mut proc) = fixture(
        r#"
@SYSTEM_TITLE
FLAG:0 = 777
QUIT
"#,
        "",
        true,
    );
    quit(&mut proc);
    assert_eq!(flags(&proc, 1), [777]);

    let sav_dir = emuera_runtime::save_load::resolve_sav_dir(&saves.0, &proc.game().config);
    fs::create_dir_all(&sav_dir).unwrap();

    // Craft a Binary 1808 save declaring an oversized 1D FLAG array (> 1 << 20).
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&0x0A1A_0A0D_4152_4589u64.to_le_bytes());
    bytes.extend_from_slice(&1808u32.to_le_bytes());
    bytes.extend_from_slice(&0u32.to_le_bytes());
    bytes.push(0u8); // EraSaveFileType::Normal
    bytes.extend_from_slice(&12345i64.to_le_bytes());
    bytes.extend_from_slice(&1000i64.to_le_bytes());
    bytes.push(0u8); // empty description string
    bytes.extend_from_slice(&0i64.to_le_bytes()); // 0 characters
    let name_utf16: Vec<u8> = "FLAG".encode_utf16().flat_map(u16::to_le_bytes).collect();
    bytes.push(0x01u8); // T_INT_ARRAY
    bytes.push(name_utf16.len() as u8);
    bytes.extend_from_slice(&name_utf16);
    bytes.extend_from_slice(&((1i32 << 20) + 1).to_le_bytes());
    bytes.push(0xFFu8);
    fs::write(sav_dir.join("save00.sav"), &bytes).unwrap();

    let (config, replace, constant, idents, vars) = {
        let g = proc.game_mut();
        (
            g.config.clone(),
            g.replace.clone(),
            g.constant.clone(),
            g.idents.clone(),
            &mut g.var_data,
        )
    };
    let err = emuera_runtime::save_load::load_from(
        &saves.0, 0, &config, &replace, &constant, &idents, vars,
    );
    assert!(err.is_err());
    assert_eq!(flags(&proc, 1), [777]);

    // Crafted file claiming 10,000 characters with a truncated body must also leave vars intact.
    let mut trunc = Vec::new();
    trunc.extend_from_slice(&0x0A1A_0A0D_4152_4589u64.to_le_bytes());
    trunc.extend_from_slice(&1808u32.to_le_bytes());
    trunc.extend_from_slice(&0u32.to_le_bytes());
    trunc.push(0u8);
    trunc.extend_from_slice(&12345i64.to_le_bytes());
    trunc.extend_from_slice(&1000i64.to_le_bytes());
    trunc.push(0u8);
    trunc.extend_from_slice(&10_000i64.to_le_bytes());
    fs::write(sav_dir.join("save01.sav"), &trunc).unwrap();

    let (config, replace, constant, idents, vars) = {
        let g = proc.game_mut();
        (
            g.config.clone(),
            g.replace.clone(),
            g.constant.clone(),
            g.idents.clone(),
            &mut g.var_data,
        )
    };
    let err2 = emuera_runtime::save_load::load_from(
        &saves.0, 1, &config, &replace, &constant, &idents, vars,
    );
    assert!(err2.is_err());
    assert_eq!(flags(&proc, 1), [777]);
}


