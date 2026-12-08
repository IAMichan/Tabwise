//! The language of texts written on the Rust side (status lines, the tray menu, errors), the same five as the
//! interface: English, Dutch, German, French and Spanish (Nook's `i18n`, with only this app's texts).
//!
//! Write each visible string as `tr("Nederlands", "English")`; with values, `trf` and `{name}` placeholders. German,
//! French and Spanish come from [`CATALOG`], keyed by the English text; a test fails when a text in the sources has no
//! entry. The language follows the settings (`set_language`), so no caller passes it.

use std::fmt::Display;
use std::sync::atomic::{AtomicU8, Ordering};

pub const CODES: [&str; 5] = ["en", "nl", "de", "fr", "es"];
static LANGUAGE: AtomicU8 = AtomicU8::new(0);

/// Sets the language for everything written from now on. Unknown codes mean English.
pub fn set_language(code: &str) {
    let index = CODES.iter().position(|c| *c == code).unwrap_or(0);
    LANGUAGE.store(index as u8, Ordering::Relaxed);
}

/// The current language code.
pub fn language() -> &'static str {
    CODES[LANGUAGE.load(Ordering::Relaxed) as usize % CODES.len()]
}

/// One row: English, German, French, Spanish.
pub type Row = (&'static str, &'static str, &'static str, &'static str);

pub const CATALOG: &[Row] = &[
    ("{name} is not running.", "{name} läuft nicht.", "{name} ne fonctionne pas.", "{name} no se está ejecutando."),
    (
        "{name} returned status {status}.",
        "{name} hat Status {status} zurückgegeben.",
        "{name} a renvoyé le statut {status}.",
        "{name} devolvió el estado {status}.",
    ),
    ("unknown error", "unbekannter Fehler", "erreur inconnue", "error desconocido"),
    (
        "{name} has no model yet. Download one in {name}, for example Qwen 3 (4B).",
        "{name} hat noch kein Modell. Lade eines in {name} herunter, zum Beispiel Qwen 3 (4B).",
        "{name} n'a pas encore de modèle. Téléchargez-en un dans {name}, par exemple Qwen 3 (4B).",
        "{name} aún no tiene ningún modelo. Descarga uno en {name}, por ejemplo Qwen 3 (4B).",
    ),
    (
        "Windows did not let Nook Autocomplete type (an app with more rights has the focus).",
        "Windows hat Nook Autocomplete nicht tippen lassen (eine App mit mehr Rechten hat den Fokus).",
        "Windows n'a pas laissé Nook Autocomplete taper (une app avec plus de droits a le focus).",
        "Windows no dejó escribir a Nook Autocomplete (una app con más permisos tiene el foco).",
    ),
    (
        "Windows did not let Nook Autocomplete follow the keys: {error}",
        "Windows hat Nook Autocomplete die Tasten nicht verfolgen lassen: {error}",
        "Windows n'a pas laissé Nook Autocomplete suivre les touches : {error}",
        "Windows no dejó que Nook Autocomplete siguiera las teclas: {error}",
    ),
    (
        "{name} is not running. Start it, or choose another server in Settings.",
        "{name} läuft nicht. Starte es oder wähle in den Einstellungen einen anderen Server.",
        "{name} ne fonctionne pas. Lancez-le ou choisissez un autre serveur dans les Réglages.",
        "{name} no se está ejecutando. Inícialo o elige otro servidor en Ajustes.",
    ),
    (
        "Neither Ollama nor LM Studio is running. Start one of them with a model.",
        "Weder Ollama noch LM Studio läuft. Starte eines davon mit einem Modell.",
        "Ni Ollama ni LM Studio ne fonctionnent. Lancez l'un des deux avec un modèle.",
        "Ni Ollama ni LM Studio se están ejecutando. Inicia uno de ellos con un modelo.",
    ),
    (
        "Replacing text is not possible on this platform.",
        "Text ersetzen ist auf dieser Plattform nicht möglich.",
        "Remplacer du texte n'est pas possible sur cette plateforme.",
        "Reemplazar texto no es posible en esta plataforma.",
    ),
    (
        "Autocomplete in every app only works on Windows.",
        "Autovervollständigung in jeder App funktioniert nur unter Windows.",
        "La saisie prédictive dans toutes les apps ne fonctionne que sous Windows.",
        "El autocompletado en cualquier app solo funciona en Windows.",
    ),
    ("Turn On Autocomplete", "Autovervollständigung einschalten", "Activer la saisie prédictive", "Activar el autocompletado"),
    ("Turn Off Autocomplete", "Autovervollständigung ausschalten", "Désactiver la saisie prédictive", "Desactivar el autocompletado"),
    ("Pause for an Hour", "Eine Stunde pausieren", "Mettre en pause une heure", "Pausar una hora"),
    ("Resume", "Fortsetzen", "Reprendre", "Reanudar"),
    ("Settings…", "Einstellungen …", "Réglages…", "Ajustes…"),
    ("Quit Nook Autocomplete", "Nook Autocomplete beenden", "Quitter Nook Autocomplete", "Salir de Nook Autocomplete"),
    ("Nook Autocomplete Settings", "Einstellungen für Nook Autocomplete", "Réglages de Nook Autocomplete", "Ajustes de Nook Autocomplete"),
    (
        "Nook Autocomplete · {n} words today",
        "Nook Autocomplete · {n} Wörter heute",
        "Nook Autocomplete · {n} mots aujourd'hui",
        "Nook Autocomplete · {n} palabras hoy",
    ),
    ("Nook Autocomplete · paused", "Nook Autocomplete · pausiert", "Nook Autocomplete · en pause", "Nook Autocomplete · en pausa"),
    ("Nook Autocomplete · off", "Nook Autocomplete · aus", "Nook Autocomplete · désactivé", "Nook Autocomplete · desactivado"),
];

