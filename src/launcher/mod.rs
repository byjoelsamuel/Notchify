//! The launcher: find an installed application by typing part of its name.
//!
//! The ranking is here and portable, because that is the part worth getting right and
//! the part that is awkward to judge by eye. Scanning the Start Menu and starting a
//! process live in `launcher::win`.

#[cfg(windows)]
mod view;
#[cfg(windows)]
mod win;

#[cfg(windows)]
pub use view::Launcher;
#[cfg(windows)]
pub use win::launch;

#[cfg(not(windows))]
mod stub;
#[cfg(not(windows))]
pub use stub::Launcher;

/// Something the launcher can start.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Entry {
    /// What the user sees and types against: the shortcut's name, without its suffix.
    pub name: String,
    /// The shortcut or executable to hand to the shell.
    pub path: String,
}

/// The most results worth showing. Beyond this the list is longer than the window and
/// nobody reads to the bottom of it anyway.
pub const MAX_RESULTS: usize = 7;

/// How well `name` matches `query`, higher being better, or None if it does not match.
///
/// A subsequence match rather than a substring one, so "vsc" finds "Visual Studio Code"
/// the way every launcher of this kind behaves. The bonuses are what stop that
/// generosity turning into nonsense: letters that start a word count for much more than
/// letters in the middle, a run of consecutive letters beats the same letters scattered,
/// and a shorter name wins a tie, so typing "code" offers Code before Code Helper.
pub fn score(query: &str, name: &str) -> Option<i32> {
    let query = query.trim();
    if query.is_empty() {
        return Some(0);
    }

    let haystack: Vec<char> = name.chars().flat_map(char::to_lowercase).collect();
    let needle: Vec<char> = query.chars().flat_map(char::to_lowercase).collect();
    if needle.len() > haystack.len() {
        return None;
    }

    let mut total = 0;
    let mut at = 0usize;
    let mut previous_index: Option<usize> = None;

    for want in needle {
        let found = haystack[at..].iter().position(|c| *c == want)? + at;

        // Starting a word is the strongest signal there is: it is how people abbreviate.
        let starts_word = found == 0
            || matches!(haystack.get(found - 1), Some(' ' | '-' | '_' | '.' | '/' | '\\'));
        total += if starts_word { 18 } else { 2 };

        // Consecutive letters mean the user typed a prefix rather than initials.
        if previous_index == Some(found.saturating_sub(1)) && found > 0 {
            total += 8;
        }

        previous_index = Some(found);
        at = found + 1;
    }

    // Shorter names are the better answer for the same letters.
    total -= (haystack.len() as i32) / 8;
    Some(total)
}

/// The best matches for a query, best first.
///
/// Ties break on name so the order does not shuffle between keystrokes, which is what
/// makes it safe to press Enter without looking.
pub fn rank<'a>(entries: &'a [Entry], query: &str, limit: usize) -> Vec<&'a Entry> {
    let mut scored: Vec<(i32, &Entry)> =
        entries.iter().filter_map(|e| score(query, &e.name).map(|s| (s, e))).collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));
    scored.into_iter().take(limit).map(|(_, e)| e).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries() -> Vec<Entry> {
        ["Visual Studio Code", "Code Helper", "Discord", "Steam", "OBS Studio", "Notepad"]
            .iter()
            .map(|n| Entry { name: (*n).to_string(), path: format!("C:\\{n}.lnk") })
            .collect()
    }

    #[test]
    fn initials_find_the_application() {
        let all = entries();
        let best = rank(&all, "vsc", MAX_RESULTS);
        assert_eq!(best.first().map(|e| e.name.as_str()), Some("Visual Studio Code"));
    }

    #[test]
    fn a_prefix_beats_scattered_letters() {
        // "Code Helper" starts with the whole word; "Visual Studio Code" contains it
        // later. The one that starts with it should win.
        let all = entries();
        let best = rank(&all, "code", MAX_RESULTS);
        assert_eq!(best.first().map(|e| e.name.as_str()), Some("Code Helper"));
    }

    #[test]
    fn a_query_that_matches_nothing_returns_nothing() {
        let all = entries();
        assert!(rank(&all, "zzzz", MAX_RESULTS).is_empty());
        assert_eq!(score("zzz", "Steam"), None);
    }

    #[test]
    fn an_empty_query_keeps_every_entry() {
        let all = entries();
        assert_eq!(rank(&all, "", MAX_RESULTS).len(), all.len());
        assert_eq!(rank(&all, "   ", MAX_RESULTS).len(), all.len());
    }

    #[test]
    fn matching_ignores_case() {
        assert!(score("STEAM", "Steam").is_some());
        assert!(score("steam", "STEAM").is_some());
    }

    #[test]
    fn a_query_longer_than_the_name_cannot_match() {
        assert_eq!(score("steamsteam", "Steam"), None);
    }

    #[test]
    fn the_limit_is_honoured() {
        let all = entries();
        assert_eq!(rank(&all, "", 3).len(), 3);
    }

    #[test]
    fn letters_must_appear_in_order() {
        // "mts" is in "Steam" as letters but not in that order.
        assert_eq!(score("mts", "Steam"), None);
        assert!(score("stm", "Steam").is_some());
    }

    #[test]
    fn ties_break_on_name_so_the_order_is_stable() {
        let same = vec![
            Entry { name: "Alpha".into(), path: "a".into() },
            Entry { name: "Alpha".into(), path: "b".into() },
        ];
        let first = rank(&same, "alpha", MAX_RESULTS);
        let again = rank(&same, "alpha", MAX_RESULTS);
        assert_eq!(first, again);
    }
}
