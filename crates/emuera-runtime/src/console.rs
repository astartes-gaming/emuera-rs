//! Console and input-request model (`InputRequest.cs`, `EmueraConsole.cs` without any GUI).

use emuera_console::{CbgViewSnapshot, SpriteLookup, DisplayLine, DisplayLineAlignment, FrontendEvent, TooltipSettings, VirtualConsole};
use emuera_core::{Config, EmueraError, ReplaceConfig, RgbColor, ScriptPosition, strlen_lang};
use emuera_script::{ConsoleQuery, TextAlignment};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Kind of input the script is waiting for (`InputType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum InputType {
    EnterKey,
    AnyKey,
    IntValue,
    IntButton,
    StrValue,
    Void,
    AnyValue,
    PrimitiveMouseKey,
}

/// A pending input request (`InputRequest`). Created by the process, answered by the front end.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputRequest {
    pub id: u64,
    pub input_type: InputType,
    pub need_value: bool,
    pub one_input: bool,
    pub stop_messkip: bool,
    pub timelimit: i64,
    pub display_time: bool,
    pub has_def_value: bool,
    pub def_int_value: i64,
    pub def_str_value: String,
    pub time_up_mes: String,
}

impl InputRequest {
    pub fn new(id: u64, input_type: InputType) -> Self {
        Self {
            id,
            input_type,
            need_value: Self::type_needs_value(input_type),
            one_input: false,
            stop_messkip: false,
            timelimit: -1,
            display_time: false,
            has_def_value: false,
            def_int_value: 0,
            def_str_value: String::new(),
            time_up_mes: String::new(),
        }
    }

    /// `InputRequest.NeedValue`: int / string / primitive-mouse requests carry a value.
    pub fn type_needs_value(t: InputType) -> bool {
        matches!(
            t,
            InputType::IntValue
                | InputType::IntButton
                | InputType::StrValue
                | InputType::AnyValue
                | InputType::PrimitiveMouseKey
        )
    }

    /// Whether `resp` is an acceptable answer to this request.
    pub fn accepts(&self, resp: &InputResponse) -> bool {
        match (self.input_type, resp) {
            (_, InputResponse::Timeout) => self.timelimit >= 0,
            (InputType::EnterKey, InputResponse::Enter | InputResponse::AnyKey) => true,
            (InputType::AnyKey, InputResponse::Enter | InputResponse::AnyKey) => true,
            (InputType::Void, _) => true,
            (InputType::IntValue | InputType::IntButton, InputResponse::Int(_)) => true,
            (InputType::StrValue, InputResponse::Str(_)) => true,
            (InputType::AnyValue, InputResponse::Int(_) | InputResponse::Str(_)) => true,
            (InputType::PrimitiveMouseKey, InputResponse::MouseKey { .. }) => true,
            _ => false,
        }
    }
}

/// Front-end answer to an [`InputRequest`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum InputResponse {
    Enter,
    AnyKey,
    Int(i64),
    Str(String),
    Timeout,
    MouseKey {
        result0: i64,
        result1: i64,
        result2: i64,
        result3: i64,
        result4: i64,
    },
}

/// Value attached to a printed button (`PRINTBUTTON`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ButtonValue {
    Int(i64),
    Str(String),
}

/// Current text style (`StringStyle` subset needed by the runtime and the query bridge).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsoleStyleState {
    pub fore_color: Option<i64>,
    pub back_color: Option<i64>,
    pub focus_color: Option<i64>,
    pub font_name: Option<String>,
    pub font_style: i64,
    pub align: ConsoleAlign,
    pub redraw: bool,
}

impl Default for ConsoleStyleState {
    fn default() -> Self {
        Self {
            fore_color: None,
            back_color: None,
            focus_color: None,
            font_name: None,
            font_style: 0,
            align: ConsoleAlign::Left,
            redraw: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConsoleAlign {
    Left,
    Center,
    Right,
}

impl ConsoleAlign {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Left => "LEFT",
            Self::Center => "CENTER",
            Self::Right => "RIGHT",
        }
    }
}

/// Everything the runtime emits toward the front end.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum OutputEvent {
    Print(String),
    NewLine,
    DrawLine(String),
    Button { text: String, value: ButtonValue },
    Html(String),
    Image(String),
    Shape { kind: String, params: Vec<i32> },
    TemporaryLine(String),
    ClearDisplay,
    ClearLines(usize),
    ClearTextBox,
    SetTitle(String),
    Debug(String),
    DebugClear,
}

pub(crate) enum ExecConsole<'a> {
    Runtime(&'a mut dyn RuntimeConsole),
    Query(&'a mut dyn ConsoleQuery),
}

impl<'a> std::ops::Deref for ExecConsole<'a> {
    type Target = dyn ConsoleQuery + 'a;

    fn deref(&self) -> &Self::Target {
        match self { Self::Runtime(console) => &**console, Self::Query(console) => &**console }
    }
}

impl std::ops::DerefMut for ExecConsole<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        match self { Self::Runtime(console) => &mut **console, Self::Query(console) => &mut **console }
    }
}

/// LLM query data shared by the console adapter and the method invoker during evaluation.
pub(crate) struct LlmQueries {
    ready: bool,
    last_error: String,
    last_json: std::collections::BTreeMap<String, crate::LlmJsonValue>,
}

impl LlmQueries {
    pub fn new(llm: &crate::llm::LlmRuntimeState) -> Self {
        Self {
            ready: llm.ready,
            last_error: llm.last_error.clone(),
            last_json: llm.last_json.clone(),
        }
    }
}

pub(crate) struct LlmConsoleQuery<'a> {
    pub inner: &'a mut dyn ConsoleQuery,
    pub llm: &'a std::cell::RefCell<LlmQueries>,
}

macro_rules! forward_console_queries {
    (@method $name:ident ($($receiver:tt)*) ($($arg:ident: $ty:ty),*) $(-> $ret:ty)?) => {
        fn $name($($receiver)* $(, $arg: $ty)*) $(-> $ret)? {
            forward_console_queries!(@self $($receiver)*).inner.$name($($arg),*)
        }
    };
    (@self & $this:ident) => { $this };
    (@self & mut $this:ident) => { $this };
    ($(fn $name:ident(& $($receiver:ident)+ $(, $arg:ident: $ty:ty)*) $(-> $ret:ty)?;)*) => {
        $(forward_console_queries!(@method $name (& $($receiver)+) ($($arg: $ty),*) $(-> $ret)?);)*
    };
}

impl ConsoleQuery for LlmConsoleQuery<'_> {
    fn llm_ready(&self) -> i64 {
        i64::from(self.llm.borrow().ready)
    }

    fn llm_last_error(&self) -> String {
        self.llm.borrow().last_error.clone()
    }

    fn llm_json_int(&self, field: &str, default: i64) -> i64 {
        match self.llm.borrow().last_json.get(field) {
            Some(crate::LlmJsonValue::Int(value)) => *value,
            _ => default,
        }
    }

    fn llm_json_str(&self, field: &str, default: &str) -> String {
        match self.llm.borrow().last_json.get(field) {
            Some(crate::LlmJsonValue::Str(value)) => value.clone(),
            _ => default.to_owned(),
        }
    }

    fn llm_json_bool(&self, field: &str, default: i64) -> i64 {
        match self.llm.borrow().last_json.get(field) {
            Some(crate::LlmJsonValue::Bool(value)) => i64::from(*value),
            _ => i64::from(default != 0),
        }
    }

    forward_console_queries! {
        fn line_count(&self) -> i64;
        fn display_line(&self, line_no: i64) -> String;
        fn html_string_len(&self, html: &str, pixel: bool, config: &Config) -> i64;
        fn html_string_lines(&self, html: &str, width: i64, config: &Config) -> i64;
        fn html_substring(&self, html: &str, width: i64, config: &Config) -> (String, String);
        fn is_timeout(&self) -> i64;
        fn window_title(&self) -> Option<&str>;
        fn set_window_title(&mut self, title: &str);
        fn draw_line_str(&self) -> Option<&str>;
        fn get_st_bar(&self, pattern: &str, config: &Config) -> String;
        fn color(&self, config: &Config) -> i64;
        fn def_color(&self, config: &Config) -> i64;
        fn bg_color(&self, config: &Config) -> i64;
        fn def_bg_color(&self, config: &Config) -> i64;
        fn focus_color(&self, config: &Config) -> i64;
        fn font(&self, config: &Config) -> String;
        fn chk_font(&self, name: &str) -> i64;
        fn font_style(&self) -> i64;
        fn current_align(&self) -> &'static str;
        fn current_redraw(&self) -> i64;
        fn line_is_empty(&self) -> bool;
        fn is_skip(&self) -> bool;
        fn messkip(&self) -> bool;
        fn mouse_skip(&self) -> bool;
        fn client_width(&self, config: &Config) -> i64;
        fn client_height(&self, config: &Config) -> i64;
        fn mouse_x(&self) -> i64;
        fn mouse_y(&self) -> i64;
        fn is_active(&self) -> bool;
        fn set_anime_timer(&mut self, ms: i32);
        fn get_key(&self, vk: i64) -> i64;
        fn get_key_triggered(&self, vk: i64) -> i64;
        fn html_get_printed_str(&self, line_no: i64) -> Result<String, EmueraError>;
        fn html_pop_printing_str(&mut self) -> Result<String, EmueraError>;
        fn current_file(&self) -> &str;
        fn current_function(&self) -> &str;
        fn current_line(&self) -> i64;
        fn emit_print(&mut self, text: &str);
        fn emit_print_plain(&mut self, text: &str);
        fn emit_print_single_line(&mut self, text: &str);
        fn emit_print_html(&mut self, html: &str, no_newline: bool) -> Result<(), EmueraError>;
        fn emit_print_img(&mut self, name: &str);
        fn emit_print_html_with_lookup(&mut self, html: &str, no_newline: bool, lookup: Option<&emuera_script::SpriteSizeLookup<'_>>) -> Result<(), EmueraError>;
        fn emit_print_img_with_lookup(&mut self, name: &str, lookup: Option<&emuera_script::SpriteSizeLookup<'_>>);
        fn emit_print_shape(&mut self, kind: &str, params: &[i32]);
        fn emit_print_temporary_line(&mut self, text: &str);
        fn emit_new_line(&mut self);
        fn emit_print_c(&mut self, text: &str, right_align: bool, config: &Config);
        fn emit_draw_line(&mut self, config: &Config);
        fn emit_draw_custom_line(&mut self, pattern: &str, config: &Config) -> Result<(), EmueraError>;
        fn emit_set_draw_line_str(&mut self, s: Option<String>);
        fn emit_print_button_c_int(&mut self, text: &str, value: i64, right_align: bool, config: &Config);
        fn emit_print_button_c_str(&mut self, text: &str, value: &str, right_align: bool, config: &Config);
        fn last_line_is_empty(&self) -> bool;
        fn emit_print_button_int(&mut self, text: &str, value: i64);
        fn emit_print_button_str(&mut self, text: &str, value: &str);
        fn emit_clear_display(&mut self);
        fn emit_clear_lines(&mut self, count: usize);
        fn emit_clear_text_box(&mut self);
        fn emit_debug_print(&mut self, text: &str);
        fn emit_debug_new_line(&mut self);
        fn emit_debug_clear(&mut self);
        fn emit_set_color(&mut self, color: i64);
        fn emit_reset_color(&mut self);
        fn emit_set_bg_color(&mut self, color: i64);
        fn emit_reset_bg_color(&mut self);
        fn emit_set_focus_color(&mut self, color: i64);
        fn emit_set_font(&mut self, name: Option<&str>);
        fn emit_set_font_style(&mut self, style: i64);
        fn emit_set_alignment(&mut self, align: TextAlignment);
        fn emit_set_redraw(&mut self, redraw: bool);
        fn emit_reset_style(&mut self);
        fn emit_set_use_user_style(&mut self, v: bool);
        fn emit_set_use_set_color_style(&mut self, v: bool);
        fn emit_set_is_timeout(&mut self, timeout: bool);
        fn emit_set_is_skip(&mut self, skip: bool);
        fn emit_set_tooltip_color(&mut self, fg: i64, bg: i64);
        fn emit_set_tooltip_delay(&mut self, ms: i32);
        fn emit_set_tooltip_duration(&mut self, ms: i32);
        fn emit_set_position(&mut self, position: Option<ScriptPosition>, function: &str);
        fn emit_output_log(&self, path: &Path, hide_info: bool, config: &Config) -> Result<bool, EmueraError>;
    }
}

pub(crate) struct ContentSprites<'a>(pub &'a emuera_content::ContentStore);

impl SpriteLookup for ContentSprites<'_> {
    fn sprite_size(&self, name: &str) -> Option<(i32, i32)> {
        self.0.sprite_base_size(name)
    }
}

struct FnSpriteLookup<'a>(&'a emuera_script::SpriteSizeLookup<'a>);

impl SpriteLookup for FnSpriteLookup<'_> {
    fn sprite_size(&self, name: &str) -> Option<(i32, i32)> {
        (self.0)(name)
    }
}

/// Output sink used by the process.
pub trait RuntimeConsole: ConsoleQuery {
    fn last_button_generation(&self) -> i64 { 0 }
    fn display_lines(&self) -> &[DisplayLine] { &[] }
    fn take_frontend_events(&mut self) -> Vec<FrontendEvent> { Vec::new() }
    fn debug_console_log(&self) -> String { String::new() }
    fn plain_log_text(&self) -> String { String::new() }
    fn set_mouse_pos(&mut self, _x: i32, _y: i32) {}
    fn set_client_size(&mut self, _width: i32, _height: i32) {}
    fn set_active(&mut self, _active: bool) {}
    fn set_messkip(&mut self, _skip: bool) {}
    fn set_key_state(&mut self, _vk: i32, _down: bool) {}

    fn as_query_mut(&mut self) -> &mut dyn ConsoleQuery;
    fn print(&mut self, text: &str);
    fn print_plain(&mut self, text: &str);
    fn print_single_line(&mut self, text: &str);
    fn print_html(&mut self, html: &str, no_newline: bool) -> Result<(), EmueraError>;
    fn print_img(&mut self, name: &str);
    fn print_html_with_sprites(&mut self, html: &str, no_newline: bool, _sprites: Option<&dyn SpriteLookup>) -> Result<(), EmueraError> {
        self.print_html(html, no_newline)
    }
    fn print_img_with_sprites(&mut self, name: &str, _sprites: Option<&dyn SpriteLookup>) {
        self.print_img(name);
    }
    fn emit_cbg_changed(&mut self, _snapshot: CbgViewSnapshot) {}
    fn emit_set_anime_timer(&mut self, _ms: i32) {}

    fn print_shape(&mut self, kind: &str, params: &[i32]);
    fn print_temporary_line(&mut self, text: &str);
    fn new_line(&mut self);
    /// `PRINTC` / `PRINTLC`: pads to `config.print_c_length` and wraps every `print_c_per_line`.
    fn print_c(&mut self, text: &str, right_align: bool, config: &Config);
    fn draw_line(&mut self, config: &Config);
    fn draw_custom_line(&mut self, pattern: &str, config: &Config) -> Result<(), EmueraError>;
    fn set_draw_line_str(&mut self, s: Option<String>);
    fn print_button(&mut self, text: &str, value: ButtonValue);
    fn clear_display(&mut self);
    fn clear_lines(&mut self, count: usize);
    fn clear_text_box(&mut self);
    fn debug_print(&mut self, text: &str);
    fn debug_new_line(&mut self);
    fn debug_clear(&mut self);
    fn style(&self) -> &ConsoleStyleState;
    fn style_mut(&mut self) -> &mut ConsoleStyleState;
    fn reset_style(&mut self);
    fn set_use_user_style(&mut self, v: bool);
    fn set_use_set_color_style(&mut self, v: bool);
    fn set_is_timeout(&mut self, timeout: bool);
    fn set_is_skip(&mut self, skip: bool);
    fn set_tooltip_color(&mut self, fg: i64, bg: i64);
    fn set_tooltip_delay(&mut self, ms: i32);
    fn set_tooltip_duration(&mut self, ms: i32);
    fn set_position(&mut self, position: Option<ScriptPosition>, function: &str);
    fn output_log(&self, path: &Path, hide_info: bool, config: &Config) -> Result<bool, EmueraError>;
    fn last_line_is_temporary(&self) -> bool {
        false
    }
    /// Applies a fresh config snapshot (front ends with a layout engine override this).
    fn configure(&mut self, _config: &Config, _replace: &ReplaceConfig) {}
    /// Advances button generation state when entering a wait for input (`EmueraConsole.newGeneration`).
    fn flush_pending_line(&mut self) {}
    fn on_wait_input(&mut self, _req: &InputRequest) {}
    /// `PRINTBUTTONC` / `PRINTBUTTONLC`: pads to `print_c_length` then prints the button.
    fn print_button_c(&mut self, text: &str, value: ButtonValue, right_align: bool, config: &Config) {
        let pad = (config.print_c_length.max(0) as usize)
            .saturating_sub(strlen_lang(text, config.use_language));
        let padding = " ".repeat(pad);
        let s = if right_align { padding + text } else { text.to_string() + &padding };
        self.print_button(&s, value);
    }
}

/// In-memory console used by tests, the CLI and headless runs.
#[derive(Debug, Clone)]
pub struct HeadlessConsole {
    inner: VirtualConsole,
    mouse_pos: (i32, i32),
    client_size: Option<(i32, i32)>,
    active: bool,
    messkip: bool,
    keys_down: [bool; 256],
    key_toggle_bit: [u8; 256],
    key_seen_toggle: [std::cell::Cell<u8>; 256],
    debug_log: String,
    /// Completed lines.
    pub lines: Vec<String>,
    /// Line currently being built.
    pub current_line: String,
    pub events: Vec<OutputEvent>,
    frontend_events: Vec<FrontendEvent>,
    pub debug_lines: Vec<String>,
    pub style: ConsoleStyleState,
    pub print_c_col: i32,
    pub echo_stdout: bool,
    pub window_title: Option<String>,
    pub draw_line_str: Option<String>,
    pub position: Option<ScriptPosition>,
    pub function_name: String,
    pub is_timeout: bool,
    pub is_skip: bool,
    pub use_user_style: bool,
    pub use_set_color_style: bool,
    pub tooltip_fg: i64,
    pub tooltip_bg: i64,
    pub tooltip_delay: i32,
    pub tooltip_duration: i32,
    pub temporary_line: Option<String>,
    pub last_line_is_temporary: bool,
}

impl Default for HeadlessConsole {
    fn default() -> Self {
        let inner = VirtualConsole::new();
        let tooltip = *inner.tooltip();
        Self {
            inner,
            mouse_pos: (0, 0),
            client_size: None,
            active: false,
            messkip: false,
            keys_down: [false; 256],
            key_toggle_bit: [0; 256],
            key_seen_toggle: [const { std::cell::Cell::new(0) }; 256],
            debug_log: String::new(),
            lines: Vec::new(),
            current_line: String::new(),
            events: Vec::new(),
            frontend_events: Vec::new(),
            debug_lines: Vec::new(),
            style: ConsoleStyleState::default(),
            print_c_col: 0,
            echo_stdout: false,
            window_title: None,
            draw_line_str: None,
            position: None,
            function_name: String::new(),
            is_timeout: false,
            is_skip: false,
            use_user_style: false,
            use_set_color_style: true,
            tooltip_fg: tooltip.fore_color.to_packed_i64(),
            tooltip_bg: tooltip.back_color.to_packed_i64(),
            tooltip_delay: tooltip.delay_ms,
            tooltip_duration: tooltip.duration_ms,
            temporary_line: None,
            last_line_is_temporary: false,
        }
    }
}

impl HeadlessConsole {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_echo(mut self, echo: bool) -> Self {
        self.echo_stdout = echo;
        self
    }

    pub fn virtual_console(&self) -> &VirtualConsole {
        &self.inner
    }

    pub fn virtual_console_mut(&mut self) -> &mut VirtualConsole {
        &mut self.inner
    }

    pub fn display_lines(&self) -> &[DisplayLine] {
        self.inner.display_lines()
    }

    pub fn frontend_events(&self) -> &[FrontendEvent] {
        &self.frontend_events
    }

    pub fn take_frontend_events(&mut self) -> Vec<FrontendEvent> {
        self.sync_frontend_events();
        std::mem::take(&mut self.frontend_events)
    }

    pub fn tooltip(&self) -> &TooltipSettings {
        self.inner.tooltip()
    }

    fn sync_style(&mut self) {
        match self.style.fore_color {
            Some(color) => self.inner.set_color(rgb(color)),
            None => self.inner.reset_color(),
        }
        match self.style.back_color {
            Some(color) if self.inner.bg_color() != rgb(color) => self.inner.set_bg_color(rgb(color)),
            None if self.inner.bg_color() != self.inner.config().back_color => self.inner.reset_bg_color(),
            _ => {}
        }
        let focus = self.style.focus_color.map_or(self.inner.config().focus_color, rgb);
        self.inner.set_focus_color(focus);
        if self.inner.style().font_name.as_deref() != self.style.font_name.as_deref() {
            self.inner.set_font_name(self.style.font_name.as_deref());
        }
        self.inner.set_font_style(self.style.font_style);
        self.inner.set_alignment(match self.style.align {
            ConsoleAlign::Left => DisplayLineAlignment::Left,
            ConsoleAlign::Center => DisplayLineAlignment::Center,
            ConsoleAlign::Right => DisplayLineAlignment::Right,
        });
        self.inner.set_redraw(self.style.redraw);
        self.inner.set_use_user_style(self.use_user_style);
        self.inner.set_use_set_color_style(self.use_set_color_style);
    }

    fn sync_output(&mut self) {
        self.sync_frontend_events();
        self.lines = self.inner.plain_lines();
        self.current_line = if self.inner.line_is_empty() {
            String::new()
        } else {
            self.lines.pop().unwrap_or_default()
        };
        self.last_line_is_temporary = self.inner.last_line_is_temporary();
        self.temporary_line = self.last_line_is_temporary.then(|| self.lines.last().cloned()).flatten();
    }

    fn record_print(&mut self, text: &str) {
        self.events.push(OutputEvent::Print(text.to_string()));
        if self.echo_stdout {
            print!("{text}");
        }
    }

    fn record_text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        self.record_print(text);
        if text.contains('\n') {
            self.print_c_col = 0;
            self.sync_output();
        } else {
            self.current_line.push_str(text);
        }
    }

    fn padded_column(&self, text: &str, right_align: bool) -> String {
        let config = self.inner.config();
        let width = config.print_c_length.max(0) as usize;
        let len = strlen_lang(text, config.use_language);
        let padding = " ".repeat((width + usize::from(!right_align)).saturating_sub(len));
        if right_align {
            padding + text
        } else {
            text.to_string() + &padding
        }
    }

    fn record_button(&mut self, text: &str, value: ButtonValue) {
        self.events.push(OutputEvent::Button {
            text: text.to_string(),
            value,
        });
        if self.echo_stdout {
            print!("{text}");
        }
    }

    fn record_column(&mut self) {
        self.sync_output();
    }

    fn record_new_line(&mut self) {
        self.print_c_col = 0;
        self.events.push(OutputEvent::NewLine);
        if self.echo_stdout {
            println!();
        }
    }

    fn record_bar(&mut self, bar: String) {
        if self.echo_stdout {
            print!("{bar}");
        }
        self.events.push(OutputEvent::DrawLine(bar));
        self.sync_output();
    }

    /// All text so far (completed lines plus the pending partial line), `\n`-joined.
    pub fn take_all_text(&mut self) -> String {
        let mut out = self.lines.join("\n");
        if !self.current_line.is_empty() {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&self.current_line);
        }
        self.reset();
        out
    }

    /// Completed lines (flushes a pending partial line as the last entry) and clears the console.
    pub fn take_all_lines(&mut self) -> Vec<String> {
        let mut out = std::mem::take(&mut self.lines);
        if !self.current_line.is_empty() {
            out.push(std::mem::take(&mut self.current_line));
        }
        self.inner.take_all_text();
        self.events.clear();
        self.print_c_col = 0;
        self.temporary_line = None;
        self.last_line_is_temporary = false;
        out
    }

    fn sync_frontend_events(&mut self) {
        let events = self.inner.take_frontend_events();
        update_debug_log(&mut self.debug_log, &events);
        self.frontend_events.extend(events);
    }

    pub fn reset(&mut self) {
        self.frontend_events.clear();
        self.inner.take_all_text();
        self.inner.debug_clear();
        self.inner.take_frontend_events();
        self.debug_log.clear();
        self.last_line_is_temporary = false;
        self.lines.clear();
        self.current_line.clear();
        self.events.clear();
        self.debug_lines.clear();
        self.print_c_col = 0;
        self.temporary_line = None;
    }
}

const MAX_DEBUG_LOG_BYTES: usize = 256 * 1024;

fn update_debug_log(log: &mut String, events: &[FrontendEvent]) {
    for event in events {
        match event {
            FrontendEvent::DebugPrint(text) => log.push_str(text),
            FrontendEvent::DebugClear => log.clear(),
            _ => {}
        }
    }
    if log.len() > MAX_DEBUG_LOG_BYTES {
        let mut cut = log.len() - MAX_DEBUG_LOG_BYTES;
        while !log.is_char_boundary(cut) {
            cut += 1;
        }
        log.drain(..cut);
    }
}

fn rgb(color: i64) -> RgbColor {
    RgbColor::new((color >> 16) as u8, (color >> 8) as u8, color as u8)
}

impl HeadlessConsole {
    fn poll_key(&self, vk: i64) -> Option<(bool, u8, u8)> {
        if !self.active || !(0..=255).contains(&vk) {
            return None;
        }
        let vk = vk as usize;
        // C# Creator.Method.cs:4064-4069: both GETKEY and GETKEYTRIGGERED update shared keytoggle.
        let next = (self.key_toggle_bit[vk] & 1) + 1;
        let prev = self.key_seen_toggle[vk].replace(next);
        Some((self.keys_down[vk], prev, next))
    }
}

impl ConsoleQuery for HeadlessConsole {
    fn set_anime_timer(&mut self, ms: i32) { self.emit_set_anime_timer(ms); }
    fn get_key(&self, vk: i64) -> i64 {
        self.poll_key(vk).map_or(0, |(down, _, _)| i64::from(down))
    }

    fn get_key_triggered(&self, vk: i64) -> i64 {
        self.poll_key(vk)
            .map_or(0, |(down, prev, next)| i64::from(down && prev != next))
    }

    fn mouse_x(&self) -> i64 { i64::from(self.mouse_pos.0) }
    fn mouse_y(&self) -> i64 { i64::from(self.mouse_pos.1) }
    fn client_width(&self, config: &Config) -> i64 {
        i64::from(self.client_size.map_or(config.window_x, |(width, _)| width))
    }

    fn client_height(&self, config: &Config) -> i64 {
        i64::from(self.client_size.map_or(config.window_y, |(_, height)| height))
    }

    fn is_active(&self) -> bool { self.active }
    fn messkip(&self) -> bool { self.messkip }

    fn line_count(&self) -> i64 {
        self.inner.logical_line_count() as i64
    }

    fn display_line(&self, line_no: i64) -> String {
        self.inner.get_display_line(line_no)
    }

    fn is_timeout(&self) -> i64 {
        i64::from(self.is_timeout)
    }

    fn is_skip(&self) -> bool {
        self.is_skip
    }

    fn window_title(&self) -> Option<&str> {
        self.window_title.as_deref()
    }

    fn set_window_title(&mut self, title: &str) {
        self.inner.set_title(title);
        self.sync_frontend_events();
        self.window_title = Some(title.to_string());
        self.events.push(OutputEvent::SetTitle(title.to_string()));
    }

    fn draw_line_str(&self) -> Option<&str> {
        self.draw_line_str.as_deref()
    }

    fn get_st_bar(&self, pattern: &str, _config: &Config) -> String {
        self.inner.get_st_bar(pattern)
    }

    fn color(&self, config: &Config) -> i64 {
        self.style
            .fore_color
            .unwrap_or_else(|| config.fore_color.to_packed_i64())
    }

    fn bg_color(&self, config: &Config) -> i64 {
        self.style
            .back_color
            .unwrap_or_else(|| config.back_color.to_packed_i64())
    }

    fn focus_color(&self, config: &Config) -> i64 {
        self.style
            .focus_color
            .unwrap_or_else(|| config.focus_color.to_packed_i64())
    }

    fn font(&self, config: &Config) -> String {
        self.style
            .font_name
            .clone()
            .unwrap_or_else(|| config.font_name.clone())
    }

    fn font_style(&self) -> i64 {
        self.style.font_style
    }

    fn current_align(&self) -> &'static str {
        self.style.align.as_str()
    }

    fn current_redraw(&self) -> i64 {
        i64::from(self.style.redraw)
    }

    fn line_is_empty(&self) -> bool {
        self.inner.line_is_empty()
    }

    fn html_get_printed_str(&self, line_no: i64) -> Result<String, EmueraError> {
        self.inner.html_get_printed_str(line_no)
    }

    fn html_pop_printing_str(&mut self) -> Result<String, EmueraError> {
        let had_pending_output = !self.inner.line_is_empty();
        let result = self.inner.html_pop_printing_str();
        if had_pending_output {
            self.print_c_col = 0;
        }
        self.sync_output();
        result
    }

    fn current_file(&self) -> &str {
        self.position.as_ref().map_or("", |p| p.filename.as_str())
    }

    fn current_function(&self) -> &str {
        &self.function_name
    }

    fn current_line(&self) -> i64 {
        self.position.as_ref().map_or(-1, |p| i64::from(p.line_no))
    }

    fn emit_print(&mut self, text: &str) {
        RuntimeConsole::print(self, text);
    }

    fn emit_print_plain(&mut self, text: &str) {
        RuntimeConsole::print_plain(self, text);
    }

    fn emit_print_single_line(&mut self, text: &str) {
        RuntimeConsole::print_single_line(self, text);
    }

    fn emit_print_html(&mut self, html: &str, no_newline: bool) -> Result<(), EmueraError> {
        RuntimeConsole::print_html(self, html, no_newline)
    }

    fn emit_print_img(&mut self, name: &str) {
        RuntimeConsole::print_img(self, name);
    }

    fn emit_print_html_with_lookup(
        &mut self,
        html: &str,
        no_newline: bool,
        lookup: Option<&emuera_script::SpriteSizeLookup<'_>>,
    ) -> Result<(), EmueraError> {
        let adapter = lookup.map(FnSpriteLookup);
        RuntimeConsole::print_html_with_sprites(
            self,
            html,
            no_newline,
            adapter.as_ref().map(|a| a as &dyn SpriteLookup),
        )
    }

    fn emit_print_img_with_lookup(
        &mut self,
        name: &str,
        lookup: Option<&emuera_script::SpriteSizeLookup<'_>>,
    ) {
        let adapter = lookup.map(FnSpriteLookup);
        RuntimeConsole::print_img_with_sprites(
            self,
            name,
            adapter.as_ref().map(|a| a as &dyn SpriteLookup),
        );
    }

    fn emit_print_shape(&mut self, kind: &str, params: &[i32]) {
        RuntimeConsole::print_shape(self, kind, params);
    }

    fn emit_print_temporary_line(&mut self, text: &str) {
        RuntimeConsole::print_temporary_line(self, text);
    }

    fn emit_new_line(&mut self) {
        RuntimeConsole::new_line(self);
    }

    fn emit_print_c(&mut self, text: &str, right_align: bool, config: &Config) {
        RuntimeConsole::print_c(self, text, right_align, config);
    }

    fn emit_draw_line(&mut self, config: &Config) {
        RuntimeConsole::draw_line(self, config);
    }

    fn emit_draw_custom_line(&mut self, pattern: &str, config: &Config) -> Result<(), EmueraError> {
        RuntimeConsole::draw_custom_line(self, pattern, config)
    }

    fn emit_print_button_c_int(&mut self, text: &str, value: i64, right_align: bool, config: &Config) {
        RuntimeConsole::print_button_c(self, text, ButtonValue::Int(value), right_align, config);
    }

    fn emit_print_button_c_str(&mut self, text: &str, value: &str, right_align: bool, config: &Config) {
        RuntimeConsole::print_button_c(self, text, ButtonValue::Str(value.to_string()), right_align, config);
    }

    fn last_line_is_empty(&self) -> bool {
        self.inner.last_line_is_empty()
    }

    fn emit_set_draw_line_str(&mut self, s: Option<String>) {
        RuntimeConsole::set_draw_line_str(self, s);
    }

    fn emit_print_button_int(&mut self, text: &str, value: i64) {
        RuntimeConsole::print_button(self, text, ButtonValue::Int(value));
    }

    fn emit_print_button_str(&mut self, text: &str, value: &str) {
        RuntimeConsole::print_button(self, text, ButtonValue::Str(value.to_string()));
    }

    fn emit_clear_display(&mut self) {
        RuntimeConsole::clear_display(self);
    }

    fn emit_clear_lines(&mut self, count: usize) {
        RuntimeConsole::clear_lines(self, count);
    }

    fn emit_clear_text_box(&mut self) {
        RuntimeConsole::clear_text_box(self);
    }

    fn emit_debug_print(&mut self, text: &str) {
        RuntimeConsole::debug_print(self, text);
    }

    fn emit_debug_new_line(&mut self) {
        RuntimeConsole::debug_new_line(self);
    }

    fn emit_debug_clear(&mut self) {
        RuntimeConsole::debug_clear(self);
    }

    fn emit_set_color(&mut self, color: i64) {
        self.style.fore_color = Some(color);
        self.sync_style();
    }

    fn emit_reset_color(&mut self) {
        self.style.fore_color = None;
        self.sync_style();
    }

    fn emit_set_bg_color(&mut self, color: i64) {
        self.style.back_color = Some(color);
        self.inner.set_bg_color(rgb(color));
        self.sync_frontend_events();
    }

    fn emit_reset_bg_color(&mut self) {
        self.style.back_color = None;
        self.inner.reset_bg_color();
    }

    fn emit_set_focus_color(&mut self, color: i64) {
        self.style.focus_color = Some(color);
        self.sync_style();
    }

    fn emit_set_font(&mut self, name: Option<&str>) {
        self.style.font_name = name.filter(|s| !s.is_empty()).map(ToString::to_string);
        self.sync_style();
    }

    fn emit_set_font_style(&mut self, style: i64) {
        self.style.font_style = style;
        self.sync_style();
    }

    fn emit_set_alignment(&mut self, align: TextAlignment) {
        self.style.align = match align {
            TextAlignment::Left => ConsoleAlign::Left,
            TextAlignment::Center => ConsoleAlign::Center,
            TextAlignment::Right => ConsoleAlign::Right,
        };
        self.sync_style();
    }

    fn emit_set_redraw(&mut self, redraw: bool) {
        self.style.redraw = redraw;
        self.sync_style();
    }

    fn emit_reset_style(&mut self) {
        RuntimeConsole::reset_style(self);
    }

    fn emit_set_use_user_style(&mut self, v: bool) {
        RuntimeConsole::set_use_user_style(self, v);
    }

    fn emit_set_use_set_color_style(&mut self, v: bool) {
        RuntimeConsole::set_use_set_color_style(self, v);
    }

    fn emit_set_is_timeout(&mut self, timeout: bool) {
        RuntimeConsole::set_is_timeout(self, timeout);
    }

    fn emit_set_is_skip(&mut self, skip: bool) {
        RuntimeConsole::set_is_skip(self, skip);
    }

    fn emit_set_tooltip_color(&mut self, fg: i64, bg: i64) {
        RuntimeConsole::set_tooltip_color(self, fg, bg);
    }

    fn emit_set_tooltip_delay(&mut self, ms: i32) {
        RuntimeConsole::set_tooltip_delay(self, ms);
    }

    fn emit_set_tooltip_duration(&mut self, ms: i32) {
        RuntimeConsole::set_tooltip_duration(self, ms);
    }

    fn emit_set_position(&mut self, position: Option<ScriptPosition>, function: &str) {
        RuntimeConsole::set_position(self, position, function);
    }

    fn emit_output_log(
        &self,
        path: &Path,
        hide_info: bool,
        config: &Config,
    ) -> Result<bool, EmueraError> {
        RuntimeConsole::output_log(self, path, hide_info, config)
    }
}

impl RuntimeConsole for HeadlessConsole {
    fn last_button_generation(&self) -> i64 {
        self.inner.last_button_generation()
    }

    fn display_lines(&self) -> &[DisplayLine] {
        HeadlessConsole::display_lines(self)
    }

    fn take_frontend_events(&mut self) -> Vec<FrontendEvent> {
        HeadlessConsole::take_frontend_events(self)
    }

    fn debug_console_log(&self) -> String {
        let mut log = self.debug_log.clone();
        update_debug_log(&mut log, self.inner.frontend_events());
        log
    }

    fn plain_log_text(&self) -> String {
        self.inner.plain_lines().join("\n")
    }

    fn set_mouse_pos(&mut self, x: i32, y: i32) { self.mouse_pos = (x, y); }
    fn set_client_size(&mut self, width: i32, height: i32) {
        self.client_size = Some((width, height));
    }
    fn set_active(&mut self, active: bool) { self.active = active; }
    fn set_messkip(&mut self, skip: bool) { self.messkip = skip; }
    fn set_key_state(&mut self, vk: i32, down: bool) {
        if (0..=255).contains(&vk) {
            let vk = vk as usize;
            if down && !self.keys_down[vk] {
                self.key_toggle_bit[vk] ^= 1;
            }
            self.keys_down[vk] = down;
        }
    }

    fn as_query_mut(&mut self) -> &mut dyn ConsoleQuery {
        self
    }

    fn print(&mut self, text: &str) {
        self.sync_style();
        self.inner.print(text);
        self.record_text(text);
    }

    fn print_plain(&mut self, text: &str) {
        self.sync_style();
        self.inner.print_plain(text);
        self.record_text(text);
    }

    fn print_single_line(&mut self, text: &str) {
        self.sync_style();
        self.inner.print_single_line(text);
        if !text.is_empty() {
            self.record_print(text);
        }
        self.record_new_line();
        self.sync_output();
    }

    fn emit_cbg_changed(&mut self, snapshot: CbgViewSnapshot) {
        self.sync_frontend_events();
        self.frontend_events.push(FrontendEvent::UpdateCbg(snapshot));
    }

    fn emit_set_anime_timer(&mut self, ms: i32) {
        let normalized = if ms <= 0 { 0 } else { ms.max(10) };
        self.sync_frontend_events();
        self.frontend_events.push(FrontendEvent::SetAnimeTimer(normalized));
    }

    fn print_html(&mut self, html: &str, no_newline: bool) -> Result<(), EmueraError> {
        self.print_html_with_sprites(html, no_newline, None)
    }

    fn print_html_with_sprites(&mut self, html: &str, no_newline: bool, sprites: Option<&dyn SpriteLookup>) -> Result<(), EmueraError> {
        self.sync_style();
        self.inner.print_html_with_sprites(html, no_newline, sprites)?;
        self.events.push(OutputEvent::Html(html.to_string()));
        if self.echo_stdout && !html.is_empty() {
            print!("{html}");
        }
        if !no_newline && !html.is_empty() {
            self.record_new_line();
        }
        self.sync_output();
        Ok(())
    }

    fn print_img(&mut self, name: &str) {
        self.print_img_with_sprites(name, None);
    }

    fn print_img_with_sprites(&mut self, name: &str, sprites: Option<&dyn SpriteLookup>) {
        self.sync_style();
        self.inner.print_img_with_sprites(name, sprites);
        self.events.push(OutputEvent::Image(name.to_string()));
        self.sync_output();
    }

    fn print_shape(&mut self, kind: &str, params: &[i32]) {
        self.sync_style();
        self.inner.print_shape(kind, params);
        self.events.push(OutputEvent::Shape {
            kind: kind.to_string(),
            params: params.to_vec(),
        });
        self.sync_output();
    }

    fn print_temporary_line(&mut self, text: &str) {
        self.sync_style();
        self.inner.print_temporary_line(text);
        self.events.push(OutputEvent::TemporaryLine(text.to_string()));
        self.sync_output();
    }

    fn new_line(&mut self) {
        self.sync_style();
        self.inner.new_line();
        self.record_new_line();
        self.sync_output();
    }

    fn print_c(&mut self, text: &str, right_align: bool, _config: &Config) {
        if text.is_empty() {
            return;
        }
        self.sync_style();
        let padded = self.padded_column(text, right_align);
        self.inner.print_c(text, right_align);
        self.record_print(&padded);
        self.record_column();
    }

    fn draw_line(&mut self, _config: &Config) {
        self.sync_style();
        let bar = self.inner.draw_line_str().map_or_else(
            || self.inner.get_st_bar(&self.inner.config().draw_line_string),
            str::to_owned,
        );
        self.inner.print_bar();
        self.record_bar(bar);
    }

    fn draw_custom_line(&mut self, pattern: &str, _config: &Config) -> Result<(), EmueraError> {
        self.sync_style();
        let bar = self.inner.get_st_bar(pattern);
        self.inner.print_custom_bar(pattern)?;
        self.record_bar(bar);
        Ok(())
    }

    fn set_draw_line_str(&mut self, s: Option<String>) {
        self.inner.set_st_bar(s);
        self.draw_line_str = self.inner.draw_line_str().map(str::to_owned);
    }

    fn print_button(&mut self, text: &str, value: ButtonValue) {
        self.sync_style();
        match &value {
            ButtonValue::Int(n) => self.inner.print_button_int(text, *n),
            ButtonValue::Str(s) => self.inner.print_button_str(text, s),
        }
        self.record_button(text, value);
        self.sync_output();
    }

    fn print_button_c(&mut self, text: &str, value: ButtonValue, right_align: bool, _config: &Config) {
        if text.is_empty() {
            return;
        }
        self.sync_style();
        let padded = self.padded_column(text, right_align);
        match &value {
            ButtonValue::Int(n) => self.inner.print_button_c_int(text, *n, right_align),
            ButtonValue::Str(s) => self.inner.print_button_c_str(text, s, right_align),
        }
        self.record_button(&padded, value);
        self.record_column();
    }

    fn clear_display(&mut self) {
        self.inner.clear_display();
        self.sync_frontend_events();
        self.sync_output();
        self.events.push(OutputEvent::ClearDisplay);
    }

    fn clear_lines(&mut self, count: usize) {
        self.inner.delete_line(count);
        self.sync_output();
        self.events.push(OutputEvent::ClearLines(count));
    }

    fn clear_text_box(&mut self) {
        self.inner.clear_text_box();
        self.events.push(OutputEvent::ClearTextBox);
    }

    fn debug_print(&mut self, text: &str) {
        self.inner.debug_print(text);
        self.sync_frontend_events();
        self.debug_lines = self.inner.debug_lines().to_vec();
        self.events.push(OutputEvent::Debug(text.to_string()));
    }

    fn debug_new_line(&mut self) {
        self.inner.debug_new_line();
        self.sync_frontend_events();
        self.debug_lines = self.inner.debug_lines().to_vec();
    }

    fn debug_clear(&mut self) {
        self.inner.debug_clear();
        self.sync_frontend_events();
        self.debug_lines.clear();
        self.events.push(OutputEvent::DebugClear);
    }

    fn style(&self) -> &ConsoleStyleState {
        &self.style
    }

    fn style_mut(&mut self) -> &mut ConsoleStyleState {
        &mut self.style
    }

    fn reset_style(&mut self) {
        self.style = ConsoleStyleState::default();
        self.use_user_style = false;
        self.use_set_color_style = true;
        self.inner.reset_style();
        self.sync_frontend_events();
        self.sync_style();
    }

    fn set_use_user_style(&mut self, v: bool) {
        self.use_user_style = v;
        self.inner.set_use_user_style(v);
    }

    fn set_use_set_color_style(&mut self, v: bool) {
        self.use_set_color_style = v;
        self.inner.set_use_set_color_style(v);
    }

    fn set_is_timeout(&mut self, timeout: bool) {
        self.is_timeout = timeout;
    }

    fn set_is_skip(&mut self, skip: bool) {
        self.is_skip = skip;
    }

    fn set_tooltip_color(&mut self, fg: i64, bg: i64) {
        self.tooltip_fg = fg;
        self.tooltip_bg = bg;
        self.inner.set_tooltip_color(rgb(fg), rgb(bg));
        self.sync_frontend_events();
    }

    fn set_tooltip_delay(&mut self, ms: i32) {
        self.tooltip_delay = ms;
        self.inner.set_tooltip_delay(ms);
        self.sync_frontend_events();
    }

    fn set_tooltip_duration(&mut self, ms: i32) {
        self.tooltip_duration = ms;
        self.inner.set_tooltip_duration(ms);
        self.sync_frontend_events();
    }

    fn set_position(&mut self, position: Option<ScriptPosition>, function: &str) {
        self.position = position;
        self.function_name.clear();
        self.function_name.push_str(function);
    }

    fn output_log(
        &self,
        path: &Path,
        hide_info: bool,
        config: &Config,
    ) -> Result<bool, EmueraError> {
        self.inner.output_log(path, hide_info, config)
    }

    fn configure(&mut self, config: &Config, replace: &ReplaceConfig) {
        self.inner.configure(config, replace);
        self.draw_line_str = self.inner.draw_line_str().map(str::to_owned);
        self.sync_style();
    }

    fn flush_pending_line(&mut self) {
        if !self.inner.line_is_empty() {
            self.inner.print_flush(false);
            self.record_new_line();
            self.sync_output();
        }
    }

    fn on_wait_input(&mut self, req: &InputRequest) {
        self.flush_pending_line();
        let is_int = matches!(req.input_type, InputType::IntValue | InputType::IntButton);
        let is_str = req.input_type == InputType::StrValue;
        let line = self.position.as_ref().map(|p| (p.filename.clone(), p.line_no));
        self.inner
            .new_generation(req.need_value, is_int, is_str, line);
    }

    fn last_line_is_temporary(&self) -> bool {
        self.last_line_is_temporary
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn print_and_lines() {
        let mut c = HeadlessConsole::new();
        c.print("abc");
        c.new_line();
        c.print("tail");
        assert_eq!(c.line_count(), 1);
        assert!(!c.line_is_empty());
        assert_eq!(c.take_all_text(), "abc\ntail");
        assert!(c.lines.is_empty());
    }

    #[test]
    fn input_request_accepts() {
        let r = InputRequest::new(1, InputType::IntValue);
        assert!(r.need_value);
        assert!(r.accepts(&InputResponse::Int(3)));
        assert!(!r.accepts(&InputResponse::Str("x".into())));
        assert!(!r.accepts(&InputResponse::Timeout));
    }
}
