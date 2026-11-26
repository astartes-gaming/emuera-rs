use std::{cell::Cell, ffi::OsString, fs, path::{Path, PathBuf}, time::{Duration, Instant, SystemTime, UNIX_EPOCH}};

use emuera_console::{CbgViewSnapshot, DisplayLine, FrontendEvent, TooltipSettings};
use emuera_core::{Config, RgbColor, Warning, decode_era_bytes, encode_era_str};
use emuera_core::key_macro::{KeyMacroStore, MAX_FKEY, MAX_GROUP};
use emuera_runtime::{HeadlessConsole, InputRequest, InputResponse, InputType, Process, RunOutcome, RuntimeGame};
use serde::Serialize;

pub const ASSET_BASE_URL: &str = if cfg!(windows) { "http://emuera.localhost" } else { "emuera://localhost" };
pub type SessionResult<T> = Result<T, String>;

pub const WINDOW_SCROLLBAR_WIDTH: i32 = 17;
/// Height of the HTML input bar. The menu bar is native (non-client area), so it is not
/// part of the inner size.
pub const WINDOW_INPUTBAR_HEIGHT: i32 = 46;
/// Vertical padding around the stage (.viewport 6px top + 6px bottom, .lines 4px bottom) so
/// rows never kiss or clip against the top menu bar or bottom input bar.
pub const WINDOW_STAGE_PAD_Y: i32 = 16;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowGeometry {
    pub title: String,
    pub inner_width: i32,
    pub inner_height: i32,
    pub sizable_window: bool,
    pub set_window_pos: bool,
    pub window_pos_x: i32,
    pub window_pos_y: i32,
    pub window_maximized: bool,
}

impl WindowGeometry {
    pub fn from_config(config: &Config, title: String) -> Self {
        let base_w = config.window_x.max(128);
        let base_h = config.window_y.max(128);
        let input_extra = (WINDOW_INPUTBAR_HEIGHT - config.line_height).max(0);
        Self {
            title,
            inner_width: base_w.saturating_add(WINDOW_SCROLLBAR_WIDTH),
            inner_height: base_h.saturating_add(input_extra).saturating_add(WINDOW_STAGE_PAD_Y),
            sizable_window: config.sizable_window,
            set_window_pos: config.set_window_pos,
            window_pos_x: config.window_pos_x,
            window_pos_y: config.window_pos_y,
            window_maximized: config.window_maximized,
        }
    }

    pub fn same_frame(&self, other: &Self) -> bool {
        self.inner_width == other.inner_width
            && self.inner_height == other.inner_height
            && self.sizable_window == other.sizable_window
            && self.set_window_pos == other.set_window_pos
            && self.window_pos_x == other.window_pos_x
            && self.window_pos_y == other.window_pos_y
            && self.window_maximized == other.window_maximized
    }
}

#[derive(Default, Debug, PartialEq, Eq)]
pub struct StartupArgs {
    pub game_dir: Option<PathBuf>,
    pub save_dir: Option<PathBuf>,
    pub debug_mode: bool,
}

impl StartupArgs {
    pub fn parse(args: impl IntoIterator<Item = OsString>) -> Self {
        let mut result = Self::default();
        let mut args = args.into_iter().skip(1).peekable();
        while let Some(arg) = args.next() {
            match arg.to_str() {
                Some("--debug" | "-debug") => result.debug_mode = true,
                Some("--save-dir") => {
                    if args.peek().is_some_and(|next| !next.to_string_lossy().starts_with('-')) {
                        result.save_dir = args.next().map(PathBuf::from);
                    }
                }
                Some(flag) if flag.starts_with('-') => {}
                _ if result.game_dir.is_none() => result.game_dir = Some(PathBuf::from(arg)),
                _ => {}
            }
        }
        result
    }
}

#[derive(Serialize)]
pub struct SessionSnapshot {
    pub loaded: bool,
    pub game_dir: Option<PathBuf>,
    pub save_dir: Option<PathBuf>,
    pub debug_mode: bool,
    pub title: String,
    pub bg_color: RgbColor,
    pub fore_color: RgbColor,
    pub focus_color: RgbColor,
    pub log_color: RgbColor,
    pub font_name: String,
    pub font_size: i32,
    pub line_height: i32,
    pub window_x: i32,
    pub window_y: i32,
    pub sizable_window: bool,
    pub set_window_pos: bool,
    pub window_pos_x: i32,
    pub window_pos_y: i32,
    pub window_maximized: bool,
    pub scroll_height: i32,
    pub max_log: i32,
    pub use_mouse: bool,
    pub use_menu: bool,
    pub use_key_macro: bool,
    pub use_debug_command: bool,
    pub allow_long_input_by_mouse: bool,
    pub lines: Vec<DisplayLine>,
    pub tooltip: Option<TooltipSettings>,
    pub cbg: CbgViewSnapshot,
    pub anime_timer_ms: i32,
    pub asset_version: u64,
    pub asset_base_url: &'static str,
    pub pending_input: Option<InputRequest>,
    pub running: bool,
    pub quit: bool,
    pub error: Option<String>,
    pub warnings: Vec<Warning>,
}

