use std::{ffi::OsString, fs, path::{Path, PathBuf}, sync::atomic::{AtomicUsize, Ordering}};

use emuera_console::{CbgLayerKind, CbgLayerView, CbgViewSnapshot};
use emuera_runtime::InputType;
use emuera_tauri::session::{AppSession, HostInput, SessionSnapshot, StartupArgs, handle_emuera_asset_request};

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target");
        fs::create_dir_all(&root).unwrap();
        loop {
            let path = root.join(format!("ipc-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("{error}"),
            }
        }
    }

    fn write(&self, file: &str, text: &str) {
        fs::write(self.0.join(file), format!("\u{feff}{text}")).unwrap();
    }
}

impl Drop for TempDir {
    fn drop(&mut self) { fs::remove_dir_all(&self.0).unwrap(); }
}

fn fixture(script: &str) -> TempDir {
    let game = TempDir::new();
    fs::create_dir(game.0.join("csv")).unwrap();
    fs::create_dir(game.0.join("erb")).unwrap();
    game.write("csv/GAMEBASE.CSV", "コード,12345\nバージョン,1000\n");
    game.write("erb/test.erb", &format!("@SYSTEM_TITLE\n{script}\n"));
    game
}

fn assert_loaded(snapshot: &SessionSnapshot) {
    assert!(snapshot.loaded && snapshot.error.is_none(), "{:?}\n{:?}", snapshot.error, snapshot.warnings);
}

#[test]
fn startup_and_failed_load() {
    let args = StartupArgs::parse(["emuera", "--unknown", "-debug", "--save-dir", "s"].map(OsString::from));
    assert_eq!(args.game_dir, None);
    assert_eq!(args.save_dir, Some(PathBuf::from("s")));
    assert!(args.debug_mode);
    let mut app = AppSession::from_startup(args);
    assert!(!app.get_session_state().loaded);
    let dir = TempDir::new();
    let failed = app.load_game(dir.0.clone(), None, false);
    assert!(!failed.loaded);
    assert!(failed.error.as_deref().unwrap().contains("csv folder"));
}

#[test]
fn text_input_and_system_command_gating() {
    let game = fixture("INPUTS\nPRINTFORML literal=%RESULTS%\nINPUT\nPRINTFORML int=%TOSTR(RESULT)%\nWAIT");
    game.write("emuera.config", "UseDebugCommand:YES\n");
    let save = TempDir::new();
    let mut app = AppSession::new();
    let initial = app.load_game(game.0.clone(), Some(save.0.clone()), false);
    assert_loaded(&initial);
    assert_eq!(initial.pending_input.as_ref().unwrap().input_type, InputType::StrValue);
    // H4: @debug runs when UseDebugCommand is enabled, preserves pending_input
    let debug = app.submit_text_input("@1+2".into(), false, false);
    assert_eq!(debug.pending_input, initial.pending_input);
    assert!(debug.error.is_none(), "{:?}", debug.error);
    assert!(app.get_plain_log().contains('3'));
    // v20 literal '@' passes through cleanly at StrValue
    let literal = app.submit_text_input("@".into(), false, false);
    assert_eq!(literal.pending_input.as_ref().unwrap().input_type, InputType::IntValue);
    assert!(app.get_plain_log().contains("literal=@"));
    // Literal '@' at IntValue is rejected as invalid int (NOT treated as empty system cmd)
    let bad_at = app.submit_text_input("@".into(), false, false);
    assert!(bad_at.rejected);
    // @1+2 clicked by mouse (by_mouse=true) must NOT invoke debug command
    let clicked_at = app.submit_text_input("@1+2".into(), false, true);
    assert!(clicked_at.rejected);
    assert!(app.submit_text_input("x".into(), false, false).rejected);
    let saved = app.output_log(false).unwrap().saved_path;
    assert_eq!(saved.parent(), Some(save.0.as_path()));
    assert_eq!(saved.file_name().unwrap().len(), 19);
    // Move to WAIT then invoke built-in @OUTPUTLOG & @QUIT even when UseDebugCommand=false
    let _ = app.submit_text_input("42".into(), false, false);
    assert!(app.get_plain_log().contains("int=42"));
    let mut cfg = app.get_config().config;
    cfg.use_debug_command = false;
    app.save_config(cfg, false).unwrap();
    let blocked = app.submit_text_input("@1+2".into(), false, false);
    assert!(blocked.error.is_some());
    let outlog = app.submit_text_input("@OUTPUTLOG".into(), false, false);
    assert!(outlog.error.is_none(), "{:?}", outlog.error);
    assert!(save.0.join("emuera.log").is_file());
    assert!(app.submit_text_input("@QUIT".into(), false, false).quit);
}

