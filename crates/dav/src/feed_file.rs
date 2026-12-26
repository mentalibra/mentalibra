//! The file behind the link of a feed.

use std::sync::Arc;

use mentalibra_core::{feed::FeedContent, server_problem::ServerProblem};

use crate::{
    i_calendar_codec::ICalendarCodec, i_calendar_events::ICalendarEvents,
    server_address_rules::ServerAddressRules, web_file_provider::WebFileProvider,
};

/// Loads the calendar others offer behind a link.
#[derive(Debug, Clone)]
pub struct FeedFile {
    files: Arc<dyn WebFileProvider>,
}

impl FeedFile {
    pub fn new(files: Arc<dyn WebFileProvider>) -> Self {
        Self { files }
    }

    /// Everything in the file. It is a problem if nothing of it is an event
    /// this app can read, although there are some.
    pub fn load(&self, address: &str) -> Result<FeedContent, ServerProblem> {
        let url = ServerAddressRules::check(address)?;
        let file = self.files.load(&url)?;
        let calendars = ICalendarCodec::decode(&file)?;
        let content = ICalendarEvents::list_all(&calendars);
        if content.events.is_empty() && content.unreadable_count > 0 {
            return Err(ServerProblem::Unreadable);
        }
        Ok(content)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::web_file_provider::test_data::MemoryFiles;

    fn load(
        address: &str,
        file: Result<&str, ServerProblem>,
    ) -> Result<FeedContent, ServerProblem> {
        let files = MemoryFiles::default();
        files.put("https://example.org/a.ics", file);
        FeedFile::new(Arc::new(files)).load(address)
    }

    fn calendar(events: &[&str]) -> String {
        let events: String = events
            .iter()
            .map(|event| format!("BEGIN:VEVENT\n{event}\nEND:VEVENT\n"))
            .collect();
        format!("BEGIN:VCALENDAR\n{events}END:VCALENDAR\n")
    }

    #[test]
    fn loads_what_a_link_leads_to() {
        let link = "webcal://example.org/a.ics";
        let good = "DTSTART;VALUE=DATE:20270105";
        let counts = |file: &str| {
            load(link, Ok(file)).map(|content| (content.events.len(), content.unreadable_count))
        };
        assert_eq!(counts(&calendar(&[good, "SUMMARY:?"])), Ok((1, 1)));
        assert_eq!(counts(&calendar(&[good])), Ok((1, 0)));
        assert_eq!(counts(&calendar(&[])), Ok((0, 0)));
        let unreadable = Err(ServerProblem::Unreadable);
        assert_eq!(counts(&calendar(&["SUMMARY:?"])), unreadable);
        assert_eq!(counts("<html>"), unreadable);
    }

    #[test]
    fn tells_why_nothing_came() {
        let refused = Err(ServerProblem::Refused(404));
        assert_eq!(
            load("https://example.org/a.ics", refused),
            Err(ServerProblem::Refused(404))
        );
        assert_eq!(
            load("https://192.168.1.1/a.ics", Ok("")),
            Err(ServerProblem::AddressNotAllowed)
        );
    }
}