#[derive(Serialize)]
pub struct StepBatch {
    pub events: Vec<FrontendEvent>,
    pub pending_input: Option<InputRequest>,
    pub await_ms: Option<i64>,
    pub step_limit_reached: bool,
    pub rejected: bool,
    pub quit: bool,
    pub error: Option<String>,
    pub anime_timer_ms: i32,
    pub asset_version: u64,
    pub asset_base_url: &'static str,
    /// Warnings raised since the previous snapshot/batch (the snapshot carries the full list).
    pub warnings: Vec<Warning>,
}

#[derive(Serialize)]
pub struct ConfigState {
    pub config: Config,
    pub fixed_keys: Vec<String>,
    /// Built-in defaults, for the config dialog's "reset to default".
    pub defaults: Config,
}

#[derive(Serialize)]
pub struct MacroState {
    pub groups: Vec<String>,
    pub macros: Vec<Vec<String>>,
}

#[derive(Serialize)]
pub struct DebugState {
    pub enabled: bool,
    pub trace: String,
    pub console_log: String,
    pub watches: Vec<Watch>,
}

#[derive(Serialize)]
pub struct Watch {
    pub expr: String,
    pub value: String,
}

#[derive(Serialize)]
pub struct DebugResponse {
    pub ok: bool,
    pub message: Option<String>,
    pub events: Vec<FrontendEvent>,
    pub debug_console_log: String,
}

#[derive(Serialize)]
pub struct SavedLog {
    pub saved_path: PathBuf,
}

#[derive(Default)]
pub struct HostInput {
    pub mouse_x: Option<i32>,
    pub mouse_y: Option<i32>,
    pub client_width: Option<i32>,
    pub client_height: Option<i32>,
    pub is_active: Option<bool>,
    pub vk: Option<i32>,
    pub key_down: Option<bool>,
    pub mes_skip: Option<bool>,
}

#[derive(Serialize)]
pub struct HostState {
    pub cbg_hit: i32,
}

pub struct AppSession {
    process: Option<Process>,
    macros: KeyMacroStore,
    game_dir: Option<PathBuf>,
    save_dir: Option<PathBuf>,
    debug_mode: bool,
    error: Option<String>,
    warnings: Vec<Warning>,
    /// How many of `warnings` the frontend has already received.
    warnings_sent: Cell<usize>,
    anime_timer_ms: i32,
    load_seq: u64,
    mouse_pos: (i32, i32),
    client_width: Option<i32>,
    client_height: Option<i32>,
    step_budget: u64,
    outcome: Option<RunOutcome>,
    await_until: Option<Instant>,
    quit: bool,
    bg_color: Option<RgbColor>,
    tooltip: Option<TooltipSettings>,
    cbg: CbgViewSnapshot,
}

impl Default for AppSession {
    fn default() -> Self {
        Self {
            process: None, macros: KeyMacroStore::new(), game_dir: None, save_dir: None,
            debug_mode: false, error: None, warnings: Vec::new(), warnings_sent: Cell::new(0), anime_timer_ms: 0,
            load_seq: 0, mouse_pos: (0, 0), client_width: None, client_height: None, step_budget: 50_000,
            outcome: None, await_until: None, quit: false, bg_color: None, tooltip: None, cbg: CbgViewSnapshot::default(),
        }
    }
}

impl AppSession {
    pub fn new() -> Self { Self::default() }

    pub(crate) fn set_error(&mut self, msg: impl Into<String>) {
        self.error = Some(msg.into());
    }

    pub fn from_startup(args: StartupArgs) -> Self {
        let mut session = Self { debug_mode: args.debug_mode, save_dir: args.save_dir.clone(), ..Self::default() };
        if let Some(game_dir) = args.game_dir {
            session.load_game(game_dir, args.save_dir, args.debug_mode);
        }
        session
    }

    pub fn process_mut(&mut self) -> Option<&mut Process> { self.process.as_mut() }

