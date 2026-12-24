//! The texts, in the four languages of the menu.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    English,
    Deutsch,
    Nederlands,
    Francais,
}

impl Lang {
    pub const ALL: [Lang; 4] = [Lang::English, Lang::Deutsch, Lang::Nederlands, Lang::Francais];
    /// As written in the settings file.
    pub const fn code(self) -> &'static str {
        ["en", "de", "nl", "fr"][self as usize]
    }
    /// Its own name.
    pub const fn name(self) -> &'static str {
        ["English", "Deutsch", "Nederlands", "Français"][self as usize]
    }
    pub fn text(self) -> &'static Texts {
        &TEXTS[self as usize]
    }
}

pub struct Texts {
    pub photo: &'static str,
    pub settings: &'static str,
    pub print: &'static str,
    pub language: &'static str,
    pub saver: &'static str,
    pub auto_off: &'static str,
    pub volume: &'static str,
    pub defaults: &'static str,
    pub off: &'static str,
    pub on: &'static str,
    pub ok: &'static str,
    pub cancel: &'static str,
    pub minute: &'static str,
    pub starting: &'static str,
    pub saving: &'static str,
    pub printing: &'static str,
    pub saved: &'static str,
    pub no_card: &'static str,
    pub card_error: &'static str,
    pub card_full: &'static str,
    pub no_paper: &'static str,
    pub too_hot: &'static str,
    pub print_error: &'static str,
    pub camera_error: &'static str,
    pub print_on: &'static str,
    pub print_off: &'static str,
}

const TEXTS: [Texts; 4] = [
    Texts {
        photo: "Photo", settings: "Settings", print: "Print a photo", language: "Language", saver: "Screen saver",
        auto_off: "Auto power-off", volume: "Volume", defaults: "Default settings", off: "Off", on: "On", ok: "OK", cancel: "Cancel",
        minute: "min", starting: "Starting...", saving: "Saving...", printing: "Printing...", saved: "Saved", no_card: "No card",
        card_error: "Card error", card_full: "Card full", no_paper: "No paper", too_hot: "Printer too hot",
        print_error: "Printer error", camera_error: "Camera error", print_on: "Printing on", print_off: "Printing off",
    },
    Texts {
        photo: "Foto", settings: "Einstellungen", print: "Foto drucken", language: "Sprache", saver: "Bildschirmschoner",
        auto_off: "Auto-Abschaltung", volume: "Lautstärke", defaults: "Werkseinstellungen", off: "Aus", on: "Ein", ok: "OK",
        cancel: "Abbrechen", minute: "Min", starting: "Start...", saving: "Speichern...", printing: "Drucken...", saved: "Gespeichert",
        no_card: "Keine Karte", card_error: "Kartenfehler", card_full: "Karte voll", no_paper: "Kein Papier",
        too_hot: "Drucker zu heiß", print_error: "Druckerfehler", camera_error: "Kamerafehler", print_on: "Drucken ein",
        print_off: "Drucken aus",
    },
    Texts {
        photo: "Foto", settings: "Instellingen", print: "Foto afdrukken", language: "Taal", saver: "Schermbeveiliging",
        auto_off: "Automatisch uit", volume: "Volume", defaults: "Standaardinstellingen", off: "Uit", on: "Aan", ok: "OK",
        cancel: "Annuleren", minute: "min", starting: "Starten...", saving: "Opslaan...", printing: "Afdrukken...", saved: "Opgeslagen",
        no_card: "Geen kaart", card_error: "Kaartfout", card_full: "Kaart vol", no_paper: "Geen papier", too_hot: "Printer te heet",
        print_error: "Printerfout", camera_error: "Camerafout", print_on: "Afdrukken aan", print_off: "Afdrukken uit",
    },
    Texts {
        photo: "Photo", settings: "Réglages", print: "Imprimer la photo", language: "Langue", saver: "Écran de veille",
        auto_off: "Arrêt automatique", volume: "Volume", defaults: "Réglages d'origine", off: "Non", on: "Oui", ok: "OK",
        cancel: "Annuler", minute: "min", starting: "Démarrage...", saving: "Enregistrement...", printing: "Impression...",
        saved: "Enregistrée", no_card: "Pas de carte", card_error: "Erreur de carte", card_full: "Carte pleine",
        no_paper: "Plus de papier", too_hot: "Imprimante trop chaude", print_error: "Erreur d'impression",
        camera_error: "Erreur de caméra", print_on: "Impression activée", print_off: "Impression coupée",
    },
];
