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
    /// While a program that ends gives way to this one: at most 210 pixels.
    pub saving: &'static str,
    pub lost: &'static str,
    pub wait: &'static str,
    pub no_card: &'static str,
    pub card_error: &'static str,
    pub card_full: &'static str,
    pub no_paper: &'static str,
    pub too_hot: &'static str,
    pub print_error: &'static str,
    pub camera_error: &'static str,
    pub print_on: &'static str,
    pub print_off: &'static str,
    pub mode: &'static str,
    pub greys: &'static str,
    pub dots: &'static str,
    pub density: &'static str,
    pub high: &'static str,
    pub normal: &'static str,
    pub low: &'static str,
    pub stamp: &'static str,
    pub clock: &'static str,
    pub not_set: &'static str,
    pub battery_low: &'static str,
    pub usb_disk: &'static str,
    pub usb_wait: &'static str,
    pub usb_connected: &'static str,
    pub usb_eject: &'static str,
    pub usb_back: &'static str,
    pub stopped: &'static str,
    pub play: &'static str,
    pub no_files: &'static str,
    pub delete: &'static str,
    pub video: &'static str,
    pub looped: &'static str,
    pub format: &'static str,
    pub formatting: &'static str,
    pub formatted: &'static str,
    pub webcam: &'static str,
    pub computer: &'static str,
    pub apps: &'static str,
    /// The title of its page, which has more room than the menu.
    pub apps_title: &'static str,
    pub no_apps: &'static str,
    pub not_started: &'static str,
    pub film_empty: &'static str,
    pub film_bad: &'static str,
    pub hdr: &'static str,
    pub hdr_on: &'static str,
    pub hdr_off: &'static str,
    pub hold_still: &'static str,
    pub theme: &'static str,
    pub new_year: &'static str,
    /// The wish, before the year.
    pub happy: &'static str,
}