    fn config(&self) -> Config {
        self.process.as_ref().map(|p| p.game().config.clone()).unwrap_or_default()
    }

    fn effective_client_size(&self) -> (i32, i32) {
        let c = self.config();
        (self.client_width.unwrap_or(c.window_x), self.client_height.unwrap_or(c.window_y))
    }

    fn current_asset_version(&self) -> u64 {
        let content_rev = self.process.as_ref().map_or(0, |p| p.contents().asset_revision());
        self.load_seq.saturating_mul(1_000_000).saturating_add(content_rev)
    }

    fn pending(&self) -> Option<InputRequest> {
        if self.quit { return None; }
        self.process.as_ref()?.pending_input().cloned()
    }

    fn storage_root(&self) -> SessionResult<&Path> {
        self.save_dir.as_deref().or(self.game_dir.as_deref()).ok_or_else(|| "No game directory".into())
    }

    pub fn load_seq(&self) -> u64 { self.load_seq }

    /// The script's SETTITLE, else GAMEBASE.CSV's window title (C# `MainWindow.Text =
    /// GameBase.ScriptWindowTitle` at startup), else "Emuera".
    fn window_title(&self) -> String {
        let Some(process) = self.process.as_ref() else { return "Emuera".into(); };
        process.console().window_title().map(str::to_owned)
            .unwrap_or_else(|| process.game().var_data.game_base.window_title.clone())
    }

    pub fn window_geometry(&self) -> Option<WindowGeometry> {
        self.process.as_ref()?;
        Some(WindowGeometry::from_config(&self.config(), self.window_title()))
    }

    pub fn get_session_state(&self) -> SessionSnapshot {
        let c = self.config();
        let console = self.process.as_ref().map(Process::console);
        self.warnings_sent.set(self.warnings.len());
        SessionSnapshot {
            loaded: console.is_some(), game_dir: self.game_dir.clone(), save_dir: self.save_dir.clone(),
            debug_mode: self.debug_mode, title: self.window_title(),
            bg_color: self.bg_color.unwrap_or(c.back_color), fore_color: c.fore_color, focus_color: c.focus_color,
            log_color: c.log_color, font_name: c.font_name, font_size: c.font_size, line_height: c.line_height,
            window_x: c.window_x, window_y: c.window_y, sizable_window: c.sizable_window,
            set_window_pos: c.set_window_pos, window_pos_x: c.window_pos_x, window_pos_y: c.window_pos_y,
            window_maximized: c.window_maximized, scroll_height: c.scroll_height, max_log: c.max_log,
            use_mouse: c.use_mouse, use_menu: c.use_menu, use_key_macro: c.use_key_macro,
            use_debug_command: c.use_debug_command, allow_long_input_by_mouse: c.allow_long_input_by_mouse,
            lines: console.map(|c| c.display_lines().to_vec()).unwrap_or_default(),
            tooltip: self.tooltip, cbg: self.cbg.clone(), anime_timer_ms: self.anime_timer_ms,
            asset_version: self.current_asset_version(), asset_base_url: ASSET_BASE_URL, pending_input: self.pending(),
            running: matches!(self.outcome, Some(RunOutcome::Await { .. } | RunOutcome::StepLimitReached { .. })),
            quit: self.quit, error: self.error.clone(), warnings: self.warnings.clone(),
        }
    }

    pub fn load_game(&mut self, game_dir: PathBuf, save_dir: Option<PathBuf>, debug_mode: bool) -> SessionSnapshot {
        if let Some(mut previous) = self.process.take() { previous.unload_all_contents(); }
        let macro_path = save_dir.as_ref().unwrap_or(&game_dir).join("macro.txt");
        self.game_dir = Some(game_dir.clone());
        self.save_dir = save_dir.clone();
        self.debug_mode = debug_mode;
        self.warnings.clear();
        self.macros = KeyMacroStore::new();
        self.error = None;
        self.outcome = None;
        self.await_until = None;
        self.quit = false;
        self.anime_timer_ms = 0;
        self.client_width = None;
        self.client_height = None;
        self.bg_color = None;
        self.tooltip = None;
        self.cbg = CbgViewSnapshot::default();
        self.load_seq = self.load_seq.saturating_add(1);

        match RuntimeGame::load_with_options(&game_dir, save_dir, debug_mode, false, false, &mut self.warnings) {
            Ok(mut game) => {
                self.warnings.extend(game.diag.drain());
                let mut console = HeadlessConsole::new();
                self.tooltip = Some(*console.tooltip());
                if let Err(error) = self.macros.load_from_file(&macro_path, game.config.use_language) {
                    self.warnings.push(Warning { message: error.to_string(), position: None, level: emuera_core::WarningLevel::Warn });
                }
                if self.client_width.is_some() || self.client_height.is_some() {
                    use emuera_runtime::RuntimeConsole;
                    console.set_client_size(
                        self.client_width.unwrap_or(game.config.window_x),
                        self.client_height.unwrap_or(game.config.window_y),
                    );
                }
                let mut process = Process::new(game, Box::new(console));
                match process.begin_title() {
                    Ok(()) => {
                        self.process = Some(process);
                        self.continue_run();
                    }
                    Err(error) => self.error = Some(error.to_string()),
                }
            }
            Err(error) => self.error = Some(error.to_string()),
        }
        self.get_session_state()
    }

