//! LRC parsing, ported from x22's `lrclib.ts`.
//!
//! Hand-written rather than using `regex`, both to keep the binary small and because
//! the grammar is small enough that a scanner is clearer than a pattern: the awkward
//! parts are the fraction's digit count and telling a timestamp apart from a metadata
//! tag, and neither is helped by a regex.

/// Shown during an instrumental stretch, so the panel is never blank mid-song.
pub const INSTRUMENTAL: &str = "\u{266a}";

/// If the first lyric lands later than this, we prepend a note so there is something
/// on screen during the intro rather than an empty panel.
const INTRO_GAP_MS: u64 = 3_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LyricLine {
    pub at_ms: u64,
    pub text: String,
}

/// Reads one `[mm:ss.xx]` timestamp. Returns None for anything else, which is how
/// metadata tags like `[ar:Band]` and `[length:03:55]` get rejected — their first
/// field is not a number.
fn read_stamp(inner: &str) -> Option<u64> {
    let (mins, rest) = inner.split_once(':')?;
    if mins.is_empty() || !mins.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }

    // The fraction is separated by either '.' or ':' in the wild.
    let (secs, frac) = match rest.split_once(['.', ':']) {
        Some((s, f)) => (s, Some(f)),
        None => (rest, None),
    };
    if secs.is_empty() || !secs.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }

    let mut ms = mins.parse::<u64>().ok()? * 60_000 + secs.parse::<u64>().ok()? * 1_000;

    if let Some(frac) = frac {
        if frac.is_empty() || !frac.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        // The digit count decides the unit: ".5" is five tenths, ".50" is fifty
        // hundredths, ".500" is five hundred milliseconds. They are all 500ms, and
        // reading them as the same number would make two of the three wrong.
        let value = frac.parse::<u64>().ok()?;
        ms += match frac.len() {
            1 => value * 100,
            2 => value * 10,
            3 => value,
            // More than three digits is out of spec; take the first three.
            _ => frac[..3].parse::<u64>().ok()?,
        };
    }

    Some(ms)
}

/// Splits a line into its leading timestamps and the text that follows. A line may
/// carry several stamps when the same words recur, as a chorus does.
fn split_line(line: &str) -> (Vec<u64>, &str) {
    let mut stamps = Vec::new();
    let mut rest = line;

    loop {
        let trimmed = rest.trim_start();
        if !trimmed.starts_with('[') {
            break;
        }
        let Some(close) = trimmed.find(']') else { break };
        let Some(ms) = read_stamp(&trimmed[1..close]) else { break };
        stamps.push(ms);
        rest = &trimmed[close + 1..];
    }

    (stamps, rest.trim())
}

/// Parses an LRC document into timed lines, earliest first.
///
/// Returns an empty vector when nothing in the text is timed, which is the caller's
/// signal to treat the song as having no synced lyrics rather than showing a blank
/// panel.
pub fn parse(text: &str) -> Vec<LyricLine> {
    let mut lines: Vec<LyricLine> = Vec::new();

    for raw in text.lines() {
        let (stamps, body) = split_line(raw);
        if stamps.is_empty() {
            continue;
        }
        let text = if body.is_empty() { INSTRUMENTAL.to_string() } else { body.to_string() };
        for at_ms in stamps {
            lines.push(LyricLine { at_ms, text: text.clone() });
        }
    }

    if lines.is_empty() {
        return lines;
    }

    // A stamp repeated for a chorus arrives out of order, so sort rather than assume
    // the file is already sequential.
    lines.sort_by_key(|l| l.at_ms);

    if lines[0].at_ms > INTRO_GAP_MS {
        lines.insert(0, LyricLine { at_ms: 0, text: INSTRUMENTAL.to_string() });
    }

    lines
}

/// The index of the line that should be lit at `pos_ms`: the last one that has started.
/// Returns 0 before the first line, so there is always something to highlight.
pub fn index_at(lines: &[LyricLine], pos_ms: u64) -> usize {
    if lines.is_empty() {
        return 0;
    }
    // Binary search rather than a scan: this runs every frame, and a long song can
    // carry a couple of hundred lines.
    match lines.binary_search_by_key(&pos_ms, |l| l.at_ms) {
        Ok(i) => i,
        Err(0) => 0,
        Err(i) => i - 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_plain_file() {
        let got = parse("[00:00.05] first\n[00:06.51] second");
        assert_eq!(got.len(), 2);
        assert_eq!(got[0], LyricLine { at_ms: 50, text: "first".into() });
        assert_eq!(got[1], LyricLine { at_ms: 6_510, text: "second".into() });
    }

    #[test]
    fn fraction_digits_decide_the_unit() {
        // The case most likely to be got wrong: all three of these mean 1.5 seconds.
        for src in ["[00:01.5] x", "[00:01.50] x", "[00:01.500] x"] {
            let got = parse(src);
            assert_eq!(got[0].at_ms, 1_500, "{src} parsed as {}", got[0].at_ms);
        }
    }

    #[test]
    fn a_stamp_with_no_fraction_is_fine() {
        // 62s in, so the intro note lands first and the real line is second.
        let got = parse("[01:02] x");
        assert_eq!(got.last().unwrap().at_ms, 62_000);
        assert_eq!(got.last().unwrap().text, "x");
    }

    #[test]
    fn one_line_can_carry_several_stamps() {
        let got = parse("[00:02.00][01:20.00] chorus");
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].at_ms, 2_000);
        assert_eq!(got[1].at_ms, 80_000);
        assert_eq!(got[1].text, "chorus");
    }

    #[test]
    fn metadata_tags_are_not_timestamps() {
        let got = parse("[ar:Band]\n[ti:Song]\n[length:03:55]\n[00:01.00] real");
        assert_eq!(got.len(), 1, "got {got:?}");
        assert_eq!(got[0].text, "real");
    }

    #[test]
    fn a_late_first_line_gets_an_intro_note() {
        let got = parse("[00:30.00] late");
        assert_eq!(got[0], LyricLine { at_ms: 0, text: INSTRUMENTAL.into() });
        assert_eq!(got[1].text, "late");
    }

    #[test]
    fn an_early_first_line_gets_no_intro_note() {
        let got = parse("[00:01.00] early");
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].text, "early");
    }

    #[test]
    fn an_empty_stamped_line_becomes_a_note() {
        let got = parse("[00:01.00]\n[00:05.00] words");
        assert_eq!(got[0].text, INSTRUMENTAL);
        assert_eq!(got[1].text, "words");
    }

    #[test]
    fn untimed_text_yields_nothing() {
        // Plain lyrics with no stamps must not masquerade as synced ones.
        assert!(parse("just some words\nand more").is_empty());
        assert!(parse("").is_empty());
    }

    #[test]
    fn out_of_order_stamps_are_sorted() {
        let got = parse("[00:09.00] second\n[00:01.00] first");
        assert_eq!(got[0].text, "first");
        assert_eq!(got[1].text, "second");
    }

    #[test]
    fn index_at_tracks_the_current_line() {
        let lines = parse("[00:00.00] a\n[00:10.00] b\n[00:20.00] c");
        assert_eq!(index_at(&lines, 0), 0);
        assert_eq!(index_at(&lines, 9_999), 0);
        assert_eq!(index_at(&lines, 10_000), 1, "exactly on a boundary lights that line");
        assert_eq!(index_at(&lines, 15_000), 1);
        assert_eq!(index_at(&lines, 999_999), 2, "past the end stays on the last line");
        assert_eq!(index_at(&[], 1_000), 0, "empty input must not panic");
    }
}
