//! The controller: after a key it reads the field, keeps a suggestion that the user is typing along with (no model
//! call at all), or asks the worker for a new one. Accepting checks the field first (so a suggestion is never typed in
//! the wrong place), types the words with `SendInput` and moves the ghost along at once.
//!
//! When the accept key cannot be used (the field changed, the app lags), the key goes on to the app as if Tabwise were
//! not there: Tab still indents, moves focus, and so on.

use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tabwise_engine::suggest::{AcceptOptions, CompletionSuggestion};
use tabwise_engine::{log, Engine};

use super::field::{self, Read};
use super::overlay::{self, Ghost};
use super::{hook, Event};

struct Shown {
    suggestion: CompletionSuggestion,
    /// The text before the cursor that the suggestion goes on from.
    before: String,
    read: Arc<Read>,
}

struct Job {
    generation: u64,
    read: Arc<Read>,
    continuing: bool,
}

fn ghost(shown: &Shown, read: &Read) -> Option<Ghost> {
    let caret = read.caret?;
    Some(Ghost {
        text: shown.suggestion.remaining().to_string(),
        caret,
        font: read.font.clone(),
        right_edge: read.bounds.map(|b| b.x + b.width),
    })
}

fn worker(engine: Engine, jobs: Receiver<Job>, results: Sender<Event>) {
    while let Ok(mut job) = jobs.recv() {
        // Only the newest request counts.
        while let Ok(newer) = jobs.try_recv() {
            job = newer;
        }
        let text = engine.suggest_with(&job.read.field, job.continuing, &mut |partial| {
            let _ = results.send(Event::Partial { generation: job.generation, read: job.read.clone(), text: partial.to_string() });
        });
        let _ = results.send(Event::Result { generation: job.generation, read: job.read, text });
    }
}

pub fn start(engine: Engine, events: Receiver<Event>, results: Sender<Event>) {
    let (job_tx, job_rx) = std::sync::mpsc::channel::<Job>();
    let worker_engine = engine.clone();
    std::thread::Builder::new().name("tabwise-model".into()).spawn(move || worker(worker_engine, job_rx, results)).ok();
    std::thread::Builder::new()
        .name("tabwise-controller".into())
        .spawn(move || {
            field::com();
            Controller {
                engine,
                jobs: job_tx,
                shown: None,
                generation: 0,
                due: None,
                continuing: false,
                retries: 0,
                last_before: None,
                key_before: None,
                in_flight: None,
                pending: None,
            }
            .run(events)
        })
        .ok();
}

/// How the field relates to the suggestion on screen.
enum Fit {
    /// Exactly where the suggestion starts.
    Same,
    /// The user typed what the suggestion says; it is shorter now.
    TypedAlong,
    /// The app has not shown the newest characters yet.
    Behind,
    No,
}

/// The same text apart from whitespace.
fn same_but_spaces(a: &str, b: &str) -> bool {
    a.chars().filter(|c| !c.is_whitespace()).eq(b.chars().filter(|c| !c.is_whitespace()))
}

/// Where two texts part, for the log, without the text itself: the position and what kind of character is there.
fn difference(a: &str, b: &str) -> String {
    let kind = |c: Option<char>| match c {
        None => "end".to_string(),
        Some(c) if c.is_alphanumeric() => "letter".to_string(),
        Some(' ') => "space".to_string(),
        Some('\n') => "newline".to_string(),
        Some(c) if c.is_ascii_punctuation() => "punctuation".to_string(),
        Some(c) => format!("U+{:04X}", c as u32),
    };
    let at = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
    format!("{at}: {} vs {}", kind(a.chars().nth(at)), kind(b.chars().nth(at)))
}

/// The last `n` characters of `text`.
fn tail(text: &str, n: usize) -> &str {
    match text.char_indices().rev().nth(n.saturating_sub(1)) {
        Some((i, _)) if n > 0 => &text[i..],
        _ => text,
    }
}

