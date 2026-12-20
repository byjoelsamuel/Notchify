//! Clipboard history.
//!
//! The ring and its rules are portable and tested; only reading and writing the
//! clipboard itself is Win32. The rules are where the behaviour lives: what counts as a
//! duplicate, what is too big to keep, and what a one-line preview of a copied paragraph
//! should look like.

use std::collections::VecDeque;

#[cfg(windows)]
mod win;

#[cfg(windows)]
pub use win::ClipboardBridge;

#[cfg(not(windows))]
mod stub;

#[cfg(not(windows))]
pub use stub::ClipboardBridge;

/// The largest entry worth keeping, in bytes of UTF-8.
///
/// Copying a whole document is common and holding several megabytes of it in a notch
/// overlay is not. Anything larger is dropped rather than truncated: a half a paragraph
/// pasted back is worse than nothing pasted back.
pub const MAX_ENTRY_BYTES: usize = 64 * 1024;

/// Characters in the one-line preview.
pub const PREVIEW_CHARS: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// What was copied, kept whole so it can be put back exactly.
    pub text: String,
    /// A single line fit for the panel.
    pub preview: String,
}

#[derive(Debug, Clone, Default)]
pub struct History {
    entries: VecDeque<Entry>,
    capacity: usize,
}

impl History {
    pub fn new(capacity: usize) -> Self {
        Self { entries: VecDeque::new(), capacity: capacity.max(1) }
    }

    /// Records a clipboard value, newest first. Returns whether it was kept.
    ///
    /// A value already in the history moves to the front rather than appearing twice:
    /// pasting around a document re-copies the same snippets, and a history full of one
    /// repeated line is useless.
    pub fn push(&mut self, text: &str) -> bool {
        if text.trim().is_empty() || text.len() > MAX_ENTRY_BYTES {
            return false;
        }

        if let Some(at) = self.entries.iter().position(|e| e.text == text) {
            // Already the newest: nothing to do, and no reason to count it as a change.
            if at == 0 {
                return false;
            }
            let existing = self.entries.remove(at).expect("position was in range");
            self.entries.push_front(existing);
            return true;
        }

        self.entries.push_front(Entry { preview: preview(text, PREVIEW_CHARS), text: text.into() });
        while self.entries.len() > self.capacity {
            self.entries.pop_back();
        }
        true
    }

    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter()
    }

    pub fn get(&self, index: usize) -> Option<&Entry> {
        self.entries.get(index)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Changes the cap, dropping the oldest entries if it shrank.
    pub fn set_capacity(&mut self, capacity: usize) {
        self.capacity = capacity.max(1);
        while self.entries.len() > self.capacity {
            self.entries.pop_back();
        }
    }
}

/// One line standing in for a copied value.
///
/// Runs of whitespace, newlines included, collapse to a single space, because a copied
/// paragraph is mostly newlines and a preview full of them is unreadable. Truncation is
/// on a character boundary, since copied text is routinely not ASCII.
pub fn preview(text: &str, max_chars: usize) -> String {
    let mut out = String::with_capacity(max_chars.min(text.len()) + 1);
    let mut chars = 0usize;
    let mut pending_space = false;

    for c in text.trim().chars() {
        if c.is_whitespace() {
            pending_space = true;
            continue;
        }
        if pending_space && chars > 0 {
            if chars >= max_chars {
                break;
            }
            out.push(' ');
            chars += 1;
        }
        pending_space = false;
        if chars >= max_chars {
            out.push('…');
            return out;
        }
        out.push(c);
        chars += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_arrive_newest_first() {
        let mut h = History::new(4);
        assert!(h.push("one"));
        assert!(h.push("two"));
        assert_eq!(h.get(0).unwrap().text, "two");
        assert_eq!(h.get(1).unwrap().text, "one");
    }

    #[test]
    fn re_copying_the_newest_value_changes_nothing() {
        let mut h = History::new(4);
        h.push("one");
        assert!(!h.push("one"), "no change to report");
        assert_eq!(h.len(), 1);
    }

    #[test]
    fn re_copying_an_older_value_moves_it_to_the_front() {
        // Pasting around a document re-copies the same snippets; a history that held one
        // line four times over would be useless.
        let mut h = History::new(4);
        h.push("one");
        h.push("two");
        h.push("three");
        assert!(h.push("one"));
        assert_eq!(h.len(), 3);
        assert_eq!(h.get(0).unwrap().text, "one");
        assert_eq!(h.get(1).unwrap().text, "three");
    }

    #[test]
    fn the_oldest_entry_falls_off_the_end() {
        let mut h = History::new(2);
        h.push("one");
        h.push("two");
        h.push("three");
        assert_eq!(h.len(), 2);
        assert_eq!(h.get(0).unwrap().text, "three");
        assert_eq!(h.get(1).unwrap().text, "two");
    }

    #[test]
    fn blank_values_are_ignored() {
        let mut h = History::new(4);
        assert!(!h.push(""));
        assert!(!h.push("   \n\t "));
        assert!(h.is_empty());
    }

    #[test]
    fn an_oversized_value_is_dropped_whole() {
        // Truncating would mean pasting back half a paragraph, which is worse than
        // pasting back nothing.
        let mut h = History::new(4);
        let big = "x".repeat(MAX_ENTRY_BYTES + 1);
        assert!(!h.push(&big));
        assert!(h.is_empty());
        assert!(h.push(&"x".repeat(MAX_ENTRY_BYTES)));
    }

    #[test]
    fn shrinking_the_cap_drops_the_oldest() {
        let mut h = History::new(5);
        for s in ["a", "b", "c", "d"] {
            h.push(s);
        }
        h.set_capacity(2);
        assert_eq!(h.len(), 2);
        assert_eq!(h.get(0).unwrap().text, "d");

        // A cap of zero would mean a history that cannot hold anything.
        h.set_capacity(0);
        assert_eq!(h.len(), 1);
    }

    #[test]
    fn clearing_empties_it() {
        let mut h = History::new(4);
        h.push("one");
        h.clear();
        assert!(h.is_empty());
    }

    #[test]
    fn a_preview_collapses_newlines_and_runs_of_space() {
        assert_eq!(preview("line one\n\nline two", 64), "line one line two");
        assert_eq!(preview("  padded  \t out  ", 64), "padded out");
    }

    #[test]
    fn a_preview_is_truncated_with_an_ellipsis() {
        let p = preview(&"abcdefghij".repeat(10), 12);
        assert_eq!(p.chars().count(), 13, "twelve characters and the ellipsis");
        assert!(p.ends_with('…'));
    }

    #[test]
    fn a_preview_does_not_split_a_multibyte_character() {
        // Copied text is routinely not ASCII, and slicing by byte would panic here.
        let p = preview("日本語のテキストをコピーしました", 5);
        assert_eq!(p.chars().count(), 6);
        assert!(p.starts_with("日本語のテ"));
    }

    #[test]
    fn a_short_value_previews_whole_without_an_ellipsis() {
        assert_eq!(preview("short", 64), "short");
        // Exactly at the limit is not truncated either.
        assert_eq!(preview("abcde", 5), "abcde");
    }

    #[test]
    fn the_preview_is_stored_alongside_the_text() {
        let mut h = History::new(4);
        h.push("first line\nsecond line");
        let entry = h.get(0).unwrap();
        assert_eq!(entry.preview, "first line second line");
        assert_eq!(entry.text, "first line\nsecond line", "the original is kept whole");
    }
}
