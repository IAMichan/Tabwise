//! What the model reads. A base model continues whatever it is given, so the prompt is the text itself with a little
//! context in front: notes about the user and the window title. The front stays the same while the user types, and the
//! text is cut at the top in steps of `STEP` characters, so llama.cpp's cache covers everything but the newest keys.

use crate::config::Config;

/// The text before the cursor is cut at the top in steps this big, so the prompt's start moves rarely.
const STEP: usize = 256;

/// The last `max` characters of `text` or a little more, starting at a point that only moves every `STEP` characters,
/// moved on to the start of a word.
pub fn stable_tail(text: &str, max: usize) -> &str {
    let count = text.chars().count();
    if count <= max {
        return text;
    }
    let skip = (count - max).div_ceil(STEP) * STEP;
    let start = text.char_indices().nth(skip).map(|(i, _)| i).unwrap_or(text.len());
    let rest = &text[start..];
    match rest.find(char::is_whitespace) {
        Some(i) if i < 40 => rest[i..].trim_start_matches([' ', '\t']),
        _ => rest,
    }
}

/// Characters of the text's start to recognise it by.
const START: usize = 64;

/// Where the text in the prompt starts, kept between keys. The apps hand over only the last part of a long text (on
/// Windows `context_chars` + 300 characters), so counted from there the cut moves along with every key; the start of
/// the last prompt is looked up in the new text instead.
#[derive(Debug, Default)]
pub struct TextWindow {
    start: String,
}

impl TextWindow {
    /// As [`stable_tail`], from the same place as the last time while that is at most `max` characters back.
    pub fn cut<'a>(&mut self, text: &'a str, max: usize) -> &'a str {
        let kept = (!self.start.is_empty())
            .then(|| text.match_indices(&self.start).map(|(i, _)| &text[i..]).find(|t| t.chars().count() <= max))
            .flatten()
            // Another field that happens to have the same words near its end: that is too little to go on.
            .filter(|t| t.chars().count() >= max / 8);
        let cut = kept.unwrap_or_else(|| stable_tail(text, max));
        if kept.is_none() {
            self.start = cut.chars().take(START).collect();
        }
        cut
    }
}

fn clean_title(title: &str, app: &str) -> String {
    // "(3) Inbox - Outlook", "Slack [12]": counters change all the time and would change the prompt's start. Other
    // digits ("T3 Code", "Q4 report") stay.
    let mut out = String::new();
    let mut rest = title;
    while let Some(i) = rest.find(['(', '[']) {
        out.push_str(&rest[..i]);
        let close = if rest[i..].starts_with('(') { ')' } else { ']' };
        match rest[i + 1..].find(close) {
            Some(j) if j > 0 && rest[i + 1..i + 1 + j].chars().all(|c| c.is_ascii_digit() || c == '+') => rest = &rest[i + 2 + j..],
            _ => {
                out.push_str(&rest[i..i + 1]);
                rest = &rest[i + 1..];
            }
        }
    }
    out.push_str(rest);
    let title = out.split_whitespace().collect::<Vec<_>>().join(" ");
    let app_stem = app.trim_end_matches(".exe").trim_end_matches(".EXE");
    if title.is_empty() || (!app.is_empty() && (title.eq_ignore_ascii_case(app) || title.eq_ignore_ascii_case(app_stem))) {
        return String::new();
    }
    title.chars().take(120).collect()
}

/// Token healing. A prompt that ends inside a word ("de volg") or on a space makes a model continue from an odd token
/// ("eling", "2018"): it never saw the text cut there. So the end is taken off the prompt and handed back as a prefix
/// the answer must start with; the model then picks the real token ("volgende", " de") itself.
/// Returns (prompt text, forced prefix).
pub fn heal_split(before: &str) -> (&str, &str) {
    let word_start = before.char_indices().rev().take_while(|(_, c)| c.is_alphanumeric() || *c == '\'' || *c == '’').last().map(|(i, _)| i);
    if let Some(start) = word_start {
        let partial = &before[start..];
        // A whole long word (a URL, a code) is better left alone.
        if partial.len() <= 24 && start > 0 {
            // Words start with their space in most tokenizers (" de", not "de"): take the space along.
            let start = if before[..start].ends_with(' ') && !before[..start].ends_with("  ") { start - 1 } else { start };
            return (&before[..start], &before[start..]);
        }
        return (before, "");
    }
    if before.ends_with(' ') && !before.ends_with("  ") {
        return (&before[..before.len() - 1], " ");
    }
    (before, "")
}

