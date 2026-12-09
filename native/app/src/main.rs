//! Tabwise: suggestions as you type, in any app.
//!
//! - Windows: a tray app with a keyboard hook, UI Automation and a ghost-text window of its own (`windows/`).
//! - Linux: a small daemon (`tabwise daemon`) that the fcitx5 addon asks for suggestions over a Unix socket (`linux/`).
//!
//! `tabwise bench` measures how fast suggestions come on this computer.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

use std::time::Instant;

use tabwise_engine::{log, Engine, Field, Status};

fn wait_ready(engine: &Engine) {
    while !engine.ready() {
        if let Status::Error(e) = engine.status() {
            eprintln!("{e}");
            std::process::exit(1);
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
}

fn bench(engine: &Engine) {
    wait_ready(engine);
    println!("{}", engine.status().text());
    let cases = [
        (
            "RE: Offerte - Outlook",
            "Ha Pieter,\n\nBedankt voor je snelle reactie op de offerte. Ik heb de punten met het team besproken en we kunnen de planning",
            " voor de volgende week",
        ),
        ("Tabwise - T3 Code", "kun je de windows versie nog sneller maken en zorgen dat", " de suggesties beter worden"),
        ("WhatsApp", "Hoi! Zullen we morgen", " om half acht afspreken bij"),
        (
            "Re: meeting - Gmail",
            "Hi Tom,\n\nThanks for the update. I had a look at the proposal and I think we should",
            " move forward with the second",
        ),
    ];
    let mut times = Vec::new();
    for (title, base, typed) in cases {
        println!("── {title}");
        for (k, _) in typed.char_indices().chain([(typed.len(), ' ')]) {
            let field = Field { before: format!("{base}{}", &typed[..k]), app: "bench".into(), title: title.into(), ..Default::default() };
            let started = Instant::now();
            let suggestion = engine.suggest(&field, false);
            let ms = started.elapsed().as_secs_f64() * 1000.0;
            times.push(ms);
            println!("{:>6.0} ms  …{:<28} → {}", ms, &typed[..k], suggestion.unwrap_or_default());
        }
    }
    times.sort_by(|a, b| a.partial_cmp(b).unwrap());
    println!("median {:.0} ms, p90 {:.0} ms", times[times.len() / 2], times[times.len() * 9 / 10]);
}

fn main() {
    tabwise_engine::log::init();
    let command = std::env::args().nth(1).unwrap_or_default();
    log!("Tabwise {} starting ({command})", env!("CARGO_PKG_VERSION"));
    match command.as_str() {
        "bench" => {
            #[cfg(windows)]
            windows::attach_console();
            let engine = Engine::new();
            engine.start();
            bench(&engine);
        }
        #[cfg(windows)]
        "ghost-test" => windows::ghost_test(),
        "eval" => {
            #[cfg(windows)]
            windows::attach_console();
            let path = std::env::args().nth(2).unwrap_or_else(|| "eval/corpus.txt".into());
            let corpus = std::fs::read_to_string(&path).unwrap_or_else(|e| {
                eprintln!("{path}: {e}");
                std::process::exit(1)
            });
            let engine = Engine::new();
            engine.start();
            wait_ready(&engine);
            let report = tabwise_engine::eval::run(&engine, &corpus, std::env::var_os("TABWISE_EVAL_VERBOSE").is_some());
            println!("{} | {}", engine.status().text(), report.summary());
        }
        "config-path" => println!("{}", tabwise_engine::paths::config_file().display()),
        #[cfg(target_os = "linux")]
        "daemon" | "" => linux::daemon(),
        #[cfg(target_os = "linux")]
        "status" => linux::client(None),
        #[cfg(target_os = "linux")]
        "ask" => linux::client(Some(std::env::args().skip(2).collect::<Vec<_>>().join(" "))),
        #[cfg(windows)]
        _ => windows::run(),
        #[cfg(not(any(windows, target_os = "linux")))]
        _ => eprintln!("Tabwise runs on Windows and Linux."),
        #[cfg(target_os = "linux")]
        other => eprintln!("unknown command {other}; use: daemon | bench | config-path"),
    }
}
