//! Writes the notifications about updates.

use mentalibra_core::reminder::{NotificationChannel, NotificationContent};

use crate::update::UpdateNews;

/// There is one at most.
const TAG: &str = "update";

#[derive(Debug)]
struct Texts {
    channel_name: &'static str,
    title: &'static str,
    waiting: &'static str,
    ready_for_next_start: &'static str,
    installed_title: &'static str,
    installed: &'static str,
}

const ENGLISH: Texts = Texts {
    channel_name: "Updates",
    title: "Mentalibra has an update",
    waiting: "Open the app to install it.",
    ready_for_next_start: "It is installed the next time you start the app.",
    installed_title: "Mentalibra was updated",
    installed: "The new version is ready to use.",
};

const GERMAN: Texts = Texts {
    channel_name: "Aktualisierungen",
    title: "Neue Version von Mentalibra",
    waiting: "Öffne die App, um sie zu installieren.",
    ready_for_next_start: "Sie wird beim nächsten Start der App installiert.",
    installed_title: "Mentalibra wurde aktualisiert",
    installed: "Die neue Version ist einsatzbereit.",
};

#[derive(Debug)]
pub struct UpdateNoticeFactory;

impl UpdateNoticeFactory {
    /// `language` is the one of the system, for example `de-DE`. English
    /// unless there is a translation.
    pub fn create(news: UpdateNews, language: &str) -> NotificationContent {
        let texts = match language.split(['-', '_']).next() {
            Some("de") => GERMAN,
            _ => ENGLISH,
        };
        let (title, line) = match news {
            UpdateNews::Waiting => (texts.title, texts.waiting),
            UpdateNews::ReadyForNextStart => (texts.title, texts.ready_for_next_start),
            UpdateNews::Installed => (texts.installed_title, texts.installed),
        };
        NotificationContent {
            tag: TAG.into(),
            channel: NotificationChannel::Updates,
            channel_name: texts.channel_name,
            lock_screen_text: title,
            title: title.into(),
            lines: vec![line.into()],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speaks_the_language_of_the_system() {
        for language in ["de", "de-DE", "de_AT"] {
            let notice = UpdateNoticeFactory::create(UpdateNews::Waiting, language);
            assert_eq!(notice.title, "Neue Version von Mentalibra");
            assert_eq!(notice.channel_name, "Aktualisierungen");
        }
        for language in ["en-GB", "fr", "", "deu"] {
            let notice = UpdateNoticeFactory::create(UpdateNews::Waiting, language);
            assert_eq!(notice.title, "Mentalibra has an update");
        }
    }

    #[test]
    fn says_what_happens_next() {
        let create = |news, language| {
            let notice = UpdateNoticeFactory::create(news, language);
            assert_eq!(notice.lock_screen_text, notice.title);
            (notice.title, notice.lines.concat())
        };
        let next_start = UpdateNews::ReadyForNextStart;
        assert_eq!(
            create(next_start, "de").1,
            "Sie wird beim nächsten Start der App installiert."
        );
        assert_eq!(create(next_start, "en").0, "Mentalibra has an update");
        let installed = create(UpdateNews::Installed, "de");
        assert_eq!(installed.0, "Mentalibra wurde aktualisiert");
        assert_eq!(installed.1, "Die neue Version ist einsatzbereit.");
    }

    #[test]
    fn has_its_own_channel_and_replaces_itself() {
        let notice = UpdateNoticeFactory::create(UpdateNews::Waiting, "en");
        assert_eq!(notice.channel, NotificationChannel::Updates);
        assert_eq!(notice.tag, "update");
        assert_eq!(notice.lines, ["Open the app to install it."]);
    }
}
