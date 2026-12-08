//! Content words of a text, for matching writing samples to what is being written about (from Nook's
//! `brain::memory::text`, `brain::text::fold` and `brain::research::stopwords`).

use std::collections::{BTreeSet, HashSet};
use std::sync::OnceLock;

/// Lowercase without accents, so "café" finds "cafe" and "Überweisung" "uberweisung".
pub fn fold(text: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    text.nfd().filter(|c| !unicode_normalization::char::is_combining_mark(*c)).collect::<String>().to_lowercase()
}

/// Words that are never a good search term: filler, question words, source names and dates (NL, EN, DE).
const STOPWORDS: &str = "de het een en of maar want dus dan als om te in op aan bij voor van met naar uit over onder tussen door tot sinds zonder tegen \
ik je jij u hij zij ze we wij jullie mij me mijn mijne jouw jou uw zijn haar hun hen ons onze die dat dit deze er hier daar \
wat wie waar wanneer waarom hoe welke welk hoeveel hoelang waarover waarin waarvan wat's \
is ben bent zijn was waren wordt worden werd geweest heb hebt heeft hebben had hadden kan kun kunt kunnen kon \
zal zul zult zullen zou zouden wil wilt willen wou moet moeten mag mogen doe doet doen deed gedaan ga gaat gaan ging \
staat staan stond stonden stuk zeg zegt zeggen zei vertel vertellen geef geven laat laten zien toon tonen weet weten \
zoek zoeken zocht vind vinden vond lees lezen las gelezen kijk kijken keek check checken schreef schrijf geschreven \
samenvatting samenvatten vat samen uitleg leg uit noem noemde noemen afgesproken besproken gezegd gevraagd \
niet geen nog al ook wel even eens graag alsjeblieft aub please iets niets alles allemaal veel weinig meer minder \
heel erg zo nu dan toen ooit altijd nooit soms vaak eigenlijk precies ongeveer gewoon echt alleen ander andere \
nook hoi hallo hey ok oke goed dank bedankt \
notitie notities note notes aantekening aantekeningen memo memos mail mails email emails e-mail mailtje inbox bericht berichten \
bestand bestanden document documenten file files pdf map mappen agenda kalender afspraak afspraken herinnering herinneringen \
taak taken todo github notion issue issues pr prs repo internet web online google browser tab tabs tabblad pagina site website \
scherm venster app apps klembord contact contacten bron bronnen \
chat chats chatje chatjes gesprek gesprekken appje appjes geappt appte imessage imessages sms sms'je sms'jes \
whatsapp whats-app slack teams discord telegram signal \
ongelezen gelezen beantwoord beantwoorden antwoord antwoorden reageren reactie \
open openstaan openstaand openstaande onbeantwoord onbeantwoorde wacht wachten wachtend wachtende status \
vandaag morgen gisteren overmorgen eergisteren straks vanavond vanochtend vanmiddag vannacht week weken maand maanden jaar \
maandag dinsdag woensdag donderdag vrijdag zaterdag zondag weekend ochtend middag avond nacht uur tijd keer \
laatste laatst nieuwste nieuw nieuwe recent recente vorige volgende eerste eerder later \
the a an and or but so then if to in on at by for of with from about into over under between through until since \
without against i you he she it we they me my mine your yours his her its our their them us this that these those there here \
what who where when why how which whose whom \
am is are was were be been being have has had do does did done can could will would shall should may might must \
get got go goes going went tell show give let see find found search look looking read check know say said says wrote write \
summary summarize summarise explain mention mentioned \
not no yet also just please something anything nothing everything all some any more less very really only other \
notes note memo mail mails email emails message messages file files document documents folder calendar event events reminder reminders \
task tasks todo issue issues repo internet web online browser tab tabs page site website screen window clipboard contact contacts source sources \
chat chats conversation conversations thread threads text texts texted whatsapp imessage sms slack teams discord telegram signal \
unread read replied reply answer open pending unanswered waiting awaiting outstanding \
today tomorrow yesterday tonight morning afternoon evening night week weeks month months year \
monday tuesday wednesday thursday friday saturday sunday weekend hour time last latest newest new recent previous next first earlier \
der die das ein eine einen einem einer und oder aber denn also dann wenn zu im am um bei für von mit nach aus über unter zwischen durch bis seit ohne gegen \
ich du er sie es wir ihr mich mir mein meine meinen dein deine sein seine ihre unser unsere dies diese dieser hier dort \
was wer wo wann warum wie welche welcher welches \
ist bin bist sind war waren wird werden wurde habe hast hat haben hatte kann kannst können konnte soll sollte will willst möchte muss müssen \
steht stehen stand sag sagt zeig zeige gib such suche suchen finde finden lies lesen schau schauen weiß wissen schrieb schreib \
zusammenfassung zusammenfassen erkläre erklär \
nicht kein keine noch schon auch bitte etwas nichts alles viel mehr weniger sehr nur andere \
notiz notizen dokument dokumente datei dateien ordner kalender termin termine erinnerung erinnerungen aufgabe aufgaben \
nachricht nachrichten bildschirm quelle quellen ungelesen gelesen beantwortet antwort offen offene unbeantwortet unbeantwortete \
heute morgen gestern woche monat jahr montag dienstag mittwoch donnerstag freitag samstag sonntag letzte neueste neu vorige nächste";