    fn take_events(&mut self) -> Vec<FrontendEvent> {
        let Some(process) = self.process.as_mut() else { return Vec::new(); };
        let events = process.console_mut().take_frontend_events();
        for event in &events {
            match event {
                FrontendEvent::SetAnimeTimer(ms) => self.anime_timer_ms = *ms,
                FrontendEvent::SetBgColor(color) => self.bg_color = Some(*color),
                FrontendEvent::SetTooltipStyle(style) => self.tooltip = Some(*style),
                FrontendEvent::UpdateCbg(cbg) => self.cbg = cbg.clone(),
                _ => {}
            }
        }
        events
    }

    fn batch_with_events(&mut self, events: Vec<FrontendEvent>, rejected: bool, error: Option<String>) -> StepBatch {
        let sent = self.warnings_sent.get().min(self.warnings.len());
        let warnings = self.warnings[sent..].to_vec();
        self.warnings_sent.set(self.warnings.len());
        StepBatch {
            warnings,
            events, pending_input: self.pending(), rejected, quit: self.quit, error,
            await_ms: self.await_until.map(|until| {
                let ms = until.saturating_duration_since(Instant::now()).as_nanos().div_ceil(1_000_000);
                ms.min(i64::MAX as u128) as i64
            }),
            step_limit_reached: matches!(self.outcome, Some(RunOutcome::StepLimitReached { .. })),
            anime_timer_ms: self.anime_timer_ms, asset_version: self.current_asset_version(), asset_base_url: ASSET_BASE_URL,
        }
    }

    fn batch(&mut self, rejected: bool, error: Option<String>) -> StepBatch {
        let events = self.take_events();
        self.batch_with_events(events, rejected, error)
    }

    pub fn continue_run(&mut self) -> StepBatch {
        if self.await_until.is_some_and(|until| until > Instant::now()) {
            return self.batch(false, self.error.clone());
        }
        self.await_until = None;
        if !self.quit && let Some(process) = self.process.as_mut() {
            match process.run(self.step_budget) {
                Ok(outcome) => {
                    self.quit = outcome == RunOutcome::Quit;
                    if let RunOutcome::Await { ms } = outcome {
                        self.await_until = Instant::now().checked_add(Duration::from_millis(ms.max(0) as u64));
                    }
                    self.outcome = Some(outcome);
                    self.error = None;
                }
                Err(error) => {
                    self.error = Some(error.to_string());
                    self.outcome = None;
                }
            }
            self.warnings.extend(process.game_mut().diag.drain());
        }
        self.batch(false, self.error.clone())
    }

    fn submit(&mut self, response: InputResponse, mes_skip: bool) -> StepBatch {
        if self.pending().is_none() { return self.batch(true, None); }
        let process = self.process.as_mut().expect("pending input requires a process");
        if let Err(error) = process.submit_input(response) {
            return self.batch(true, Some(error.to_string()));
        }
        process.console_mut().set_messkip(mes_skip);
        self.continue_run()
    }