/// Characters right before the cursor that decide whether a suggestion still fits. Only these: in apps such as
/// T3 Code, Slack or a browser, what UI Automation reads before the cursor reaches far into the rest of the page
/// (a chat above the input), which changes all the time without the user typing.
const ANCHOR: usize = 160;
/// At most this much typed (or not yet shown by the app) between two reads.
const STEP: usize = 48;

/// The part of the current line right before the cursor (at most `ANCHOR` characters): text on the lines above may
/// belong to the page around the input, which changes on its own. On an empty line it is the line break itself: an
/// empty anchor would fit any text, and the suggestion would stay on screen whatever is typed.
fn anchor(before: &str) -> &str {
    let recent = tail(before, ANCHOR);
    match recent.rfind('\n') {
        Some(i) if i + 1 == recent.len() => &recent[i..],
        Some(i) => &recent[i + 1..],
        None => recent,
    }
}

fn fit(shown: &mut Shown, before: &str) -> Fit {
    let anchor = anchor(&shown.before);
    if before.ends_with(anchor) {
        return Fit::Same;
    }
    // The app does not show the newest characters yet: what it shows ends a little before the suggestion's start.
    let now = self::anchor(before);
    if let Some(at) = shown.before.rfind(now) {
        let missing = &shown.before[at + now.len()..];
        if !missing.is_empty() && missing.chars().count() <= STEP && !now.is_empty() {
            return Fit::Behind;
        }
    }
    // Typed on after the suggestion's start: if it is how the suggestion goes on, it stays.
    if let Some(at) = before.rfind(anchor) {
        let typed = &before[at + anchor.len()..];
        if !typed.is_empty() && typed.chars().count() <= STEP && shown.suggestion.consume(typed) && !shown.suggestion.is_empty() {
            shown.before = before.to_string();
            return Fit::TypedAlong;
        }
    }
    Fit::No
}

/// An answer that comes in while the field still has to be read again, moved on to the text known by now (`last`: with
/// the words just accepted). Without this, an app that lags behind made an accepted word show, and type, twice.
fn carried(mut answer: Shown, last: Option<&str>) -> Option<Shown> {
    match last {
        Some(text) => matches!(fit(&mut answer, text), Fit::Same | Fit::TypedAlong).then_some(answer),
        None => Some(answer),
    }
}

struct Controller {
    engine: Engine,
    jobs: Sender<Job>,
    shown: Option<Shown>,
    generation: u64,
    /// When to read the field.
    due: Option<Instant>,
    continuing: bool,
    /// Reads again while the app has not caught up with a key yet.
    retries: u8,
    /// The text before the cursor at the last read, and at the last key.
    last_before: Option<String>,
    key_before: Option<String>,
    /// The text the running request goes on from, and a newer read waiting for its answer: typing on while the model
    /// writes does not throw its answer away; it is shown if the typed letters fit it.
    in_flight: Option<String>,
    pending: Option<Arc<Read>>,
}

impl Controller {
    fn delay(&self) -> Duration {
        Duration::from_millis(self.engine.config().delay_ms)
    }

    fn hide(&mut self) {
        hook::arm(false);
        overlay::show(None);
    }

    fn clear(&mut self) {
        self.shown = None;
        self.in_flight = None;
        self.pending = None;
        self.hide();
        self.engine.cancel();
        self.generation += 1;
    }

    fn read_soon(&mut self, after: Duration) {
        self.due = Some(Instant::now() + after);
    }

