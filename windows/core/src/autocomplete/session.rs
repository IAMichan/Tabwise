//! The suggestion on screen and what keys and reads do to it: the platform-free part of the Mac's
//! `AutocompleteController` (accepting a word or all, typing through, dismissing).

use std::collections::VecDeque;

use super::prompt::CompletionPrompt;
use super::suggestion::{AcceptOptions, CompletionOptions, CompletionResult, CompletionSuggestion};

/// A suggestion on screen in one field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposal {
    pub suggestion: CompletionSuggestion,
    /// The text before the cursor the suggestion continues; it grows as words are taken or typed through.
    pub anchor: String,
    /// The anchor when the suggestion first appeared (used to detect an untouched Escape rejection of a learned phrase).
    pub initial_anchor: String,
    /// The field it belongs to (`prompt::field_key`).
    pub field: String,
    /// The app it was made in (for the statistics).
    pub app: String,
    /// No word of it taken yet: the first take counts as a suggestion accepted.
    pub fresh: bool,
    /// From the user's own phrases (`learning::CompletionPhrases`), not the model: Escape makes it count less.
    pub learned: bool,
}

/// What a fresh read of the field did to the suggestion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadOutcome {
    /// Nothing on screen.
    None,
    /// It still fits (the same text, or letters typed that it predicted): show what is left.
    Kept,
    /// The user typed it to its end: suggest again right away, as after accepting all of it.
    Finished,
    /// The text went another way: it is gone.
    Dropped,
}

/// What an accept key typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Accepted {
    pub text: String,
    /// The first take of this suggestion.
    pub first: bool,
    /// Nothing is left of it.
    pub finished: bool,
    pub app: String,
    /// The text before the cursor once the app shows what was typed.
    pub anchor: String,
}

#[derive(Debug, Default)]
pub struct Session {
    proposal: Option<Proposal>,
}

impl Session {
    pub fn proposal(&self) -> Option<&Proposal> {
        self.proposal.as_ref()
    }

    pub fn is_showing(&self) -> bool {
        self.proposal.is_some()
    }

    pub fn show(&mut self, suggestion: CompletionSuggestion, anchor: &str, field: &str, app: &str) {
        self.show_with_origin(suggestion, anchor, field, app, false);
    }

    pub fn show_learned(&mut self, suggestion: CompletionSuggestion, anchor: &str, field: &str, app: &str) {
        self.show_with_origin(suggestion, anchor, field, app, true);
    }

    fn show_with_origin(&mut self, suggestion: CompletionSuggestion, anchor: &str, field: &str, app: &str, learned: bool) {
        self.proposal = Some(Proposal {
            suggestion,
            anchor: anchor.into(),
            initial_anchor: anchor.into(),
            field: field.into(),
            app: app.into(),
            fresh: true,
            learned,
        });
    }

    /// Hides the suggestion; true when there was one.
    pub fn dismiss(&mut self) -> bool {
        self.proposal.take().is_some()
    }

    /// The field was read again (after a key, or after Tabwise typed): letters typed that the suggestion predicted move it
    /// on; anything else drops it.
    pub fn on_read(&mut self, field: &str, before: &str) -> ReadOutcome {
        let Some(proposal) = self.proposal.as_mut() else { return ReadOutcome::None };
        if proposal.field != field {
            self.proposal = None;
            return ReadOutcome::Dropped;
        }
        if before == proposal.anchor {
            return ReadOutcome::Kept;
        }
        let Some(typed) = before.strip_prefix(proposal.anchor.as_str()) else {
            self.proposal = None;
            return ReadOutcome::Dropped;
        };
        if !proposal.suggestion.consume(typed) {
            self.proposal = None;
            return ReadOutcome::Dropped;
        }
        proposal.anchor = before.to_string();
        if proposal.suggestion.is_empty() {
            self.proposal = None;
            return ReadOutcome::Finished;
        }
        ReadOutcome::Kept
    }

