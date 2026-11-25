//! Console and input-request model (`InputRequest.cs`, `EmueraConsole.cs` without any GUI).

use emuera_core::{Config, EmueraError, ScriptPosition, encode_era_str, strlen_lang};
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

/// Output sink used by the process. Extends [`ConsoleQuery`] (read-side used by expression eval).
pub trait RuntimeConsole: ConsoleQuery {
    fn as_query_mut(&mut self) -> &mut dyn ConsoleQuery;
    fn print(&mut self, text: &str);
    fn print_plain(&mut self, text: &str);
    fn print_single_line(&mut self, text: &str);
    fn print_html(&mut self, html: &str, no_newline: bool);
    fn print_img(&mut self, name: &str);
    fn print_shape(&mut self, kind: &str, params: &[i32]);
    fn print_temporary_line(&mut self, text: &str);
    fn new_line(&mut self);
    /// `PRINTC` / `PRINTLC`: pads to `config.print_c_length` and wraps every `print_c_per_line`.
    fn print_c(&mut self, text: &str, right_align: bool, config: &Config);
    fn draw_line(&mut self, config: &Config);
    fn draw_custom_line(&mut self, pattern: &str, config: &Config);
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
}

/// In-memory console used by tests, the CLI and headless runs.
#[derive(Debug, Clone)]
pub struct HeadlessConsole {
    /// Completed lines.
    pub lines: Vec<String>,
    /// Line currently being built.
    pub current_line: String,
    pub events: Vec<OutputEvent>,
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
        Self {
            lines: Vec::new(),
            current_line: String::new(),
            events: Vec::new(),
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
            tooltip_fg: 0,
            tooltip_bg: 0xFFFFFF,
            tooltip_delay: 0,
            tooltip_duration: 0,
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
        self.events.clear();
        self.print_c_col = 0;
        out
    }

    pub fn reset(&mut self) {
        self.lines.clear();
        self.current_line.clear();
        self.events.clear();
        self.debug_lines.clear();
        self.print_c_col = 0;
        self.temporary_line = None;
    }
}

impl ConsoleQuery for HeadlessConsole {
    fn line_count(&self) -> i64 {
        self.lines.len() as i64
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
        self.window_title = Some(title.to_string());
        self.events.push(OutputEvent::SetTitle(title.to_string()));
    }

    fn draw_line_str(&self) -> Option<&str> {
        self.draw_line_str.as_deref()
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
        self.current_line.is_empty()
    }

    fn html_get_printed_str(&self, line_no: i64) -> Result<String, EmueraError> {
        if line_no < 0 {
            return Ok(String::new());
        }
        let idx = self.lines.len().checked_sub(1 + line_no as usize);
        Ok(idx
            .and_then(|i| self.lines.get(i))
            .cloned()
            .unwrap_or_default())
    }

