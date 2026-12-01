//! Headless console model for Emuera (`GameView` without any GUI).
//!
//! Phase 5 Wave 1: `style`, `measure` and `parts` are complete; `button_parser`,
//! `buffer`, `html` and `console` expose frozen, compile-clean contracts that
//! Wave 2 fills in. No global mutable state anywhere; every display/style type
//! is `serde`-serializable.

pub mod buffer;
pub mod button_parser;
pub mod console;
pub mod html;
pub mod line_log;
pub mod measure;
pub mod parts;
pub mod style;

pub use buffer::{PrintStringBuffer, buttons_to_display_lines};
pub use button_parser::{ButtonPrimitive, split, split_button};
pub use console::VirtualConsole;
pub use html::{html_split_to_width, html_string_len};
pub use line_log::LineLog;
pub use measure::{MonospaceStringMeasure, StringMeasure};
pub use parts::{
    BackgroundImageLayer, DivPart, SoundCommand,
    ButtonValue, CbgLayerKind, CbgLayerView, CbgViewSnapshot, DisplayButton, DisplayLine,
    DisplayPart, FrontendEvent, ImagePart, ShapeKind, ShapePart, SpriteLookup, StyledStringPart,
    color_to_html_string,
};
pub use style::{
    BoxSides, DivDisplayMode, MixedNum, StyledBoxModel,
    ConsoleConfig, DisplayLineAlignment, FontStyleFlags, StringStyle, TooltipSettings,
};