/// The prompt for `text` (what is before the cursor, see [`TextWindow`]), written in `app` in a window called `title`.
pub fn build(config: &Config, text: &str, app: &str, title: &str) -> String {
    let mut prompt = String::new();
    let notes: Vec<&str> = [config.about_me.trim(), config.instructions.trim()].into_iter().filter(|s| !s.is_empty()).collect();
    if !notes.is_empty() {
        prompt.push_str(&notes.join("\n"));
        prompt.push_str("\n\n");
    }
    let title = clean_title(title, app);
    if !title.is_empty() {
        prompt.push_str(&title);
        prompt.push_str("\n\n");
    }
    prompt.push_str(text);
    prompt
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tail_moves_in_steps() {
        let text: String = (0..300).map(|i| format!("w{i} ")).collect();
        let a = stable_tail(&text, 1000);
        let longer = format!("{text}x");
        let b = stable_tail(&longer, 1000);
        assert!(b.starts_with(a.split_whitespace().next().unwrap()));
        assert!(a.chars().count() <= 1000);
        assert_eq!(stable_tail("short", 1000), "short");
    }

    #[test]
    fn window_stays_put_in_a_sliding_text() {
        let text: String = (0..1200).map(|i| format!("w{i} ")).collect();
        // What Windows hands over: the last 1800 characters, one more typed each time.
        let reads = (3000..4000).map(|end| &text[end - 1800..end]);
        let moves = |cuts: Vec<&str>| cuts.windows(2).filter(|w| !w[1].starts_with(w[0])).count();
        let mut window = TextWindow::default();
        let kept: Vec<&str> = reads.clone().map(|read| window.cut(read, 1500)).collect();
        assert!(kept.iter().all(|t| (1200..=1500).contains(&t.len())));
        assert!(moves(kept) <= 5);
        assert!(moves(reads.map(|read| stable_tail(read, 1500)).collect()) > 100);
    }

    #[test]
    fn window_moves_to_another_text() {
        let mut window = TextWindow::default();
        assert_eq!(window.cut("Hallo", 1000), "Hallo");
        assert_eq!(window.cut("Hallo Piet", 1000), "Hallo Piet");
        assert_eq!(window.cut("Iets heel anders. Hallo", 1000), "Iets heel anders. Hallo");
    }

    #[test]
    fn title_without_counters() {
        assert_eq!(clean_title("(12) Inbox - Outlook", "Outlook"), "Inbox - Outlook");
        assert_eq!(clean_title("Slack [3] - general (team)", "slack.exe"), "Slack - general (team)");
        assert_eq!(clean_title("T3 Code (Nightly)", "x"), "T3 Code (Nightly)");
        assert_eq!(clean_title("Notepad", "notepad.exe"), "");
    }

    #[test]
    fn healing() {
        assert_eq!(heal_split("voor de volg"), ("voor de", " volg"));
        assert_eq!(heal_split("(volg"), ("(", "volg"));
        assert_eq!(heal_split("voor de "), ("voor de", " "));
        assert_eq!(heal_split("Hallo, "), ("Hallo,", " "));
        assert_eq!(heal_split("Hallo,"), ("Hallo,", ""));
        assert_eq!(heal_split("dag  "), ("dag  ", ""));
        assert_eq!(heal_split("woord"), ("woord", ""));
        assert_eq!(heal_split("it's"), ("it's", ""));
        assert_eq!(heal_split("zeg it'"), ("zeg", " it'"));
    }

    #[test]
    fn prompt_has_notes_title_and_text() {
        let config = Config { about_me: "Ik ben Arjan.".into(), ..Config::default() };
        let prompt = build(&config, "Hallo Piet, ik", "Outlook", "Offerte - Bericht");
        assert_eq!(prompt, "Ik ben Arjan.\n\nOfferte - Bericht\n\nHallo Piet, ik");
    }
}
