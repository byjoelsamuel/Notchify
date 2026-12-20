//! Small text helpers for the panel. Portable on purpose: the truncation rule is the
//! kind of thing that panics in the field and is trivial to cover in CI.

/// Truncates on a character boundary, not a byte one, so a multi-byte title does not
/// panic the UI thread.
pub fn ellipsize(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_string();
    }
    let kept: String = s.chars().take(max_chars.saturating_sub(1)).collect();
    format!("{}\u{2026}", kept.trim_end())
}

/// Elapsed/total time as m:ss. Hours roll into the minutes field, which is fine for a
/// panel that shows songs.
pub fn mmss(secs: u64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ellipsize_keeps_short_strings() {
        assert_eq!(ellipsize("short", 10), "short");
    }

    #[test]
    fn ellipsize_truncates_long_strings() {
        let out = ellipsize("abcdefghij", 5);
        assert!(out.ends_with('\u{2026}'), "{out}");
        assert!(out.chars().count() <= 5, "{out}");
    }

    #[test]
    fn ellipsize_does_not_split_a_multibyte_character() {
        // A byte-wise truncate would panic here rather than shortening the string.
        let out = ellipsize("\u{65e5}\u{672c}\u{8a9e}\u{306e}\u{30bf}\u{30a4}\u{30c8}\u{30eb}", 4);
        assert!(out.ends_with('\u{2026}'), "{out}");
        assert!(out.chars().count() <= 4, "{out}");
    }

    #[test]
    fn ellipsize_at_the_exact_limit_is_untouched() {
        assert_eq!(ellipsize("abcde", 5), "abcde");
    }

    #[test]
    fn mmss_pads_seconds() {
        assert_eq!(mmss(0), "0:00");
        assert_eq!(mmss(9), "0:09");
        assert_eq!(mmss(75), "1:15");
        assert_eq!(mmss(3_600), "60:00");
    }
}
