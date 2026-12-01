//! Display-line history with cheap trimming from the front.

use std::ops::Deref;

use crate::DisplayLine;

/// The displayed lines, oldest first.
///
/// `MaxLog` trimming drops lines from the front on every print once the history is full.
/// With a plain `Vec` each drop moves every remaining line (MaxLog 50000 made printing
/// ~25x slower than MaxLog 500). Here dropped lines only advance `head`; the storage is
/// compacted once the dead prefix reaches 1/8 of it, so a print costs amortised O(1).
#[derive(Clone, Default)]
pub struct LineLog {
    buf: Vec<DisplayLine>,
    head: usize,
}

impl LineLog {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.buf.clear();
        self.head = 0;
    }

    pub fn pop(&mut self) -> Option<DisplayLine> {
        if self.buf.len() == self.head {
            return None;
        }
        let line = self.buf.pop();
        if self.buf.len() == self.head {
            self.clear();
        }
        line
    }

    pub fn extend(&mut self, lines: impl IntoIterator<Item = DisplayLine>) {
        self.buf.extend(lines);
    }

    /// Drops the `count` oldest lines.
    pub fn drop_front(&mut self, count: usize) {
        let count = count.min(self.len());
        if count == self.len() {
            self.clear();
            return;
        }
        self.head += count;
        if self.head >= 64 && self.head * 8 >= self.buf.len() {
            self.buf.drain(..self.head);
            self.head = 0;
        }
    }
}

impl Deref for LineLog {
    type Target = [DisplayLine];

    fn deref(&self) -> &[DisplayLine] {
        &self.buf[self.head..]
    }
}

impl<'a> IntoIterator for &'a LineLog {
    type Item = &'a DisplayLine;
    type IntoIter = std::slice::Iter<'a, DisplayLine>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(n: i32) -> DisplayLine {
        let mut l = DisplayLine::new(Vec::new(), true, false);
        l.line_no = n;
        l
    }

    fn nos(log: &LineLog) -> Vec<i32> {
        log.iter().map(|l| l.line_no).collect()
    }

    #[test]
    fn front_trimming_keeps_order_and_compacts() {
        let mut log = LineLog::new();
        log.extend((0..1000).map(line));
        for i in 0..900 {
            log.drop_front(1);
            log.extend([line(1000 + i)]);
            assert_eq!(log.len(), 1000);
            assert_eq!(log[0].line_no, i + 1);
            assert!(log.head * 8 < log.buf.len() || log.head < 64, "dead prefix stays bounded");
        }
        assert_eq!(log.last().unwrap().line_no, 1899);
        assert_eq!(nos(&log)[..3], [900, 901, 902]);
    }

    #[test]
    fn pop_clear_and_overdrop() {
        let mut log = LineLog::new();
        log.extend((0..100).map(line));
        log.drop_front(70);
        assert_eq!(log.pop().unwrap().line_no, 99);
        assert_eq!(log.len(), 29);
        while log.pop().is_some() {}
        assert!(log.is_empty());
        assert!(log.pop().is_none());
        log.extend((0..5).map(line));
        assert_eq!(nos(&log), [0, 1, 2, 3, 4]);
        log.drop_front(10);
        assert!(log.is_empty());
    }
}
