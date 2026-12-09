//! `tabwise eval`: how good and how fast suggestions are, measured instead of guessed. Real texts are "typed" one
//! position at a time (every word start, and two letters into every longer word); each suggestion is compared with
//! what the text really says next.
//!
//! - right: the suggestion's first word is what comes next (Tab would have helped)
//! - wrong: it showed something else (a distraction)
//! - gained: characters that Tab presses would have typed correctly

use std::time::Instant;

use crate::service::{Engine, Field};
use crate::suggest::chunks;

#[derive(Debug, Default, Clone)]
pub struct Report {
    pub positions: usize,
    pub shown: usize,
    pub right: usize,
    pub wrong: usize,
    pub gained_chars: usize,
    pub latencies: Vec<f64>,
    /// Time until the first word could be shown (shown suggestions only).
    pub first_word: Vec<f64>,
}

impl Report {
    pub fn percentile(&self, p: f64) -> f64 {
        percentile(&self.latencies, p)
    }
}

fn percentile(values: &[f64], p: f64) -> f64 {
    {
        let mut v = values.to_vec();
        if v.is_empty() {
            return 0.0;
        }
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        v[((v.len() - 1) as f64 * p).round() as usize]
    }
}

impl Report {
    /// One number to compare runs: characters gained per position, minus a penalty for wrong suggestions.
    pub fn score(&self) -> f64 {
        if self.positions == 0 {
            return 0.0;
        }
        (self.gained_chars as f64 - 3.0 * self.wrong as f64) / self.positions as f64
    }

    pub fn summary(&self) -> String {
        let pct = |a: usize, b: usize| if b == 0 { 0.0 } else { 100.0 * a as f64 / b as f64 };
        format!(
            "score {:.2} | shown {:.0}% | right {:.0}% of shown | wrong {} | gained {} chars ({:.1}/pos) | first word {:.0} ms (p90 {:.0}) | whole {:.0} ms, p90 {:.0} ms, max {:.0} ms",
            self.score(),
            pct(self.shown, self.positions),
            pct(self.right, self.shown),
            self.wrong,
            self.gained_chars,
            self.gained_chars as f64 / self.positions.max(1) as f64,
            percentile(&self.first_word, 0.5),
            percentile(&self.first_word, 0.9),
            self.percentile(0.5),
            self.percentile(0.9),
            self.percentile(1.0),
        )
    }
}

/// Characters of `suggestion` that are right, taken word by word as Tab takes them: a word without the punctuation
/// stuck to it first, that punctuation with the next press.
pub fn gained(suggestion: &str, truth: &str) -> usize {
    let mut taken = 0usize;
    for chunk in chunks(suggestion) {
        let word_end = chunk.char_indices().rfind(|(_, c)| c.is_alphanumeric()).map(|(i, c)| i + c.len_utf8()).unwrap_or(chunk.len());
        for (start, stop) in [(0, word_end), (word_end, chunk.len())] {
            if start >= stop {
                continue;
            }
            let piece = &chunk[start..stop];
            let end = taken + piece.len();
            // A word counts only when it ends there in the truth too ("vol" is not "volgende").
            let fits = truth.len() >= end
                && truth.is_char_boundary(end)
                && &truth[taken..end] == piece
                && truth[end..].chars().next().is_none_or(|c| !c.is_alphanumeric());
            if !fits {
                return taken;
            }
            taken = end;
        }
    }
    taken
}

/// Texts separated by lines with `---`; a first line `# title` is the window title.
pub fn parse_corpus(text: &str) -> Vec<(String, String)> {
    text.replace("\r\n", "\n")
        .split("\n---\n")
        .filter_map(|block| {
            let block = block.trim_matches('\n');
            if block.is_empty() {
                return None;
            }
            match block.strip_prefix("# ") {
                Some(rest) => {
                    let (title, body) = rest.split_once('\n').unwrap_or((rest, ""));
                    Some((title.trim().to_string(), body.to_string()))
                }
                None => Some((String::new(), block.to_string())),
            }
        })
        .collect()
}

/// The positions in `text` to test: word starts, and two letters into words of four letters or more.
pub fn positions(text: &str) -> Vec<usize> {
    let mut out = Vec::new();
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    for (k, &(i, c)) in chars.iter().enumerate() {
        if k < 8 || !c.is_alphanumeric() {
            continue;
        }
        let previous = chars[k - 1].1;
        if previous == ' ' {
            out.push(i);
            let word_len = chars[k..].iter().take_while(|(_, c)| c.is_alphanumeric()).count();
            if word_len >= 4 {
                out.push(chars[k + 2].0);
            }
        }
    }
    out
}

pub fn run(engine: &Engine, corpus: &str, verbose: bool) -> Report {
    let mut report = Report::default();
    for (title, text) in parse_corpus(corpus) {
        if verbose {
            println!("── {title}");
        }
        for at in positions(&text) {
            let before = &text[..at];
            let truth = text[at..].split('\n').next().unwrap_or("");
            let field = Field { before: before.to_string(), app: "eval".into(), title: title.clone(), ..Default::default() };
            let started = Instant::now();
            let mut first: Option<f64> = None;
            let suggestion = engine
                .suggest_with(&field, false, &mut |_| {
                    first.get_or_insert(started.elapsed().as_secs_f64() * 1000.0);
                })
                .unwrap_or_default();
            let whole = started.elapsed().as_secs_f64() * 1000.0;
            report.latencies.push(whole);
            if !suggestion.is_empty() {
                report.first_word.push(first.unwrap_or(whole));
            }
            report.positions += 1;
            if suggestion.is_empty() {
                continue;
            }
            report.shown += 1;
            let g = gained(&suggestion, truth);
            if g > 0 {
                report.right += 1;
                report.gained_chars += g;
            } else {
                report.wrong += 1;
            }
            if verbose {
                let tail: String = before.chars().rev().take(24).collect::<Vec<_>>().into_iter().rev().collect();
                println!(
                    "{} …{:<24}│{:<28}│ {}",
                    if g > 0 { "✓" } else { "✗" },
                    tail.replace('\n', "⏎"),
                    suggestion,
                    truth.chars().take(28).collect::<String>()
                );
            }
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gains_whole_words_only() {
        assert_eq!(gained(" de volgende week", " de volgende maand"), " de volgende".len());
        assert_eq!(gained("lgende week", "lgende week rond"), "lgende week".len());
        assert_eq!(gained(" vol", " volgende"), 0);
        assert_eq!(gained(" iets", " anders"), 0);
        assert_eq!(gained(" ongemak.", " ongemak en"), " ongemak".len());
        assert_eq!(gained(" ongemak. Ik", " ongemak. Ik ben"), " ongemak. Ik".len());
    }

    #[test]
    fn corpus_and_positions() {
        let corpus = parse_corpus("# A\nHallo daar wereld\n---\n# B\nTwee");
        assert_eq!(corpus.len(), 2);
        assert_eq!(corpus[0].0, "A");
        let p = positions("Hallo daar wereld");
        let text = "Hallo daar wereld";
        let starts: Vec<&str> = p.iter().map(|&i| &text[i..]).collect();
        assert_eq!(starts, vec!["wereld", "reld"]);
    }
}
