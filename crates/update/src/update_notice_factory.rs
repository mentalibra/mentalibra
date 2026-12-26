//! Writes the notification that asks to install an update.

use mentalibra_core::reminder::{NotificationChannel, NotificationContent};

/// There is one at most.
const TAG: &str = "update";

#[derive(Debug)]
struct Texts {
    channel_name: &'static str,
    title: &'static str,
    line: &'static str,
}

const ENGLISH: Texts = Texts {
    channel_name: "Updates",
    title: "Mentalibra has an update",
    line: "Open the app to install it.",
};

const GERMAN: Texts = Texts {
    channel_name: "Aktualisierungen",
    title: "Neue Version von Mentalibra",
    line: "Öffne die App, um sie zu installieren.",
};

#[derive(Debug)]
pub struct UpdateNoticeFactory;

impl UpdateNoticeFactory {
    /// `language` is the one of the system, for example `de-DE`. English
    /// unless there is a translation.
    pub fn create(language: &str) -> NotificationContent {
        let texts = match language.split(['-', '_']).next() {
            Some("de") => GERMAN,
            _ => ENGLISH,
        };
        NotificationContent {
            tag: TAG.into(),
            channel: NotificationChannel::Updates,
            channel_name: texts.channel_name,
            lock_screen_text: texts.title,
            title: texts.title.into(),
            lines: vec![texts.line.into()],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speaks_the_language_of_the_system() {
        for language in ["de", "de-DE", "de_AT"] {
            let notice = UpdateNoticeFactory::create(language);
            assert_eq!(notice.title, "Neue Version von Mentalibra");
            assert_eq!(notice.channel_name, "Aktualisierungen");
        }
        for language in ["en-GB", "fr", "", "deu"] {
            let notice = UpdateNoticeFactory::create(language);
            assert_eq!(notice.title, "Mentalibra has an update");
        }
    }

    #[test]
    fn has_its_own_channel_and_replaces_itself() {
        let notice = UpdateNoticeFactory::create("en");
        assert_eq!(notice.channel, NotificationChannel::Updates);
        assert_eq!(notice.tag, "update");
        assert_eq!(notice.lines, ["Open the app to install it."]);
    }
}