    /// Whether the suggestion belongs to this text in this app. The window title is left out: some change it by themselves.
    pub fn fits(&self, app: &str, before: &str) -> bool {
        self.proposal.as_ref().is_some_and(|p| p.app == app && p.anchor == before)
    }

    /// Takes the next word (or all) for typing. `None` when nothing is on screen.
    pub fn accept(&mut self, all: bool, options: AcceptOptions) -> Option<Accepted> {
        let proposal = self.proposal.as_mut()?;
        let text = if all { proposal.suggestion.accept_all() } else { proposal.suggestion.accept_next_chunk(options) };
        if text.is_empty() {
            self.proposal = None;
            return None;
        }
        let first = proposal.fresh;
        proposal.fresh = false;
        proposal.anchor.push_str(&text);
        let app = proposal.app.clone();
        let anchor = proposal.anchor.clone();
        let finished = proposal.suggestion.is_empty();
        if finished {
            self.proposal = None;
        }
        Some(Accepted { text, first, finished, app, anchor })
    }
}

struct Remembered {
    prompt: CompletionPrompt,
    options: CompletionOptions,
    result: Option<CompletionResult>,
}

/// What the model said about the text in this field, also when it had nothing to say. The model is asked greedily, so the
/// same prompt gives the same answer: a space after a word (left out of the prompt), an arrow key or a typo taken back
/// needs no new request. In memory only, and one field at a time. After `CompletionMemo` on the Mac.
#[derive(Default)]
pub struct Memo {
    entries: VecDeque<Remembered>,
}

impl Memo {
    const LIMIT: usize = 32;

    pub fn remember(&mut self, prompt: CompletionPrompt, options: CompletionOptions, result: Option<CompletionResult>) {
        self.entries.retain(|e| e.prompt.context == prompt.context && !(e.prompt.text == prompt.text && e.options == options));
        self.entries.push_back(Remembered { prompt, options, result });
        if self.entries.len() > Self::LIMIT {
            self.entries.pop_front();
        }
    }

    pub fn forget(&mut self) {
        self.entries.clear();
    }