    fn html_pop_printing_str(&mut self) -> Result<String, EmueraError> {
        Ok(std::mem::take(&mut self.current_line))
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

    fn emit_print_html(&mut self, html: &str, no_newline: bool) {
        RuntimeConsole::print_html(self, html, no_newline);
    }

    fn emit_print_img(&mut self, name: &str) {
        RuntimeConsole::print_img(self, name);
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

    fn emit_draw_custom_line(&mut self, pattern: &str, config: &Config) {
        RuntimeConsole::draw_custom_line(self, pattern, config);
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
    }

    fn emit_reset_color(&mut self) {
        self.style.fore_color = None;
    }

    fn emit_set_bg_color(&mut self, color: i64) {
        self.style.back_color = Some(color);
    }

    fn emit_reset_bg_color(&mut self) {
        self.style.back_color = None;
    }

    fn emit_set_focus_color(&mut self, color: i64) {
        self.style.focus_color = Some(color);
    }

    fn emit_set_font(&mut self, name: Option<&str>) {
        self.style.font_name = name.filter(|s| !s.is_empty()).map(ToString::to_string);
    }

    fn emit_set_font_style(&mut self, style: i64) {
        self.style.font_style = style;
    }

    fn emit_set_alignment(&mut self, align: TextAlignment) {
        self.style.align = match align {
            TextAlignment::Left => ConsoleAlign::Left,
            TextAlignment::Center => ConsoleAlign::Center,
            TextAlignment::Right => ConsoleAlign::Right,
        };
    }

    fn emit_set_redraw(&mut self, redraw: bool) {
        self.style.redraw = redraw;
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
    fn as_query_mut(&mut self) -> &mut dyn ConsoleQuery {
        self
    }

    fn print(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        self.last_line_is_temporary = false;
        self.current_line.push_str(text);
        self.events.push(OutputEvent::Print(text.to_string()));
        if self.echo_stdout {
            print!("{text}");
        }
    }

    fn print_plain(&mut self, text: &str) {
        self.print(text);
    }

    fn print_single_line(&mut self, text: &str) {
        self.print(text);
        self.new_line();
    }

    fn print_html(&mut self, html: &str, no_newline: bool) {
        self.last_line_is_temporary = false;
        if !html.is_empty() {
            self.current_line.push_str(html);
        }
        self.events.push(OutputEvent::Html(html.to_string()));
        if self.echo_stdout && !html.is_empty() {
            print!("{html}");
        }
        if !no_newline {
            self.new_line();
        }
    }

    fn print_img(&mut self, name: &str) {
        self.events.push(OutputEvent::Image(name.to_string()));
    }

    fn print_shape(&mut self, kind: &str, params: &[i32]) {
        self.events.push(OutputEvent::Shape {
            kind: kind.to_string(),
            params: params.to_vec(),
        });
    }

    fn print_temporary_line(&mut self, text: &str) {
        self.last_line_is_temporary = true;
        self.temporary_line = Some(text.to_string());
        self.current_line = text.to_string();
        self.events
            .push(OutputEvent::TemporaryLine(text.to_string()));
    }

    fn new_line(&mut self) {
        self.last_line_is_temporary = false;
        let line = std::mem::take(&mut self.current_line);
        self.lines.push(line);
        self.print_c_col = 0;
        self.events.push(OutputEvent::NewLine);
        if self.echo_stdout {
            println!();
        }
    }

    fn print_c(&mut self, text: &str, right_align: bool, config: &Config) {
        if text.is_empty() {
            return;
        }
        let width = config.print_c_length.max(0) as usize;
        let len = strlen_lang(text, config.use_language);
        let padded = if right_align && len < width {
            format!("{}{text}", " ".repeat(width - len))
        } else if !right_align && len < width + 1 {
            format!("{text}{}", " ".repeat(width + 1 - len))
        } else {
            text.to_string()
        };
        self.print(&padded);
        self.print_c_col += 1;
        if config.print_c_per_line > 0 && self.print_c_col >= config.print_c_per_line {
            self.new_line();
        }
    }

    fn draw_line(&mut self, config: &Config) {
        let pat = self
            .draw_line_str
            .clone()
            .unwrap_or_else(|| ConsoleQuery::get_st_bar(self, "-", config));
        self.draw_custom_line(&pat, config);
    }

    fn draw_custom_line(&mut self, pattern: &str, config: &Config) {
        self.last_line_is_temporary = false;
        if !self.current_line.is_empty() {
            self.new_line();
        }
        let bar = if pattern.is_empty() {
            String::new()
        } else {
            ConsoleQuery::get_st_bar(self, pattern, config)
        };
        self.lines.push(bar.clone());
        self.events.push(OutputEvent::DrawLine(bar.clone()));
        if self.echo_stdout {
            println!("{bar}");
        }
    }

    fn set_draw_line_str(&mut self, s: Option<String>) {
        self.draw_line_str = s;
    }

    fn print_button(&mut self, text: &str, value: ButtonValue) {
        self.last_line_is_temporary = false;
        self.current_line.push_str(text);
        self.events.push(OutputEvent::Button {
            text: text.to_string(),
            value,
        });
        if self.echo_stdout {
            print!("{text}");
        }
    }

    fn clear_display(&mut self) {
        self.last_line_is_temporary = false;
        self.lines.clear();
        self.current_line.clear();
        self.events.push(OutputEvent::ClearDisplay);
    }

    fn clear_lines(&mut self, count: usize) {
        self.last_line_is_temporary = false;
        let keep = self.lines.len().saturating_sub(count);
        self.lines.truncate(keep);
        self.events.push(OutputEvent::ClearLines(count));
    }

    fn clear_text_box(&mut self) {
        self.events.push(OutputEvent::ClearTextBox);
    }

    fn debug_print(&mut self, text: &str) {
        self.debug_lines.push(text.to_string());
        self.events.push(OutputEvent::Debug(text.to_string()));
    }

    fn debug_new_line(&mut self) {
        self.debug_lines.push(String::new());
    }

    fn debug_clear(&mut self) {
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
    }

    fn set_use_user_style(&mut self, v: bool) {
        self.use_user_style = v;
    }

    fn set_use_set_color_style(&mut self, v: bool) {
        self.use_set_color_style = v;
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
    }

    fn set_tooltip_delay(&mut self, ms: i32) {
        self.tooltip_delay = ms;
    }

    fn set_tooltip_duration(&mut self, ms: i32) {
        self.tooltip_duration = ms;
    }

    fn set_position(&mut self, position: Option<ScriptPosition>, function: &str) {
        self.position = position;
        self.function_name.clear();
        self.function_name.push_str(function);
    }

    fn output_log(
        &self,
        path: &Path,
        _hide_info: bool,
        config: &Config,
    ) -> Result<bool, EmueraError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| EmueraError::exe(e.to_string()))?;
        }
        let mut text = self.lines.join("\n");
        if !self.current_line.is_empty() {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(&self.current_line);
        }
        let bytes = encode_era_str(&text, config.system_save_in_utf8, config.use_language);
        match std::fs::write(path, bytes) {
            Ok(()) => Ok(true),
            Err(_) => Ok(false),
        }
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