pub fn stopwords() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| STOPWORDS.split_whitespace().collect())
}

const FILLER: [&str; 46] = [
    "gebruiker",
    "gebruikers",
    "user",
    "users",
    "nutzer",
    "benutzer",
    "voorkeur",
    "voorkeuren",
    "prefers",
    "prefer",
    "bevorzugt",
    "likes",
    "houdt",
    "altijd",
    "always",
    "immer",
    "nooit",
    "never",
    "nie",
    "graag",
    "liever",
    "rather",
    "lieber",
    "wants",
    "want",
    "will",
    "zijn",
    "haar",
    "his",
    "her",
    "their",
    "the",
    "and",
    "for",
    "with",
    "that",
    "this",
    "about",
    "has",
    "have",
    "heeft",
    "hebben",
    "named",
    "called",
    "heet",
    "heten",
];
const FILLER_MORE: [&str; 5] = ["heißt", "voortaan", "nook", "onthoud", "remember"];

fn is_filler(word: &str) -> bool {
    FILLER.contains(&word) || FILLER_MORE.contains(&word) || word == "merk"
}

/// Content words, lowercase, without accents, lightly stemmed: "afspraken" and "afspraak" meet.
pub fn tokens(text: &str) -> BTreeSet<String> {
    let folded = fold(text);
    let mut result = BTreeSet::new();
    for word in folded.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()) {
        let number = word.chars().all(|c| c.is_numeric());
        let length = word.chars().count();
        if if number { length < 2 } else { length < 3 } {
            continue;
        }
        if stopwords().contains(word) || is_filler(word) {
            continue;
        }
        result.insert(stem(word));
    }
    result
}

/// A light stem for Dutch, English and German endings.
pub fn stem(word: &str) -> String {
    let length = word.chars().count();
    if length <= 5 {
        return word.into();
    }
    for suffix in ["ingen", "ing", "en", "es", "er", "s", "e"] {
        if word.ends_with(suffix) && length - suffix.chars().count() >= 4 {
            return word[..word.len() - suffix.len()].into();
        }
    }
    word.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_folded_stemmed_content_words() {
        let words = tokens("De vergaderingen met Café Rosé over het budget");
        assert!(words.contains("vergader"));
        assert!(words.contains("cafe"));
        assert!(words.contains("budget"));
        assert!(!words.contains("met"));
        assert_eq!(stem("meetings"), "meeting");
    }
}
