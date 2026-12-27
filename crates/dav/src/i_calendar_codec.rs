//! The text form of calendars, iCalendar (RFC 5545).

use calcard::{Entry, Parser, icalendar::ICalendar};
use mentalibra_core::server_problem::ServerProblem;

/// Reads the text of a calendar.
#[derive(Debug)]
pub(crate) struct ICalendarCodec;

impl ICalendarCodec {
    /// Every calendar in the file, usually one. A file that breaks off is
    /// unreadable as a whole: what is missing would look deleted.
    pub fn decode(file: &[u8]) -> Result<Vec<ICalendar>, ServerProblem> {
        let text = decode_text(file);
        // The parser itself is content with less.
        let last_line = text.trim_end().lines().next_back().unwrap_or_default();
        if !last_line.eq_ignore_ascii_case("END:VCALENDAR") {
            return Err(ServerProblem::Unreadable);
        }
        let mut parser = Parser::new(&text);
        let mut calendars = Vec::new();
        loop {
            match parser.entry() {
                Entry::ICalendar(calendar) => calendars.push(calendar),
                Entry::Eof => return Ok(calendars),
                _ => return Err(ServerProblem::Unreadable),
            }
        }
    }
}

/// Some old programs write Latin-1, although the standard is UTF-8.
fn decode_text(file: &[u8]) -> String {
    match std::str::from_utf8(file) {
        Ok(text) => text.to_owned(),
        Err(_) => file.iter().copied().map(char::from).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CALENDAR: &str = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:1\r\nSUMMARY:Käse\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";

    fn title(file: &[u8]) -> String {
        let calendars = ICalendarCodec::decode(file).unwrap();
        let mut entries = calendars[0]
            .components
            .iter()
            .flat_map(|part| &part.entries);
        let title = entries.find(|entry| entry.name.as_str() == "SUMMARY");
        title.unwrap().values[0].as_text().unwrap().to_owned()
    }

    #[test]
    fn reads_every_calendar_in_both_encodings() {
        assert_eq!(title(CALENDAR.as_bytes()), "Käse");
        let latin: Vec<u8> = CALENDAR.chars().map(|char| char as u8).collect();
        assert_eq!(title(&latin), "Käse");
        assert_eq!(title(format!("\u{feff}{CALENDAR}").as_bytes()), "Käse");
        let twice = ICalendarCodec::decode(CALENDAR.repeat(2).as_bytes()).unwrap();
        assert_eq!(twice.len(), 2);
    }

    #[test]
    fn whatever_is_no_whole_calendar_is_unreadable() {
        let broken = |file: &str| {
            let decoded = ICalendarCodec::decode(file.as_bytes());
            assert_eq!(decoded, Err(ServerProblem::Unreadable), "{file}");
        };
        broken("");
        broken("END:VCALENDAR\r\n");
        broken("<html><body>Please sign in</body></html>");
        broken("BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Alex\r\nEND:VCARD\r\n");
        for end in ["END:VCALENDAR", "END:VEVENT", "SUMMARY"] {
            let (start, _) = CALENDAR.split_once(end).unwrap();
            broken(start);
        }
    }
}