    fn run(mut self, events: Receiver<Event>) {
        let mut last_refresh = Instant::now();
        loop {
            let timeout = match self.due {
                Some(due) => due.saturating_duration_since(Instant::now()),
                None => Duration::from_millis(1000),
            };
            match events.recv_timeout(timeout) {
                Ok(Event::Key) => {
                    self.continuing = false;
                    self.retries = 0;
                    self.key_before = self.last_before.clone();
                    // The running request goes on: its answer may still fit what is typed now (see `pending`).
                    self.read_soon(self.delay());
                }
                Ok(Event::Shortcut) | Ok(Event::Click) | Ok(Event::Escape) => {
                    self.due = None;
                    self.last_before = None;
                    self.clear();
                }
                Ok(Event::AcceptWord) => self.accept(false),
                Ok(Event::AcceptAll) => self.accept(true),
                Ok(Event::Partial { generation, read, text }) => {
                    // Shown as it grows, unless a key or a newer read is waiting (the final answer handles those).
                    if generation == self.generation && self.due.is_none() && self.pending.is_none() {
                        let before = read.field.before.clone();
                        self.offer(Shown { suggestion: CompletionSuggestion::new(text), before, read });
                    }
                }
                Ok(Event::Result { generation, read, text }) => {
                    if generation != self.generation {
                        continue;
                    }
                    self.in_flight = None;
                    let waiting = self.pending.take();
                    log!(
                        "result for {}: {} chars{}",
                        read.field.app,
                        text.as_deref().map(str::len).unwrap_or(0),
                        if waiting.is_some() { " (typed on meanwhile)" } else { "" }
                    );
                    let Some(text) = text else {
                        if let Some(newer) = waiting {
                            self.request_if_wanted(newer);
                        }
                        continue;
                    };
                    let before = read.field.before.clone();
                    let mut shown = Shown { suggestion: CompletionSuggestion::new(text), before, read };
                    if self.due.is_some() {
                        // Another key is being read: `on_read` checks whether this answer still fits.
                        if let Some(shown) = carried(shown, self.last_before.as_deref()) {
                            self.shown = Some(shown);
                        }
                        continue;
                    }
                    let at = match waiting {
                        None => None,
                        Some(newer) => match fit(&mut shown, &newer.field.before) {
                            Fit::Same | Fit::TypedAlong => Some(newer),
                            _ => {
                                self.request_if_wanted(newer);
                                continue;
                            }
                        },
                    };
                    if let Some(newer) = at {
                        shown.read = newer;
                    }
                    self.offer(shown);
                }
                Ok(Event::Settings) => {
                    let config = self.engine.config();
                    hook::set_keys(&config.accept_word, &config.accept_all);
                    if !config.enabled {
                        self.clear();
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    // Another window came to the front without a key or click: the ghost does not belong there.
                    if self.due.is_none() && self.shown.as_ref().is_some_and(|s| s.read.window != field::foreground()) {
                        self.last_before = None;
                        self.clear();
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
            }
            if self.due.is_some_and(|d| Instant::now() >= d) {
                self.due = None;
                self.on_read();
            }
            if last_refresh.elapsed() > Duration::from_secs(2) {
                last_refresh = Instant::now();
                if self.engine.refresh_config() {
                    let after = self.engine.config();
                    hook::set_keys(&after.accept_word, &after.accept_all);
                    if !after.enabled {
                        self.clear();
                    }
                }
            }
        }
    }

    fn on_read(&mut self) {
        let config = self.engine.config();
        let read = match field::read(&config) {
            Ok(read) => Arc::new(read),
            Err(skip) => {
                if tabwise_engine::log::debug_enabled() {
                    log!("read: skipped ({skip:?})");
                }
                self.shown = None;
                self.last_before = None;
                self.hide();
                return;
            }
        };
        // Chromium, Electron and Office update what UI Automation sees a little after the key: still the text from
        // before the key means the app has not caught up yet, so look again shortly.
        if self.retries < 3 && self.key_before.as_deref() == Some(read.field.before.as_str()) {
            self.retries += 1;
            self.read_soon(Duration::from_millis(20));
            return;
        }
        self.last_before = Some(read.field.before.clone());
        if let Some(mut shown) = self.shown.take() {
            match fit(&mut shown, &read.field.before) {
                Fit::Behind if self.retries < 4 => {
                    self.retries += 1;
                    self.shown = Some(shown);
                    self.read_soon(Duration::from_millis(25));
                    return;
                }
                Fit::Same | Fit::TypedAlong => {
                    if let Some(g) = ghost(&shown, &read) {
                        overlay::show(Some(g));
                        hook::arm(true);
                        shown.read = read;
                        self.shown = Some(shown);
                        return;
                    }
                }
                _ => {}
            }
        }
        self.hide();
        // A request for a little less text is still running: wait for it, its answer may fit what was typed since.
        if let Some(flight) = &self.in_flight {
            let before = &read.field.before;
            if before.starts_with(flight.as_str()) && before.len() - flight.len() <= 12 {
                self.pending = Some(read);
                return;
            }
        }
        self.request_if_wanted(read);
    }

    /// Shows a (partial or final) suggestion. When part of the one on screen was taken or typed meanwhile, the new
    /// one is fitted to where the cursor is now; one that no longer fits leaves the screen as it is.
    fn offer(&mut self, mut next: Shown) {
        // Clicks are only heard while a suggestion is on screen, so the user may be in another window by now.
        if next.read.window != field::foreground() {
            self.last_before = None;
            self.clear();
            return;
        }
        if let Some(current) = self.shown.as_ref() {
            let current_read = current.read.clone();
            if current.before != next.before {
                let current_before = current.before.clone();
                match fit(&mut next, &current_before) {
                    Fit::Same | Fit::TypedAlong => next.read = current_read,
                    _ => return,
                }
            } else {
                next.read = current_read;
            }
        }
        if let Some(g) = ghost(&next, &next.read) {
            overlay::show(Some(g));
            hook::arm(true);
            self.shown = Some(next);
        }
    }

    fn request_if_wanted(&mut self, read: Arc<Read>) {
        if self.engine.wants(&read.field) && read.caret.is_some() {
            self.request(read);
        }
    }

    fn request(&mut self, read: Arc<Read>) {
        self.engine.cancel();
        self.generation += 1;
        self.in_flight = Some(read.field.before.clone());
        self.pending = None;
        let _ = self.jobs.send(Job { generation: self.generation, read, continuing: self.continuing });
    }

    /// The accept key could not be used: give it to the app after all.
    fn pass_key_on(&mut self, all: bool) {
        let config = self.engine.config();
        let chord = hook::parse_chord(if all { &config.accept_all } else { &config.accept_word });
        // Shift and the other modifiers are still held by the user; only the key itself is sent again.
        let _ = field::send_key((chord & 0xFFFF) as u16);
        self.clear();
        self.read_soon(Duration::from_millis(40));
    }

    fn accept(&mut self, all: bool) {
        let Some(mut shown) = self.shown.take() else {
            self.pass_key_on(all);
            return;
        };
        // Check the field first (lightweight before-only read: skips bounds/after/caret/font IPCs on the Tab latency path).
        let config = self.engine.config();
        let read = match field::read_before_only(&config) {
            Ok(read) => read,
            // A password field, another app or nothing to type in has the focus now.
            Err(skip) => {
                log!("accept: the field cannot be read ({skip:?}), the key goes to the app");
                self.pass_key_on(all);
                return;
            }
        };
        match fit(&mut shown, &read.field.before) {
            Fit::Same | Fit::TypedAlong | Fit::Behind => {}
            Fit::No if read.field.app == shown.read.field.app && same_but_spaces(&read.field.before, &shown.before) => {}
            Fit::No => {
                log!(
                    "accept: the field changed ({} → {} chars, differs at {}), the key goes to the app",
                    shown.before.chars().count(),
                    read.field.before.chars().count(),
                    difference(&shown.before, &read.field.before)
                );
                self.pass_key_on(all);
                return;
            }
        }
        // A word first, the punctuation stuck to it with the next press: a wrong period is not typed with the word.
        let options = AcceptOptions { trailing_space: false, attached_punctuation: false };
        let chunk = if all { shown.suggestion.accept_all() } else { shown.suggestion.accept_next_chunk(options) };
        if chunk.is_empty() {
            self.pass_key_on(all);
            return;
        }
        if let Err(e) = field::type_text(&chunk) {
            log!("{e}");
            self.hide();
            return;
        }
        shown.before.push_str(&chunk);
        self.last_before = Some(shown.before.clone());
        self.key_before = None;
        self.retries = 0;
        if shown.suggestion.is_empty() {
            // Taken whole: the next words come as soon as the app shows these.
            self.continuing = true;
            self.hide();
            self.read_soon(Duration::from_millis(30));
            return;
        }
        // Move the ghost along right away; the field is read again to place it exactly.
        if let Some(mut caret) = shown.read.caret {
            caret.x += overlay::text_width(&chunk, shown.read.font.as_ref(), caret.height);
            let mut read = (*shown.read).clone();
            read.caret = Some(caret);
            if let Some(g) = ghost(&shown, &read) {
                overlay::show(Some(g));
            }
            shown.read = Arc::new(read);
        }
        hook::arm(true);
        self.shown = Some(shown);
        self.read_soon(Duration::from_millis(40));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(before: &str, text: &str) -> Shown {
        Shown { suggestion: CompletionSuggestion::new(text), before: before.into(), read: Arc::new(Read::default()) }
    }

    #[test]
    fn fits() {
        let mut s = shown("Hallo Piet, ik", " kom morgen");
        assert!(matches!(fit(&mut s, "Hallo Piet, ik"), Fit::Same));
        assert!(matches!(fit(&mut s, "Hallo Piet, i"), Fit::Behind));
        assert!(matches!(fit(&mut s, "Hallo Piet, ik k"), Fit::TypedAlong));
        assert_eq!(s.suggestion.remaining(), "om morgen");
        assert_eq!(s.before, "Hallo Piet, ik k");
        assert!(matches!(fit(&mut s, "Hallo Piet, ik kx"), Fit::No));
        assert!(matches!(fit(&mut s, "Iets anders"), Fit::No));
        // The page far above the input changed (a chat updating): the suggestion still fits.
        let chat = "x".repeat(500);
        let mut s = shown(&format!("{chat} Waiting 1s\n\ndit is een test of het"), " goed werkt");
        assert!(matches!(fit(&mut s, &format!("{chat} Waiting 2s\n\ndit is een test of het")), Fit::Same));
        assert!(matches!(fit(&mut s, &format!("{chat} Waiting 3s\n\ndit is een test of het go")), Fit::TypedAlong));
        assert_eq!(s.suggestion.remaining(), "ed werkt");
        assert!(same_but_spaces("het goed ", "het goed"));
        assert!(!same_but_spaces("het goed", "het goedx"));
        assert_eq!(difference("het goed ", "het goed"), "8: space vs end");
        assert_eq!(field::normalize("goed\u{a0}\u{200b}\r\nx"), "goed \nx");
    }

    #[test]
    fn fits_on_an_empty_line() {
        let mut s = shown("Ha Piet,\n\n", "Bedankt voor");
        assert!(matches!(fit(&mut s, "Ha Piet,\n\n"), Fit::Same));
        assert!(matches!(fit(&mut s, "Ha Piet,\n\nI"), Fit::No));
        // Something is selected: nothing before the cursor is read.
        assert!(matches!(fit(&mut s, ""), Fit::No));
        assert!(matches!(fit(&mut s, "Ha Piet,\n\nBe"), Fit::TypedAlong));
        assert_eq!(s.suggestion.remaining(), "dankt voor");
        assert!(matches!(fit(&mut s, "Ha Piet,\n\n"), Fit::Behind));
    }

    #[test]
    fn a_late_answer_does_not_repeat_accepted_words() {
        // " kom" was accepted from the partial answer; then the whole answer comes in.
        let mut s = carried(shown("Hallo Piet, ik", " kom morgen langs"), Some("Hallo Piet, ik kom")).unwrap();
        assert_eq!(s.suggestion.remaining(), " morgen langs");
        // The app still shows the text from before the accept.
        assert!(matches!(fit(&mut s, "Hallo Piet, ik"), Fit::Behind));
        // All of it was accepted already, or something else was typed.
        assert!(carried(shown("Hallo Piet, ik", " kom"), Some("Hallo Piet, ik kom")).is_none());
        assert!(carried(shown("Hallo Piet, ik", " kom"), Some("Hallo Piet, ik ben")).is_none());
    }
}