/// The text for `code` from its Dutch and English source; German, French and Spanish from the catalog, else English.
pub fn translate(code: &str, nl: &'static str, en: &'static str) -> &'static str {
    match code {
        "nl" => nl,
        "de" | "fr" | "es" => match CATALOG.iter().find(|row| row.0 == en) {
            Some(&(_, de, fr, es)) => match code {
                "de" => de,
                "fr" => fr,
                _ => es,
            },
            None => en,
        },
        _ => en,
    }
}

/// A fixed text in the current language.
pub fn tr(nl: &'static str, en: &'static str) -> &'static str {
    translate(language(), nl, en)
}

/// A text with `{name}` placeholders in the current language.
pub fn trf(nl: &'static str, en: &'static str, vars: &[(&str, &dyn Display)]) -> String {
    fill(tr(nl, en), vars)
}

/// Fills `{name}` placeholders; unknown names stay as they are.
pub fn fill(text: &str, vars: &[(&str, &dyn Display)]) -> String {
    let mut out = text.to_string();
    for (name, value) in vars {
        out = out.replace(&format!("{{{name}}}"), &value.to_string());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn placeholders(text: &str) -> BTreeSet<String> {
        regex::Regex::new(r"\{(\w+)\}").unwrap().captures_iter(text).map(|c| c[1].to_string()).collect()
    }

    #[test]
    fn rows_keep_their_placeholders() {
        for (en, de, fr, es) in CATALOG {
            for other in [de, fr, es] {
                assert_eq!(placeholders(en), placeholders(other), "{en} / {other}");
                assert!(!other.trim().is_empty());
            }
        }
    }

    #[test]
    fn every_text_in_the_sources_has_a_row() {
        // `tr("…", "…")` and `trf("…", "…", …)` in this crate and the app, English second.
        let call = regex::Regex::new(r#"\btrf?\(\s*"((?:[^"\\]|\\.)*)",\s*"((?:[^"\\]|\\.)*)""#).unwrap();
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
        let mut missing = Vec::new();
        let mut stack = vec![root.join("core/src"), root.join("src-tauri/src")];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    let text: String = std::fs::read_to_string(&path)
                        .unwrap_or_default()
                        .lines()
                        .filter(|l| !l.trim_start().starts_with("//"))
                        .collect::<Vec<_>>()
                        .join("\n");
                    for caps in call.captures_iter(&text) {
                        let en = caps[2].replace("\\\"", "\"");
                        if !CATALOG.iter().any(|row| row.0 == en) {
                            missing.push(format!("{}: {en}", path.display()));
                        }
                    }
                }
            }
        }
        assert!(missing.is_empty(), "no translations for:\n{}", missing.join("\n"));
    }

    #[test]
    fn translates_and_fills() {
        assert_eq!(translate("de", "Hervat", "Resume"), "Fortsetzen");
        assert_eq!(translate("nl", "Hervat", "Resume"), "Hervat");
        assert_eq!(translate("fr", "x", "not in the catalog"), "not in the catalog");
        assert_eq!(fill("{name} is not running.", &[("name", &"Ollama")]), "Ollama is not running.");
    }
}
