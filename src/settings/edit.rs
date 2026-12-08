//! A one-line text field's contents: the text, the caret, and whether everything is selected.

const MAX_CHARS: usize = 80;

#[derive(Clone, Debug, PartialEq)]
pub struct TextEdit {
    text: Vec<char>,
    caret: usize,
    selected: bool,
}

impl TextEdit {
    /// Starts with `text` fully selected, so typing replaces it.
    pub fn new(text: &str) -> Self {
        let text: Vec<char> = clean(text).chars().take(MAX_CHARS).collect();
        let caret = text.len();
        Self { selected: !text.is_empty(), text, caret }
    }

    pub fn text(&self) -> String {
        self.text.iter().collect()
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn selected(&self) -> bool {
        self.selected
    }

    /// The text before the caret, to measure where the caret is drawn.
    pub fn before_caret(&self) -> String {
        self.text[..self.caret].iter().collect()
    }

    fn drop_selection(&mut self) {
        if self.selected {
            self.text.clear();
            self.caret = 0;
            self.selected = false;
        }
    }

    pub fn insert(&mut self, c: char) {
        if c.is_control() {
            return;
        }
        self.drop_selection();
        if self.text.len() < MAX_CHARS {
            self.text.insert(self.caret, c);
            self.caret += 1;
        }
    }

    /// Pastes `text`, cut to its first line.
    pub fn paste(&mut self, text: &str) {
        for c in clean(text).chars() {
            self.insert(c);
        }
    }

    pub fn backspace(&mut self) {
        if self.selected {
            self.drop_selection();
        } else if self.caret > 0 {
            self.caret -= 1;
            self.text.remove(self.caret);
        }
    }

    pub fn delete(&mut self) {
        if self.selected {
            self.drop_selection();
        } else if self.caret < self.text.len() {
            self.text.remove(self.caret);
        }
    }

    pub fn left(&mut self) {
        self.caret = if self.selected { 0 } else { self.caret.saturating_sub(1) };
        self.selected = false;
    }

    pub fn right(&mut self) {
        self.caret = if self.selected { self.text.len() } else { (self.caret + 1).min(self.text.len()) };
        self.selected = false;
    }

    pub fn home(&mut self) {
        self.caret = 0;
        self.selected = false;
    }

    pub fn end(&mut self) {
        self.caret = self.text.len();
        self.selected = false;
    }

    pub fn select_all(&mut self) {
        self.selected = !self.text.is_empty();
        self.caret = self.text.len();
    }
}

/// The first line, without control characters.
fn clean(text: &str) -> String {
    text.lines().next().unwrap_or("").chars().filter(|c| !c.is_control()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_replaces_a_selection_then_appends() {
        let mut e = TextEdit::new("Islamabad");
        assert!(e.selected());
        e.insert('P');
        e.insert('a');
        assert_eq!(e.text(), "Pa");
        assert!(!e.selected());
    }

    #[test]
    fn the_caret_moves_and_edits_in_the_middle() {
        let mut e = TextEdit::new("Lisbn");
        e.end();
        e.left();
        e.left();
        e.insert('o');
        assert_eq!(e.text(), "Lisobn");
        assert_eq!(e.before_caret(), "Liso");
        e.backspace();
        e.delete();
        assert_eq!(e.text(), "Lisn");
        e.home();
        e.backspace();
        assert_eq!(e.text(), "Lisn");
        e.end();
        e.delete();
        assert_eq!(e.text(), "Lisn");
    }

    #[test]
    fn backspace_deletes_a_selection_and_arrows_leave_it() {
        let mut e = TextEdit::new("Oslo");
        e.backspace();
        assert!(e.is_empty());
        let mut e = TextEdit::new("Oslo");
        e.left();
        assert_eq!(e.before_caret(), "");
        let mut e = TextEdit::new("Oslo");
        e.right();
        assert_eq!(e.before_caret(), "Oslo");
    }

    #[test]
    fn paste_takes_one_clean_line_and_the_length_is_capped() {
        let mut e = TextEdit::new("");
        e.paste("Berlin\r\nsecond line");
        assert_eq!(e.text(), "Berlin");
        e.paste(&"x".repeat(200));
        assert_eq!(e.text().chars().count(), MAX_CHARS);
        e.insert('\u{7}');
        assert_eq!(e.text().chars().count(), MAX_CHARS);
    }
}