const TEXTS: [Texts; 4] = [
    Texts {
        photo: "Photo", settings: "Settings", print: "Print a photo", language: "Language", saver: "Screen saver",
        auto_off: "Auto power-off", volume: "Volume", defaults: "Default settings", off: "Off", on: "On", ok: "OK", cancel: "Cancel",
        minute: "min", starting: "Starting...", saving: "Saving...", lost: "lost", wait: "Please wait", no_card: "No card",
        card_error: "Card error", card_full: "Card full", no_paper: "No paper", too_hot: "Printer too hot",
        print_error: "Printer error", camera_error: "Camera error", print_on: "Printing on", print_off: "Printing off", mode: "Print mode", greys: "Greys", dots: "Dots",
        density: "Print density", high: "High", normal: "Normal", low: "Low", stamp: "Date on photos", clock: "Date and time",
        not_set: "not set", battery_low: "Battery too low",
        usb_disk: "USB disk", usb_wait: "Waiting for the computer", usb_connected: "The card is on the computer", usb_eject: "Eject it there,", usb_back: "then ↩",
        stopped: "Printing stopped",
        play: "Play back", no_files: "No files", delete: "Delete?", video: "Video", looped: "Loop recording", format: "Format card", formatting: "Formatting...", webcam: "Webcam", formatted: "Card formatted", computer: "Computer", apps: "Apps", apps_title: "Apps", no_apps: "No apps", not_started: "Cannot start it", film_empty: "Empty film", film_bad: "Film cannot be read",
        hdr: "HDR photos", hdr_on: "HDR on", hdr_off: "HDR off", hold_still: "Hold still", theme: "Theme", new_year: "New Year", happy: "Happy New Year",
    },
    Texts {
        photo: "Foto", settings: "Einstellungen", print: "Foto drucken", language: "Sprache", saver: "Bildschirmschoner",
        auto_off: "Auto-Abschaltung", volume: "Lautstärke", defaults: "Werkseinstellungen", off: "Aus", on: "Ein", ok: "OK",
        cancel: "Abbrechen", minute: "Min", starting: "Start...", saving: "Speichern...", lost: "verloren", wait: "Bitte warten",
        no_card: "Keine Karte", card_error: "Kartenfehler", card_full: "Karte voll", no_paper: "Kein Papier",
        too_hot: "Drucker zu heiß", print_error: "Druckerfehler", camera_error: "Kamerafehler", print_on: "Drucken ein",
        print_off: "Drucken aus", mode: "Druckart", greys: "Graustufen", dots: "Punkte", density: "Druckdichte", high: "Hoch",
        normal: "Normal", low: "Niedrig", stamp: "Datum auf Fotos", clock: "Datum und Uhrzeit", not_set: "nicht gestellt",
        battery_low: "Akku zu schwach",
        usb_disk: "USB-Laufwerk", usb_wait: "Warte auf den Computer", usb_connected: "Die Karte ist am Computer", usb_eject: "Dort auswerfen,", usb_back: "dann ↩",
        stopped: "Druck abgebrochen",
        play: "Ansehen", no_files: "Keine Dateien", delete: "Löschen?", video: "Video", looped: "Endlosaufnahme", format: "Karte formatieren", formatting: "Formatiere...", webcam: "Webcam", formatted: "Karte formatiert", computer: "Computer", apps: "Apps", apps_title: "Apps", no_apps: "Keine Apps", not_started: "Startet nicht", film_empty: "Leerer Film", film_bad: "Film nicht lesbar",
        hdr: "HDR-Fotos", hdr_on: "HDR ein", hdr_off: "HDR aus", hold_still: "Stillhalten", theme: "Thema", new_year: "Neujahr", happy: "Frohes neues Jahr",
    },
    Texts {
        photo: "Foto", settings: "Instellingen", print: "Foto afdrukken", language: "Taal", saver: "Schermbeveiliging",
        auto_off: "Automatisch uit", volume: "Volume", defaults: "Standaardinstellingen", off: "Uit", on: "Aan", ok: "OK",
        cancel: "Annuleren", minute: "min", starting: "Starten...", saving: "Opslaan...", lost: "kwijt", wait: "Even wachten",
        no_card: "Geen kaart", card_error: "Kaartfout", card_full: "Kaart vol", no_paper: "Geen papier", too_hot: "Printer te heet",
        print_error: "Printerfout", camera_error: "Camerafout", print_on: "Afdrukken aan", print_off: "Afdrukken uit",
        mode: "Afdrukmodus", greys: "Grijstinten", dots: "Punten", density: "Afdrukdichtheid", high: "Hoog", normal: "Normaal",
        low: "Laag", stamp: "Datum op foto's", clock: "Datum en tijd", not_set: "niet ingesteld", battery_low: "Batterij te zwak",
        usb_disk: "USB-schijf", usb_wait: "Wachten op de computer", usb_connected: "De kaart is op de computer", usb_eject: "Daar uitwerpen,", usb_back: "dan ↩",
        stopped: "Afdrukken gestopt",
        play: "Bekijken", no_files: "Geen bestanden", delete: "Wissen?", video: "Video", looped: "Lusopname", format: "Kaart formatteren", formatting: "Formatteren...", webcam: "Webcam", formatted: "Kaart geformatteerd", computer: "Computer", apps: "Apps", apps_title: "Apps", no_apps: "Geen apps", not_started: "Start niet", film_empty: "Lege film", film_bad: "Film onleesbaar",
        hdr: "HDR-foto's", hdr_on: "HDR aan", hdr_off: "HDR uit", hold_still: "Stilhouden", theme: "Thema", new_year: "Nieuwjaar", happy: "Gelukkig Nieuwjaar",
    },
    Texts {
        photo: "Photo", settings: "Réglages", print: "Imprimer la photo", language: "Langue", saver: "Écran de veille",
        auto_off: "Arrêt automatique", volume: "Volume", defaults: "Réglages d'origine", off: "Non", on: "Oui", ok: "OK",
        cancel: "Annuler", minute: "min", starting: "Démarrage...", saving: "Enregistrement...",
        lost: "perdue(s)", wait: "Patientez", no_card: "Pas de carte", card_error: "Erreur de carte", card_full: "Carte pleine",
        no_paper: "Plus de papier", too_hot: "Imprimante trop chaude", print_error: "Erreur d'impression",
        camera_error: "Erreur de caméra", print_on: "Impression activée", print_off: "Impression coupée",
        mode: "Mode d'impression", greys: "Gris", dots: "Points", density: "Densité", high: "Forte", normal: "Normale", low: "Faible",
        stamp: "Date sur les photos", clock: "Date et heure", not_set: "pas réglée", battery_low: "Batterie trop faible",
        usb_disk: "Disque USB", usb_wait: "En attente de l'ordinateur", usb_connected: "La carte est sur l'ordinateur", usb_eject: "Éjectez-la là-bas,", usb_back: "puis ↩",
        stopped: "Impression arrêtée",
        play: "Voir", no_files: "Pas de fichiers", delete: "Supprimer ?", video: "Vidéo", looped: "Vidéo en boucle", format: "Formater la carte", formatting: "Formatage...", webcam: "Webcam", formatted: "Carte formatée", computer: "Ordinateur", apps: "Apps", apps_title: "Applications", no_apps: "Aucune application", not_started: "Impossible de démarrer", film_empty: "Film vide", film_bad: "Film illisible",
        hdr: "Photos HDR", hdr_on: "HDR activé", hdr_off: "HDR coupé", hold_still: "Ne bougez plus", theme: "Thème", new_year: "Nouvel an", happy: "Bonne année",
    },
];