#[test]
fn macro_multi_input_and_expansion() {
    let game = fixture("INPUT\nLOCAL = RESULT\nINPUT\nLOCAL += RESULT * 10\nINPUT\nPRINTFORML sum={LOCAL + RESULT * 100}\nWAIT\nQUIT");
    let mut app = AppSession::new();
    assert_loaded(&app.load_game(game.0.clone(), None, false));
    let b = app.submit_text_input("1\\n(2\\n)*2".into(), false, false);
    assert!(b.error.is_none(), "{:?}", b.error);
    assert!(b.quit);
    assert!(app.get_plain_log().contains("sum=221"));
}

#[test]
fn fixed_config_save_dir_isolation_and_reloading_scripts() {
    let game = fixture("PRINTL old script\nWAIT");
    game.write("csv/_fixed.config", "WindowX:801\n");
    let save = TempDir::new();
    let mut app = AppSession::new();
    assert_loaded(&app.load_game(game.0.clone(), Some(save.0.clone()), false));
    let state = app.get_config();
    assert_eq!(state.fixed_keys, ["WindowX"]);
    let mut config = state.config;
    config.window_x = 999;
    config.font_size = 22;
    let applied = app.save_config(config, false).unwrap();
    assert_eq!(applied.window_x, 801);
    assert_eq!(applied.font_size, 22);
    // M2: config saved into save_dir, leaving read-only game_dir untouched
    assert!(save.0.join("emuera.config").is_file());
    assert!(!game.0.join("emuera.config").exists());
    game.write("csv/_fixed.config", "");
    game.write("erb/test.erb", "@SYSTEM_TITLE\nPRINTL new script\nWAIT\n");
    let rebooted = app.reboot_game();
    assert_loaded(&rebooted);
    assert!(app.get_config().fixed_keys.is_empty());
    assert!(app.get_plain_log().contains("new script"));
    game.write("erb/test.erb", "@SYSTEM_TITLE\nPRINTL reloaded\nWAIT\n");
    assert_loaded(&app.reload_erb());
    assert!(app.get_plain_log().contains("reloaded"));
}

#[test]
fn protocol_asset_version_and_cbg_serde_contract() {
    // M10: plain text steps keep asset_version steady; GCREATE/SPRITECREATE/GOTO TITLE change it
    let game = fixture("PRINTL step1\nWAIT\nPRINTL step2\nWAIT\nGCREATE(1,2,2)\nSPRITECREATE(\"猫\",1)\nWAIT");
    let mut app = AppSession::new();
    let s0 = app.load_game(game.0.clone(), None, false);
    assert_loaded(&s0);
    let b_plain = app.submit_text_input("".into(), false, false);
    assert_eq!(b_plain.asset_version, s0.asset_version);
    let b1 = app.submit_text_input("".into(), false, false);
    assert_eq!(b1.asset_version, s0.asset_version + 2);
    for path in ["/sprite/%E7%8C%AB?t=1&v=1", "/graphics/1?v=1"] {
        let response = handle_emuera_asset_request(&mut app, path, 1);
        assert_eq!(response.status, 200, "{path}");
        assert_eq!(response.content_type, "image/png");
        assert_eq!(response.cache_control, "no-store");
        assert!(response.body.starts_with(b"\x89PNG\r\n\x1a\n"));
    }
    for path in ["/sprite/%FF", "/sprite/%", "/sprite/../erb/test.erb", "/sprite/..%2Ferb%2Ftest.erb", "/graphics/abc", "/erb/test.erb"] {
        assert_eq!(handle_emuera_asset_request(&mut app, path, 1).status, 404);
    }
    assert_loaded(&app.goto_title());
    assert_eq!(handle_emuera_asset_request(&mut app, "/graphics/1", 1).status, 404);
    app.submit_text_input("".into(), false, false);
    assert_loaded(&app.reboot_game());
    assert_eq!(handle_emuera_asset_request(&mut app, "/graphics/1", 1).status, 404);

    // C1 contract check: serialize real CbgViewSnapshot types
    let cbg = CbgViewSnapshot {
        layers: vec![
            CbgLayerView {
                kind: CbgLayerKind::Sprite { name: "N".into(), button_name: Some("H".into()) },
                x: 1, y: 2, dest_base_pos: (3, 4), zdepth: 5,
                is_button: true, button_value: 7, tooltip: Some("tip".into()), width: 10, height: 20,
            },
            CbgLayerView {
                kind: CbgLayerKind::Graphics { id: 3 },
                x: 0, y: 0, dest_base_pos: (0, 0), zdepth: -1,
                is_button: false, button_value: -1, tooltip: None, width: 8, height: 8,
            },
        ],
        has_button_map: true,
    };
    let json = serde_json::to_value(&cbg).unwrap();
    assert_eq!(json["layers"][0]["kind"]["Sprite"]["name"], "N");
    assert_eq!(json["layers"][0]["kind"]["Sprite"]["button_name"], "H");
    assert_eq!(json["layers"][1]["kind"]["Graphics"]["id"], 3);
}

