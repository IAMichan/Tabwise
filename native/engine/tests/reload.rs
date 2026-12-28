//! A model chosen while another one is still loading. Alone in its file: it sets environment variables.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::time::{Duration, Instant};

use tabwise_engine::Engine;

#[test]
fn a_model_chosen_while_loading_is_loaded_next() {
    let home = std::env::temp_dir().join(format!("tabwise-reload-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    // Stands in for llama-server: writes down how it was started and gives up after a moment.
    let server = home.join("server.sh");
    let calls = home.join("calls");
    std::fs::write(&server, format!("#!/bin/sh\necho \"$*\" >> '{}'\nsleep 0.5\nexit 1\n", calls.display())).unwrap();
    std::fs::set_permissions(&server, std::fs::Permissions::from_mode(0o755)).unwrap();
    for name in ["first.gguf", "second.gguf"] {
        std::fs::write(home.join(name), "").unwrap();
    }
    std::fs::write(home.join("config.toml"), format!("gpu = \"cpu\"\nmodel = \"{}\"\n", home.join("first.gguf").display())).unwrap();
    std::env::set_var("TABWISE_HOME", &home);
    std::env::set_var("TABWISE_LLAMA_SERVER", &server);
    std::env::remove_var("TABWISE_MODEL");

    let started = |n: usize| {
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            let text = std::fs::read_to_string(&calls).unwrap_or_default();
            if text.lines().count() >= n || Instant::now() > until {
                return text;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    let engine = Engine::new();
    engine.start();
    assert!(started(1).contains("first.gguf"));
    engine.update_config(|c| c.model = home.join("second.gguf").display().to_string());
    let text = started(2);
    assert!(text.lines().nth(1).is_some_and(|l| l.contains("second.gguf")), "{text}");
    let _ = std::fs::remove_dir_all(&home);
}