    fn handle_system_command(&mut self, text: &str, request: &InputRequest) -> StepBatch {
        if request.timelimit >= 0 {
            return self.batch(false, Some("タイマー系命令の待ち時間中はコマンドを入力できません".into()));
        }
        if let Some(process) = self.process.as_mut() {
            process.console_mut().print(text);
            process.console_mut().new_line();
        }
        let cmd = &text[1..];
        let trimmed = cmd.trim();
        if trimmed.eq_ignore_ascii_case("REBOOT") {
            let snap = self.reboot_game();
            let mut events = vec![
                FrontendEvent::ClearDisplay,
                FrontendEvent::SetTitle(snap.title),
                FrontendEvent::SetBgColor(snap.bg_color),
                FrontendEvent::UpdateCbg(snap.cbg),
                FrontendEvent::SetAnimeTimer(snap.anime_timer_ms),
            ];
            if let Some(tip) = snap.tooltip {
                events.push(FrontendEvent::SetTooltipStyle(tip));
            }
            if !snap.lines.is_empty() {
                events.push(FrontendEvent::PrintLines(snap.lines));
            }
            return self.batch_with_events(events, false, snap.error);
        }
        if trimmed.eq_ignore_ascii_case("OUTPUT") || trimmed.eq_ignore_ascii_case("OUTPUTLOG") {
            let err = self.storage_root().map(|r| r.join("emuera.log"))
                .and_then(|path| self.write_log_file(&path, false).map(|_| ())).err();
            return self.batch(false, err);
        }
        if trimmed.eq_ignore_ascii_case("QUIT") || trimmed.eq_ignore_ascii_case("EXIT") {
            self.quit = true;
            self.outcome = None;
            return self.batch(false, None);
        }
        if trimmed.eq_ignore_ascii_case("CONFIG") {
            return self.batch(false, None);
        }
        if trimmed.eq_ignore_ascii_case("DEBUG") {
            let err = (!self.debug_mode).then(|| "デバッグウインドウは-Debug引数付きで起動したときのみ使えます".to_string());
            return self.batch(false, err);
        }
        if !self.config().use_debug_command {
            return self.batch(false, Some("デバッグコマンドを使用できない設定になっています".into()));
        }
        let err = self.execute_debug(cmd, false).err();
        self.batch(false, err)
    }

    pub fn submit_text_input(&mut self, text: String, mes_skip: bool, by_mouse: bool) -> StepBatch {
        let Some(first_request) = self.pending() else { return self.batch(true, None); };
        // H4 / v20 parity: @ system commands only run for keyboard input, length > 1, non-OneInput.
        if !by_mouse && text.starts_with('@') && text.chars().count() > 1 && !first_request.one_input {
            return self.handle_system_command(&text, &first_request);
        }
        if !by_mouse && first_request.input_type == InputType::Void {
            return self.batch(false, None);
        }

        let cfg = self.config();
        let pieces: Vec<String> = if by_mouse {
            vec![text]
        } else {
            let expanded = if text.contains('(') { parse_input_str(&text) } else { text };
            split_macro_pieces(&expanded)
        };

        let mut all_events = Vec::new();
        for piece_raw in pieces {
            let Some(request) = self.pending() else { break; };
            if request.input_type == InputType::Void {
                break;
            }
            let has_skip_esc = !by_mouse && piece_raw.contains("\\e");
            let mut piece = if has_skip_esc { piece_raw.replace("\\e", "") } else { piece_raw };
            if request.one_input && (!cfg.allow_long_input_by_mouse || !by_mouse) {
                piece = piece.chars().take(1).collect();
            }
            let piece_skip = (mes_skip || has_skip_esc) && !request.stop_messkip;
            let response = match parse_single_response(&request, piece) {
                Ok(resp) => resp,
                Err(err_msg) => return self.batch_with_events(all_events, true, Some(err_msg)),
            };
            let mut batch = self.submit(response, piece_skip);
            all_events.append(&mut batch.events);
            if batch.rejected || batch.error.is_some() || batch.quit || batch.await_ms.is_some() {
                return self.batch_with_events(all_events, batch.rejected, batch.error);
            }
            if piece_skip {
                for _ in 0..256 {
                    let Some(next) = self.pending() else { break; };
                    if next.need_value || next.stop_messkip {
                        break;
                    }
                    let resp = if next.input_type == InputType::AnyKey { InputResponse::AnyKey } else { InputResponse::Enter };
                    let mut next_batch = self.submit(resp, true);
                    all_events.append(&mut next_batch.events);
                    if next_batch.rejected || next_batch.error.is_some() || next_batch.quit || next_batch.await_ms.is_some() {
                        return self.batch_with_events(all_events, next_batch.rejected, next_batch.error);
                    }
                }
            }
            if self.pending().is_none() {
                break;
            }
        }
        self.batch_with_events(all_events, false, self.error.clone())
    }