#[test]
fn macros_debug_and_watch_persistence() {
    let game = fixture("WAIT");
    let save = TempDir::new();
    let mut app = AppSession::new();
    assert_loaded(&app.load_game(game.0.clone(), Some(save.0.clone()), true));
    assert_eq!(app.set_macro(2, 4, "入力").unwrap().macros[2][4], "入力");
    assert!(save.0.join("macro.txt").is_file());
    assert!(!game.0.join("macro.txt").exists());
    assert_loaded(&app.reboot_game());
    assert_eq!(app.get_macros().macros[2][4], "入力");
    let exprs = vec!["1+2".into(), "3+4".into()];
    app.save_watch_list(&exprs).unwrap();
    let raw_watch = fs::read(save.0.join("debug/watchlist.csv")).unwrap();
    assert!(raw_watch.ends_with(b"\r\n"));
    assert_eq!(app.load_watch_list().unwrap(), exprs);
    let state = app.get_debug_state(exprs);
    assert!(state.enabled);
    assert_eq!(state.watches[0].value, "3");
    let result = app.run_debug_command("1+2", true);
    assert!(result.ok, "{:?}", result.message);
    assert!(result.debug_console_log.contains('3'));
}

#[test]
fn host_input_origin_and_primitive_response() {
    let game = fixture(
        "GCREATE(2, 50, 50)\n\
         GCLEAR(2, 0xFF00007B)\n\
         CBGSETBMAPG(2)\n\
         INPUTMOUSEKEY\n\
         PRINTFORML {RESULT:0}/{RESULT:1}/{RESULT:2}/{RESULT:3}/{RESULT:4}\n\
         INPUTMOUSEKEY\n\
         PRINTFORML {RESULT:0}/{RESULT:1}/{RESULT:2}/{RESULT:3}/{RESULT:4}\n\
         QUIT"
    );
    let mut app = AppSession::new();
    let snapshot = app.load_game(game.0.clone(), None, false);
    assert_loaded(&snapshot);
    assert_eq!(snapshot.pending_input.unwrap().input_type, InputType::PrimitiveMouseKey);
    // Bottom-left inside client height 321: top-left (12, 300) -> MOUSEY = 300 - 321 = -21, live hit test on bmap bottom-left = 0x7B (123)
    let host = app.update_host_input(HostInput {
        mouse_x: Some(12), mouse_y: Some(300), client_width: Some(640), client_height: Some(321), is_active: Some(true),
        vk: Some(65), key_down: Some(true), mes_skip: Some(false),
    });
    assert_eq!(host.cbg_hit, 0x7B);
    let p = app.process_mut().unwrap();
    assert_eq!((p.console().mouse_x(), p.console().mouse_y()), (12, -21));
    assert!(p.console().is_active());
    assert_ne!(p.console().get_key(65), 0);
    // H1: mouse down -> kind=1, WinForms Left=0x100000, x=12, y=300-321=-21, live cbg_hit=123
    let mouse_batch = app.submit_primitive_input(1, 0x10_0000, None, Some(12), Some(300));
    assert!(mouse_batch.error.is_none(), "{:?}", mouse_batch.error);
    assert!(app.get_plain_log().contains("1/1048576/12/-21/123"));
    // H1: key down -> kind=3, vk=65, keydata=65 | Shift(0x10000) = 65601
    let key_batch = app.submit_primitive_input(3, 65, Some(0x1_0000), None, None);
    assert!(key_batch.quit, "{:?}", key_batch.error);
    assert!(app.get_plain_log().contains("3/65/65601/0/0"));
}