    /// The answer to this prompt, or what is left of the answer to an earlier one this text went along with. `None`: the
    /// model has to be asked; `Some(None)`: it was, and was not sure enough.
    pub fn recall(&self, prompt: &CompletionPrompt, options: &CompletionOptions) -> Option<Option<CompletionResult>> {
        let known = || self.entries.iter().rev().filter(|e| e.options == *options && e.prompt.context == prompt.context);
        if let Some(same) = known().find(|e| e.prompt.text == prompt.text) {
            return Some(same.result.clone());
        }
        known().find_map(|e| {
            let result = e.result.as_ref()?;
            let typed = prompt.text.strip_prefix(e.prompt.text.as_str())?;
            let rest = result.text.strip_prefix(typed)?;
            (!rest.trim().is_empty()).then(|| Some(CompletionResult { text: rest.to_string(), ..*result }))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session() -> Session {
        let mut s = Session::default();
        s.show(CompletionSuggestion::new(" see you tomorrow."), "I will", "field", "outlook");
        s
    }

    #[test]
    fn accepts_word_then_all() {
        let mut s = session();
        let a = s.accept(false, AcceptOptions::default()).unwrap();
        assert_eq!((a.text.as_str(), a.first, a.finished), (" see", true, false));
        assert_eq!(s.proposal().unwrap().anchor, "I will see");
        let a = s.accept(true, AcceptOptions::default()).unwrap();
        assert_eq!((a.text.as_str(), a.first, a.finished), (" you tomorrow.", false, true));
        assert_eq!(a.anchor, "I will see you tomorrow.");
        assert!(!s.is_showing());
        assert!(s.accept(false, AcceptOptions::default()).is_none());
    }

    #[test]
    fn attached_punctuation_comes_with_the_last_word() {
        let mut s = Session::default();
        s.show(CompletionSuggestion::new(" now."), "Go", "f", "a");
        let options = AcceptOptions { attached_punctuation: true, trailing_space: false };
        let a = s.accept(false, options).unwrap();
        assert_eq!(a.text, " now.");
        assert!(a.finished);
    }

    #[test]
    fn typing_through_keeps_it() {
        let mut s = session();
        assert_eq!(s.on_read("field", "I will"), ReadOutcome::Kept);
        assert_eq!(s.on_read("field", "I will se"), ReadOutcome::Kept);
        assert_eq!(s.proposal().unwrap().suggestion.remaining(), "e you tomorrow.");
        assert_eq!(s.on_read("field", "I will see you tomorrow."), ReadOutcome::Finished);
        assert!(!s.is_showing());
        assert_eq!(s.on_read("field", "x"), ReadOutcome::None);
    }

    #[test]
    fn other_text_drops_it() {
        let mut s = session();
        assert_eq!(s.on_read("field", "I will go"), ReadOutcome::Dropped);
        let mut s = session();
        assert_eq!(s.on_read("field", "I wil"), ReadOutcome::Dropped);
        let mut s = session();
        assert_eq!(s.on_read("other", "I will"), ReadOutcome::Dropped);
        let mut s = session();
        assert!(s.dismiss());
        assert!(!s.dismiss());
    }

    #[test]
    fn accepted_word_then_read_keeps_rest() {
        let mut s = session();
        s.accept(false, AcceptOptions::default());
        // The app now shows the word Tabwise typed.
        assert_eq!(s.on_read("field", "I will see"), ReadOutcome::Kept);
        assert_eq!(s.proposal().unwrap().suggestion.remaining(), " you tomorrow.");
    }

    #[test]
    fn fits_only_its_own_text() {
        let mut s = session();
        assert!(s.fits("outlook", "I will"));
        assert!(!s.fits("outlook", "I will not"), "clicked elsewhere while the model wrote");
        assert!(!s.fits("notepad", "I will"));
        s.accept(false, AcceptOptions::default());
        assert!(s.fits("outlook", "I will see"));
        s.dismiss();
        assert!(!s.fits("outlook", "I will see"));
    }

    #[test]
    fn memo_answers_what_was_asked_before() {
        let prompt = |context: &str, text: &str| CompletionPrompt { context: context.into(), text: text.into() };
        let answer = |text: &str| Some(CompletionResult { text: text.into(), truncated: true, unfinished: false });
        let options = CompletionOptions::new(8, 0.5);
        let mut memo = Memo::default();
        assert_eq!(memo.recall(&prompt("a", "I will"), &options), None);
        memo.remember(prompt("a", "I will"), options, answer(" see you"));
        memo.remember(prompt("a", "Maybe"), options, None);
        assert_eq!(memo.recall(&prompt("a", "I will"), &options), Some(answer(" see you")));
        assert_eq!(memo.recall(&prompt("a", "Maybe"), &options), Some(None), "not sure then, not sure now");
        // A typo taken back halfway through the suggestion.
        assert_eq!(memo.recall(&prompt("a", "I will s"), &options), Some(answer("ee you")));
        // Another way, its end, other context or other certainty: the model is asked.
        assert_eq!(memo.recall(&prompt("a", "I will go"), &options), None);
        assert_eq!(memo.recall(&prompt("a", "I will see you"), &options), None);
        assert_eq!(memo.recall(&prompt("a", "Maybe not"), &options), None);
        assert_eq!(memo.recall(&prompt("b", "I will"), &options), None);
        assert_eq!(memo.recall(&prompt("a", "I will"), &options.continuing()), None);
        // Another field: the text of the first is gone.
        memo.remember(prompt("b", "Hello"), options, None);
        assert_eq!(memo.recall(&prompt("a", "I will"), &options), None);
        for i in 0..100 {
            memo.remember(prompt("b", &format!("Hello {i}")), options, None);
        }
        assert_eq!(memo.entries.len(), Memo::LIMIT);
        memo.forget();
        assert_eq!(memo.recall(&prompt("b", "Hello 99"), &options), None);
    }
}