    pub fn submit_primitive_input(
        &mut self,
        kind: i64,
        key_or_button: i64,
        modifiers: Option<i64>,
        x: Option<i64>,
        y: Option<i64>,
    ) -> StepBatch {
        let (_w, height) = self.effective_client_size();
        let px = x.unwrap_or(i64::from(self.mouse_pos.0));
        let py_top = y.unwrap_or(i64::from(self.mouse_pos.1));
        let py_bottom = py_top - i64::from(height);
        let response = match kind {
            1 => {
                let cbg_hit = self.process.as_ref().map_or(-1, |p| p.cbg_hit_test(px as i32, py_top as i32, height));
                InputResponse::MouseKey {
                    result0: 1, result1: key_or_button, result2: px, result3: py_bottom, result4: i64::from(cbg_hit),
                }
            }
            2 => InputResponse::MouseKey {
                result0: 2, result1: key_or_button, result2: px, result3: py_bottom, result4: 0,
            },
            3 => InputResponse::MouseKey {
                result0: 3, result1: key_or_button, result2: key_or_button | modifiers.unwrap_or(0), result3: 0, result4: 0,
            },
            _ => return self.batch(true, Some("不正なプリミティブ入力種別です。".into())),
        };
        self.submit(response, false)
    }

    pub fn submit_timeout(&mut self, request_id: u64) -> StepBatch {
        if self.pending().is_none_or(|request| request.id != request_id || request.timelimit < 0) {
            return self.batch(true, None);
        }
        self.submit(InputResponse::Timeout, false)
    }

    pub fn goto_title(&mut self) -> SessionSnapshot {
        if let Some(process) = self.process.as_mut() {
            process.goto_title();
            self.await_until = None;
            self.quit = false;
            self.continue_run();
        }
        self.get_session_state()
    }

    pub fn reboot_game(&mut self) -> SessionSnapshot {
        match self.game_dir.clone() {
            Some(dir) => self.load_game(dir, self.save_dir.clone(), self.debug_mode),
            None => self.get_session_state(),
        }
    }

    pub fn reload_erb(&mut self) -> SessionSnapshot { self.reboot_game() }

    pub fn update_host_input(&mut self, input: HostInput) -> HostState {
        if let Some(width) = input.client_width { self.client_width = Some(width); }
        if let Some(height) = input.client_height { self.client_height = Some(height); }
        if let Some(mx) = input.mouse_x { self.mouse_pos.0 = mx; }
        if let Some(my) = input.mouse_y { self.mouse_pos.1 = my; }
        let (width, height) = self.effective_client_size();
        let Some(process) = self.process.as_mut() else { return HostState { cbg_hit: -1 }; };
        let (mx, my_top) = self.mouse_pos;
        let console = process.console_mut();
        // H2: C# GetMousePosition subtracts ClientHeight (bottom-left MOUSEY <= 0).
        console.set_mouse_pos(mx, my_top - height);
        console.set_client_size(width, height);
        if let Some(active) = input.is_active { console.set_active(active); }
        if let Some(skip) = input.mes_skip { console.set_messkip(skip); }
        if let (Some(vk), Some(down)) = (input.vk, input.key_down) { console.set_key_state(vk, down); }
        HostState { cbg_hit: process.cbg_hit_test(mx, my_top, height) }
    }

    pub fn get_config(&self) -> ConfigState {
        let config = self.config();
        let mut fixed_keys: Vec<_> = config.fixed_items.iter().map(|code| code.code_name().into()).collect();
        fixed_keys.sort();
        ConfigState { config, fixed_keys, defaults: Config::default() }
    }

    pub fn save_config(&mut self, config: Config, reboot: bool) -> SessionResult<SessionSnapshot> {
        let root = self.storage_root()?.to_path_buf();
        fs::create_dir_all(&root).map_err(|e| e.to_string())?;
        let path = root.join("emuera.config");
        let process = self.process.as_mut().ok_or("No game loaded")?;
        let previous = process.game().config.clone();
        process.apply_config_live(config);
        if let Err(error) = process.game().config.save_to_file(&path) {
            process.apply_config_live(previous);
            return Err(error.to_string());
        }
        self.bg_color = None;
        self.take_events();
        Ok(if reboot { self.reboot_game() } else { self.get_session_state() })
    }

    pub fn get_macros(&self) -> MacroState {
        MacroState { groups: self.macros.groups().to_vec(), macros: self.macros.macros_by_group() }
    }

    pub fn set_macro(&mut self, group: usize, fkey: usize, text: &str) -> SessionResult<MacroState> {
        if group >= MAX_GROUP || fkey >= MAX_FKEY || text.contains(['\r', '\n']) { return Err("Invalid macro".into()); }
        let root = self.storage_root()?;
        fs::create_dir_all(root).map_err(|e| e.to_string())?;
        let mut macros = self.macros.clone();
        macros.set_macro(fkey, group, text);
        macros.save_to_file(&root.join("macro.txt"), self.config().use_language).map_err(|e| e.to_string())?;
        self.macros = macros;
        Ok(self.get_macros())
    }