#[cfg(windows)]
#[test]
fn real_game_read_only_title_smoke() {
    let game = PathBuf::from(r"E:\AI_temp\Emuera1824+v24\era紅魔館protoNTR");
    let saves = TempDir::new();
    let mut app = AppSession::new();
    let snapshot = app.load_game(game, Some(saves.0.clone()), false);
    assert_loaded(&snapshot);
    assert_eq!(snapshot.pending_input.unwrap().input_type, InputType::IntButton);
    assert!(app.get_plain_log().contains("[0] 最初からはじめる"));
}

#[test]
fn timeout_only_resumes_the_matching_request() {
    let game = fixture("INPUTMOUSEKEY 1000\nPRINTFORML {RESULT:0}\nQUIT");
    let mut app = AppSession::new();
    let snapshot = app.load_game(game.0.clone(), None, false);
    assert_loaded(&snapshot);
    let pending = snapshot.pending_input.unwrap();
    let stale = app.submit_timeout(pending.id + 1);
    assert!(stale.rejected);
    assert_eq!(stale.pending_input, Some(pending.clone()));
    assert!(app.submit_timeout(pending.id).quit);
    assert!(app.get_plain_log().contains('4'));
}

#[test]
fn default_config_without_emuera_config_sets_window_geometry_and_clears_stale_client_size() {
    let game = fixture("WAIT");
    fs::write(
        game.0.join("csv/_default.config"),
        "ウィンドウ幅:940\r\nウィンドウ高さ:620\r\nフォントサイズ:17\r\n一行の高さ:17\r\n起動時のウィンドウ位置を指定する:YES\r\nウィンドウ位置X:120\r\nウィンドウ位置Y:80\r\nウィンドウの高さを可変にする:NO\r\nメニューを使用する:YES\r\n",
    )
    .unwrap();
    let mut app = AppSession::new();
    app.update_host_input(HostInput {
        client_width: Some(800),
        client_height: Some(600),
        ..Default::default()
    });
    let snap = app.load_game(game.0.clone(), None, false);
    assert_loaded(&snap);
    assert_eq!(snap.window_x, 940);
    assert_eq!(snap.window_y, 620);
    assert_eq!(snap.font_size, 17);
    assert_eq!(snap.line_height, 17);
    assert!(snap.set_window_pos);
    assert_eq!(snap.window_pos_x, 120);
    assert_eq!(snap.window_pos_y, 80);
    assert!(!snap.sizable_window);
    assert_eq!(
        app.window_geometry(),
        Some(emuera_tauri::session::WindowGeometry {
            title: "Emuera".into(),
            inner_width: 957,
            // 620 + (input bar 46 - line height 17) + stage vertical padding 16; the native menu bar is non-client.
            inner_height: 665,
            sizable_window: false,
            set_window_pos: true,
            window_pos_x: 120,
            window_pos_y: 80,
            window_maximized: false,
        })
    );
    let cfg = app.get_config().config;
    assert_eq!(app.process_mut().unwrap().console().client_width(&cfg), 940);
}

#[test]
fn config_state_carries_defaults_and_batches_do_not_resend_snapshot_warnings() {
    let game = fixture("WAIT");
    let mut app = AppSession::new();
    let snap = app.load_game(game.0.clone(), None, false);
    assert_loaded(&snap);
    let state = app.get_config();
    assert_eq!(
        serde_json::to_value(&state.defaults).unwrap(),
        serde_json::to_value(emuera_core::Config::default()).unwrap()
    );
    let _ = app.get_session_state();
    assert!(app.continue_run().warnings.is_empty(), "warnings already in the snapshot are not sent again");
}
