//! Text width measurement (`StringMeasure.cs`) behind a deterministic, GUI-free trait.

use emuera_core::{UseLanguage, strlen_lang};

/// Measures rendered text width in pixels.
pub trait StringMeasure: Send {
    fn measure_text(&self, text: &str, font_name: &str, font_size: i32, font_style: i64) -> i32;
    fn clone_box(&self) -> Box<dyn StringMeasure>;
}

impl Clone for Box<dyn StringMeasure> {
    fn clone(&self) -> Self {
        self.clone_box()
    }
}

/// Fixed-pitch measurement: every half-width cell is `font_size / 2` px wide,
/// full-width characters take two cells (`strlen_lang`), tabs expand to 8 spaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonospaceStringMeasure {
    pub use_language: UseLanguage,
}

impl MonospaceStringMeasure {
    pub fn new(use_language: UseLanguage) -> Self {
        Self { use_language }
    }
}

impl Default for MonospaceStringMeasure {
    fn default() -> Self {
        Self::new(UseLanguage::Japanese)
    }
}

impl StringMeasure for MonospaceStringMeasure {
    fn measure_text(&self, text: &str, _font_name: &str, font_size: i32, _font_style: i64) -> i32 {
        if text.is_empty() {
            return 0;
        }
        let expanded;
        let text = if text.contains('\t') {
            expanded = text.replace('\t', "        ");
            expanded.as_str()
        } else {
            text
        };
        let cells = strlen_lang(text, self.use_language) as i32;
        cells * (font_size.max(1) / 2)
    }

    fn clone_box(&self) -> Box<dyn StringMeasure> {
        Box::new(*self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_and_fullwidth() {
        let m = MonospaceStringMeasure::default();
        assert_eq!(m.measure_text("", "f", 18, 0), 0);
        assert_eq!(m.measure_text("abc", "f", 18, 0), 27);
        assert_eq!(m.measure_text("あ", "f", 18, 0), 18);
        assert_eq!(m.measure_text("aあ", "f", 20, 1), 30);
    }

    #[test]
    fn tab_is_eight_cells_and_size_clamped() {
        let m = MonospaceStringMeasure::default();
        assert_eq!(m.measure_text("\t", "f", 16, 0), 8 * 8);
        assert_eq!(m.measure_text("a", "f", 0, 0), 0);
        assert_eq!(m.measure_text("a", "f", 1, 0), 0);
        assert_eq!(m.measure_text("a", "f", -5, 0), 0);
    }

    #[test]
    fn boxed_clone_works() {
        let b: Box<dyn StringMeasure> = Box::new(MonospaceStringMeasure::default());
        let c = b.clone();
        assert_eq!(b.measure_text("ab", "f", 16, 0), c.measure_text("ab", "f", 16, 0));
    }
}