    pub fn load_watch_list(&self) -> SessionResult<Vec<String>> {
        match fs::read(self.storage_root()?.join("debug/watchlist.csv")) {
            Ok(bytes) => Ok(decode_era_bytes(&bytes, self.config().use_language).lines().filter(|l| !l.is_empty()).map(str::to_owned).collect()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn save_watch_list(&self, exprs: &[String]) -> SessionResult<()> {
        if exprs.iter().any(|expr| expr.contains(['\r', '\n'])) { return Err("Invalid watch expression".into()); }
        let dir = self.storage_root()?.join("debug");
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let mut content = exprs.join("\r\n");
        if !content.is_empty() {
            content.push_str("\r\n");
        }
        fs::write(dir.join("watchlist.csv"), encode_era_str(&content, false, self.config().use_language)).map_err(|e| e.to_string())
    }

    pub fn get_debug_state(&mut self, watch_exprs: Vec<String>) -> DebugState {
        let mut state = DebugState { enabled: false, trace: String::new(), console_log: String::new(), watches: Vec::new() };
        if let Some(process) = self.process.as_mut().filter(|_| self.debug_mode) {
            state.enabled = true;
            state.trace = process.debug_trace_text();
            state.console_log = process.console().debug_console_log();
            state.watches = watch_exprs.into_iter().map(|expr| {
                let value = process.eval_debug_expr(&expr).unwrap_or_else(|e| e.to_string());
                Watch { expr, value }
            }).collect();
        }
        state
    }

    fn execute_debug(&mut self, command: &str, debug_console: bool) -> SessionResult<Option<String>> {
        let process = self.process.as_mut().ok_or("No game loaded")?;
        process.run_debug_command(command, debug_console).map_err(|e| e.to_string())
    }

    pub fn run_debug_command(&mut self, command: &str, output_debug_console: bool) -> DebugResponse {
        let result = if self.debug_mode || self.config().use_debug_command {
            self.execute_debug(command.strip_prefix('@').unwrap_or(command), output_debug_console)
        } else { Err("Debug commands are disabled".into()) };
        DebugResponse {
            ok: result.is_ok(), message: result.unwrap_or_else(Some), events: self.take_events(),
            debug_console_log: self.process.as_ref().map(|p| p.console().debug_console_log()).unwrap_or_default(),
        }
    }

    pub fn get_plain_log(&self) -> String {
        self.process.as_ref().map(|p| p.console().plain_log_text()).unwrap_or_default()
    }

    fn write_log_file(&self, path: &Path, hide_info: bool) -> SessionResult<SavedLog> {
        let process = self.process.as_ref().ok_or("No game loaded")?;
        if !process.output_log(path, hide_info).map_err(|e| e.to_string())? {
            return Err("No log was written".into());
        }
        Ok(SavedLog { saved_path: path.to_owned() })
    }

    pub fn output_log(&self, hide_info: bool) -> SessionResult<SavedLog> {
        let root = self.storage_root()?;
        fs::create_dir_all(root).map_err(|e| e.to_string())?;
        self.write_log_file(&root.join(log_filename(SystemTime::now())), hide_info)
    }
}

fn parse_single_response(request: &InputRequest, text: String) -> SessionResult<InputResponse> {
    let parsed = text.trim().parse::<i64>();
    Ok(match request.input_type {
        InputType::EnterKey | InputType::Void => InputResponse::Enter,
        InputType::AnyKey => InputResponse::AnyKey,
        InputType::IntValue | InputType::IntButton => match parsed {
            Ok(value) => InputResponse::Int(value),
            Err(_) if text.trim().is_empty() && request.has_def_value => InputResponse::Int(request.def_int_value),
            Err(_) => return Err("整数を入力してください。".into()),
        },
        InputType::StrValue => InputResponse::Str(text),
        InputType::AnyValue => parsed.map(InputResponse::Int).unwrap_or(InputResponse::Str(text)),
        InputType::PrimitiveMouseKey => return Err("プリミティブ入力待ちです。".into()),
    })
}

fn split_macro_pieces(input: &str) -> Vec<String> {
    // C# EmueraConsole.cs:740 spliter = { "\\n", "\r\n", "\n", "\r" }
    let mut out = Vec::new();
    let mut rest = input;
    loop {
        let next = ["\\n", "\r\n", "\n", "\r"]
            .into_iter()
            .filter_map(|sep| rest.find(sep).map(|idx| (idx, sep.len())))
            .min_by_key(|&(idx, _)| idx);
        match next {
            Some((idx, len)) => {
                out.push(rest[..idx].to_owned());
                rest = &rest[idx + len..];
            }
            None => {
                out.push(rest.to_owned());
                return out;
            }
        }
    }
}

fn parse_input_str(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut pos = 0usize;
    parse_input_inner(&chars, &mut pos, false)
}

fn parse_input_inner(chars: &[char], pos: &mut usize, is_nest: bool) -> String {
    let mut sb = String::new();
    let mut has_ret = false;
    while *pos < chars.len() && (!is_nest || chars[*pos] != ')') {
        match chars[*pos] {
            '(' => {
                *pos += 1;
                let inner = parse_input_inner(chars, pos, true);
                if *pos < chars.len() {
                    *pos += 1; // consume ')'
                    if *pos < chars.len() && chars[*pos] == '*' {
                        *pos += 1;
                        let start = *pos;
                        while *pos < chars.len() && chars[*pos].is_ascii_digit() {
                            *pos += 1;
                        }
                        if *pos > start
                            && let Ok(count) = chars[start..*pos].iter().collect::<String>().parse::<usize>()
                        {
                            for _ in 0..count.min(1000) {
                                sb.push_str(&inner);
                            }
                        }
                    } else {
                        sb.push_str(&inner);
                    }
                    continue;
                }
                sb.push_str(&inner);
                break;
            }
            '\\' => {
                *pos += 1;
                if *pos >= chars.len() {
                    break;
                }
                match chars[*pos] {
                    'n' => {
                        if !has_ret { sb.push('\n'); } else { has_ret = false; }
                    }
                    'r' => sb.push('\r'),
                    'e' => {
                        sb.push_str("\\e\n");
                        has_ret = true;
                    }
                    '\n' => {}
                    other => sb.push(other),
                }
                *pos += 1;
            }
            other => {
                sb.push(other);
                *pos += 1;
            }
        }
    }
    sb
}

pub struct AssetResponse {
    pub status: u16,
    pub content_type: &'static str,
    pub cache_control: &'static str,
    pub body: Vec<u8>,
}

pub fn handle_emuera_asset_request(session: &mut AppSession, path: &str, now_ms: u64) -> AssetResponse {
    let path = path.split('?').next().unwrap_or_default();
    let png = session.process_mut().and_then(|process| {
        if let Some(name) = path.strip_prefix("/sprite/") {
            let name = decode_sprite_name(name)?;
            process.contents_mut().render_sprite_png(&name, now_ms)
        } else {
            let id = path.strip_prefix("/graphics/")?.parse().ok()?;
            process.contents().render_graphics_png(id)
        }
    });
    match png {
        Some(body) => AssetResponse { status: 200, content_type: "image/png", cache_control: "no-store", body },
        None => AssetResponse { status: 404, content_type: "text/plain", cache_control: "no-store", body: b"Not Found".to_vec() },
    }
}

fn decode_sprite_name(name: &str) -> Option<String> {
    if name.is_empty() || name.contains('/') { return None; }
    let mut bytes = name.bytes();
    let mut decoded = Vec::with_capacity(name.len());
    while let Some(byte) = bytes.next() {
        let byte = if byte == b'%' {
            let hi = char::from(bytes.next()?).to_digit(16)?;
            let lo = char::from(bytes.next()?).to_digit(16)?;
            (hi * 16 + lo) as u8
        } else { byte };
        decoded.push(byte);
    }
    String::from_utf8(decoded).ok()
}

fn log_filename(now: SystemTime) -> String {
    let seconds = now.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    let days = seconds / 86_400;
    // Gregorian leap years repeat every 400 years.
    let mut year = 1970 + (days / 146_097) * 400;
    let mut day = days % 146_097;
    let leap = |year: u64| year.is_multiple_of(4)
        && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    while day >= 365 + u64::from(leap(year)) {
        day -= 365 + u64::from(leap(year));
        year += 1;
    }
    let months = [31, 28 + u64::from(leap(year)), 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let mut month = 1;
    for days_in_month in months {
        if day < days_in_month {
            break;
        }
        day -= days_in_month;
        month += 1;
    }
    let date = day + 1;
    let hour = seconds / 3600 % 24;
    let minute = seconds / 60 % 60;
    let second = seconds % 60;
    format!("{year:04}{month:02}{date:02}-{hour:02}{minute:02}{second:02}.log")
}
