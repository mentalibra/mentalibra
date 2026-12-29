//! What notifications say.

use std::{fmt::Display, sync::LazyLock};

use serde::Deserialize;

use crate::{
    household::{OfferId, RoutineId, TaskId},
    reminder::{
        NotificationChannel, NotificationContent, ReminderBundle, ReminderItem, ReminderItemKind,
        ReminderSubject,
    },
};

/// More lines do not fit into a notification.
pub(crate) const MOST_LINES: usize = 5;

/// Most characters of a title. Another device can write a longer one.
const MOST_CHARS: usize = 100;

/// The pages read the same file.
static TEXTS: LazyLock<Languages> = LazyLock::new(|| {
    serde_json::from_str(include_str!("reminder_texts.json"))
        .expect("the texts are part of the app and checked by the tests")
});

#[derive(Debug, Deserialize)]
struct Languages {
    en: Texts,
    de: Texts,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Texts {
    reminders: String,
    morning_summary: String,
    reminder_on_lock_screen: String,
    reminder_at: String,
    reminder_tomorrow_at: String,
    reminder_still_open: String,
    private_at: String,
    private_tomorrow_at: String,
    private_still_open: String,
    reminder_count: String,
    routines: String,
    break_is_over: String,
    routine_starts_in: String,
    routine_starts_in_one: String,
    routine_starts_now: String,
    summary_title: String,
    one_event: String,
    event_count: String,
    one_task: String,
    task_count: String,
    one_private: String,
    private_count: String,
    also_one_private: String,
    also_private: String,
    still_open_who: String,
    can_you_take_over: String,
    can_you_hand_over: String,
    should_somebody_relieve_you: String,
    answer_is_missing: String,
    one_question: String,
    question_count: String,
    more_lines: String,
    test_reminder: String,
    test_reminder_text: String,
}

/// Writes notifications without any page, so also while the app is closed.
#[derive(Debug)]
pub struct ReminderText;

impl ReminderText {
    /// `language` is the one of the system, for example `de-DE`.
    pub fn compose(bundle: ReminderBundle, language: &str) -> NotificationContent {
        let texts = choose_texts(language);
        let tag = create_tag(&bundle);
        let (title, lines) = match bundle.channel {
            NotificationChannel::Reminders => texts.describe_reminders(&bundle.items),
            NotificationChannel::Routines => (texts.describe_nudge(&bundle.items), Vec::new()),
            // Nothing about the app itself goes through here.
            NotificationChannel::MorningSummary | NotificationChannel::Updates => {
                texts.describe_day(&bundle.items)
            }
        };
        texts.create_content(bundle.channel, tag, title, lines)
    }

    /// Shows that reminders arrive.
    pub fn compose_test(language: &str) -> NotificationContent {
        let texts = choose_texts(language);
        let (title, line) = (&texts.test_reminder, &texts.test_reminder_text);
        let channel = NotificationChannel::Reminders;
        texts.create_content(channel, "test".into(), title.clone(), vec![line.clone()])
    }
}

/// The same reminders always have the same one, and two routines that begin at
/// the same time do not.
fn create_tag(bundle: &ReminderBundle) -> String {
    let at = bundle.at.unix_millis;
    let first = bundle.keys.first();
    let subject = first.map(|key| (key.subject, key.begins));
    if let Some((
        ReminderSubject::RoutineStart(routine_id) | ReminderSubject::BreakEnd(routine_id),
        begins,
    )) = subject
    {
        let routine_id = RoutineId::from_bytes(routine_id);
        return format!("routine:{routine_id}:{}", begins.unix_millis);
    }
    match bundle.channel {
        // When it comes may change until it is known to be shown.
        NotificationChannel::Reminders => match first.map(|key| (key.begins, key.subject)) {
            Some((begins, ReminderSubject::Entry(id))) => {
                format!(
                    "reminders:{}:{}",
                    begins.unix_millis,
                    TaskId::from_bytes(id)
                )
            }
            Some((begins, ReminderSubject::StillOpen(id) | ReminderSubject::OfferRelief(id))) => {
                let task_id = TaskId::from_bytes(id);
                format!("follow-up:{}:{task_id}", begins.unix_millis)
            }
            // Takes the place of the first one, if that is still there.
            Some((_, ReminderSubject::Offer(id) | ReminderSubject::Unanswered(id))) => {
                format!("offer:{}", OfferId::from_bytes(id))
            }
            Some((begins, _)) => format!("reminders:{}", begins.unix_millis),
            None => format!("reminders:{at}"),
        },
        _ => format!("summary:{at}"),
    }
}

/// English unless there is a translation.
fn choose_texts(language: &str) -> &'static Texts {
    match language.split(['-', '_']).next() {
        Some("de") => &TEXTS.de,
        _ => &TEXTS.en,
    }
}

impl Texts {
    fn create_content(
        &'static self,
        channel: NotificationChannel,
        tag: String,
        title: String,
        lines: Vec<String>,
    ) -> NotificationContent {
        let channel_name = match channel {
            NotificationChannel::Reminders => &self.reminders,
            NotificationChannel::Routines => &self.routines,
            NotificationChannel::MorningSummary | NotificationChannel::Updates => {
                &self.morning_summary
            }
        };
        NotificationContent {
            tag,
            channel,
            channel_name,
            lock_screen_text: &self.reminder_on_lock_screen,
            title,
            lines,
        }
    }

    fn describe_reminders(&self, items: &[ReminderItem]) -> (String, Vec<String>) {
        match items {
            [item] => (self.describe_reminder(item), Vec::new()),
            items => {
                let lines = items.iter().map(|item| self.describe_reminder(item));
                (
                    fill(&self.reminder_count, "{count}", items.len()),
                    self.shorten(lines.collect()),
                )
            }
        }
    }

    fn describe_reminder(&self, item: &ReminderItem) -> String {
        if let Some(question) = self.find_question(item.kind) {
            return fill(question, "{title}", clean(item.title.as_deref()));
        }
        let (with_time, template) = match (&item.time, item.is_tomorrow) {
            (Some(time), true) => (
                Some(time),
                (&self.reminder_tomorrow_at, &self.private_tomorrow_at),
            ),
            (Some(time), false) => (Some(time), (&self.reminder_at, &self.private_at)),
            (None, _) => (None, (&self.reminder_still_open, &self.private_still_open)),
        };
        let template = if item.title.is_some() {
            template.0
        } else {
            template.1
        };
        let text = match with_time {
            Some(time) => fill(template, "{time}", time.strftime("%H:%M")),
            None => template.clone(),
        };
        // Last, so that nothing in a title is taken for a gap.
        fill(&text, "{title}", clean(item.title.as_deref()))
    }

    fn find_question(&self, kind: ReminderItemKind) -> Option<&str> {
        match kind {
            ReminderItemKind::Offer => Some(&self.can_you_take_over),
            ReminderItemKind::Request => Some(&self.can_you_hand_over),
            ReminderItemKind::OfferRelief => Some(&self.should_somebody_relieve_you),
            ReminderItemKind::Unanswered => Some(&self.answer_is_missing),
            _ => None,
        }
    }

    /// Says how long there still is, not at what time: that is what counts.
    fn describe_nudge(&self, items: &[ReminderItem]) -> String {
        let Some(item) = items.first() else {
            return String::new();
        };
        let template = match item.minutes_left.unwrap_or_default() {
            _ if item.kind == ReminderItemKind::BreakEnd => self.break_is_over.clone(),
            ..=0 => self.routine_starts_now.clone(),
            1 => self.routine_starts_in_one.clone(),
            minutes => fill(&self.routine_starts_in, "{minutes}", minutes),
        };
        fill(&template, "{title}", clean(item.title.as_deref()))
    }

    fn describe_day(&self, items: &[ReminderItem]) -> (String, Vec<String>) {
        let known = items.iter().filter(|item| item.title.is_some());
        let events = known
            .clone()
            .filter(|item| item.kind == ReminderItemKind::Event)
            .count();
        let is_question = |item: &&ReminderItem| self.find_question(item.kind).is_some();
        let questions = known.clone().filter(is_question).count();
        let tasks = known.clone().count() - events - questions;
        let private = items.len() - events - tasks - questions;
        let mut counts = Vec::new();
        counts.extend(count(events, &self.one_event, &self.event_count));
        counts.extend(count(tasks, &self.one_task, &self.task_count));
        counts.extend(count(questions, &self.one_question, &self.question_count));
        let mut lines = self.shorten(known.map(|item| self.describe_entry(item)).collect());
        if counts.is_empty() {
            counts.extend(count(private, &self.one_private, &self.private_count));
        } else {
            lines.extend(count(private, &self.also_one_private, &self.also_private));
        }
        (
            fill(&self.summary_title, "{counts}", counts.join(", ")),
            lines,
        )
    }

    fn describe_entry(&self, item: &ReminderItem) -> String {
        if self.find_question(item.kind).is_some() {
            return self.describe_reminder(item);
        }
        let title = clean(item.title.as_deref());
        match (item.kind, item.time) {
            (ReminderItemKind::UnassignedTask, _) => fill(&self.still_open_who, "{title}", title),
            (_, Some(time)) => format!("{} {title}", time.strftime("%H:%M")),
            (_, None) => title,
        }
    }

    fn shorten(&self, mut lines: Vec<String>) -> Vec<String> {
        let more = lines.len().saturating_sub(MOST_LINES);
        lines.truncate(MOST_LINES);
        if more > 0 {
            lines.push(fill(&self.more_lines, "{count}", more));
        }
        lines
    }
}

fn count(number: usize, one: &str, several: &str) -> Option<String> {
    match number {
        0 => None,
        1 => Some(one.to_owned()),
        _ => Some(fill(several, "{count}", number)),
    }
}

fn fill(template: &str, gap: &str, value: impl Display) -> String {
    template.replacen(gap, &value.to_string(), 1)
}

/// A title in one line that cannot pretend to be another one.
fn clean(title: Option<&str>) -> String {
    let title = title.unwrap_or_default();
    // Far more than is shown, so that a huge one costs nothing.
    let start: String = title.chars().take(10 * MOST_CHARS).collect();
    let words: Vec<_> = start
        .split(|char: char| char.is_whitespace() || char.is_control())
        .filter(|word| !word.is_empty())
        .collect();
    let line = words.join(" ");
    if line.chars().count() <= MOST_CHARS {
        return line;
    }
    let short: String = line.chars().take(MOST_CHARS).collect();
    format!("{short}…")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        household::Timestamp,
        reminder::{
            ReminderKey,
            test_data::{TODAY, clock, moment},
        },
    };

    const EVENT: ReminderItemKind = ReminderItemKind::Event;
    const TASK: ReminderItemKind = ReminderItemKind::Task;
    const UNASSIGNED: ReminderItemKind = ReminderItemKind::UnassignedTask;

    fn item(kind: ReminderItemKind, title: Option<&str>, hour: Option<i8>) -> ReminderItem {
        ReminderItem {
            kind,
            title: title.map(Into::into),
            time: hour.map(|hour| clock(hour, 5)),
            is_tomorrow: false,
            minutes_left: None,
        }
    }

    fn compose(
        channel: NotificationChannel,
        items: Vec<ReminderItem>,
        language: &str,
    ) -> (String, Vec<String>) {
        let at = moment(TODAY, 7, 0);
        let bundle = ReminderBundle {
            at,
            channel,
            items,
            keys: Vec::new(),
        };
        let content = ReminderText::compose(bundle, language);
        (content.title, content.lines)
    }

    fn remind(item: ReminderItem, language: &str) -> String {
        let (title, lines) = compose(NotificationChannel::Reminders, vec![item], language);
        assert!(lines.is_empty());
        title
    }

    #[test]
    fn a_single_reminder_is_one_sentence() {
        let tomorrow = |title| ReminderItem {
            is_tomorrow: true,
            ..item(EVENT, title, Some(6))
        };
        for (item, english, german) in [
            (
                item(EVENT, Some("Doctor"), Some(15)),
                "At 15:05: Doctor",
                "Um 15:05: Doctor",
            ),
            (
                item(TASK, Some("Paper"), None),
                "Still open: Paper",
                "Noch offen: Paper",
            ),
            (
                tomorrow(Some("Flight")),
                "Tomorrow at 06:05: Flight",
                "Morgen um 06:05: Flight",
            ),
            (
                item(EVENT, None, Some(15)),
                "Private entry at 15:05",
                "Privater Eintrag um 15:05",
            ),
            (
                tomorrow(None),
                "Private entry tomorrow at 06:05",
                "Privater Eintrag morgen um 06:05",
            ),
            (
                item(TASK, None, None),
                "Still open: private entry",
                "Noch offen: privater Eintrag",
            ),
        ] {
            assert_eq!(remind(item.clone(), "en-GB"), english);
            assert_eq!(remind(item, "de_DE"), german);
        }
    }

    #[test]
    fn several_reminders_are_a_list_of_at_most_five() {
        let items = |count| vec![item(EVENT, Some("Doctor"), Some(15)); count];
        let (title, lines) = compose(NotificationChannel::Reminders, items(5), "en");
        assert_eq!(title, "5 reminders");
        assert_eq!(lines, ["At 15:05: Doctor"; 5]);
        let (title, lines) = compose(NotificationChannel::Reminders, items(8), "de");
        assert_eq!(title, "8 Erinnerungen");
        assert_eq!(lines.len(), 6);
        assert_eq!(lines[5], "und 3 weitere");
    }

    #[test]
    fn the_morning_summary_counts_and_lists() {
        let items = vec![
            item(EVENT, Some("Doctor"), Some(9)),
            item(EVENT, Some("Party"), None),
            item(TASK, Some("Paper"), None),
            item(EVENT, None, None),
            item(UNASSIGNED, Some("Cake"), Some(8)),
        ];
        let summary = NotificationChannel::MorningSummary;
        let (title, lines) = compose(summary, items, "de");
        assert_eq!(title, "Heute: 2 Termine, 2 Aufgaben");
        let expected = [
            "09:05 Doctor",
            "Party",
            "Paper",
            "Noch offen, wer: Cake",
            "Dazu ein privater Eintrag",
        ];
        assert_eq!(lines, expected);
    }

    #[test]
    fn questions_are_asked() {
        let offer = || item(ReminderItemKind::Offer, Some("Fetch Mia"), None);
        let request = || item(ReminderItemKind::Request, Some("Paper"), None);
        assert_eq!(remind(offer(), "en"), "Can you take this on? Fetch Mia");
        assert_eq!(
            remind(request(), "de"),
            "Darf das jemand anders übernehmen? Paper"
        );
        let summary = |items| compose(NotificationChannel::MorningSummary, items, "de");
        let task = item(TASK, Some("Bins"), None);
        let (title, lines) = summary(vec![offer(), request(), task]);
        assert_eq!(title, "Heute: 1 Aufgabe, 2 Fragen an dich");
        let expected = [
            "Kannst du das übernehmen? Fetch Mia",
            "Darf das jemand anders übernehmen? Paper",
            "Bins",
        ];
        assert_eq!(lines, expected);
        assert_eq!(summary(vec![offer()]).0, "Heute: 1 Frage an dich");
    }

    #[test]
    fn two_questions_do_not_take_each_others_place() {
        let tag = |id| {
            let bundle = ReminderBundle {
                at: moment(TODAY, 7, 0),
                channel: NotificationChannel::Reminders,
                items: vec![item(ReminderItemKind::Offer, Some("Fetch Mia"), None)],
                keys: vec![ReminderKey {
                    begins: Timestamp { unix_millis: 0 },
                    subject: ReminderSubject::Offer([id; 16]),
                }],
            };
            ReminderText::compose(bundle, "en").tag
        };
        assert_eq!(tag(1), format!("offer:{}", OfferId::from_bytes([1; 16])));
        assert_ne!(tag(1), tag(2));
    }

    #[test]
    fn a_morning_summary_says_what_there_is() {
        let summary = |items| compose(NotificationChannel::MorningSummary, items, "en");
        let private = || item(TASK, None, None);
        assert_eq!(
            summary(vec![private()]),
            ("Today: 1 private entry".into(), vec![])
        );
        let expected = ("Today: 2 private entries".into(), vec![]);
        assert_eq!(summary(vec![private(), private()]), expected);
        let (title, lines) = summary(vec![
            item(EVENT, Some("Doctor"), None),
            private(),
            private(),
        ]);
        assert_eq!(title, "Today: 1 event");
        assert_eq!(lines, ["Doctor", "Also 2 private entries"]);
        let (title, _) = summary(vec![item(TASK, Some("Paper"), None)]);
        assert_eq!(title, "Today: 1 task");
    }

    #[test]
    fn a_title_stays_in_its_line() {
        let title = "Paper\n{time}\u{0}  15:00\u{7} Doctor";
        let text = remind(item(EVENT, Some(title), Some(8)), "en");
        assert_eq!(text, "At 08:05: Paper {time} 15:00 Doctor");
        let long = "x".repeat(101);
        let text = remind(item(TASK, Some(&long), None), "en");
        assert_eq!(text, format!("Still open: {}…", "x".repeat(100)));
        let text = remind(item(TASK, Some(&long[1..]), None), "en");
        assert_eq!(text, format!("Still open: {}", "x".repeat(100)));
        for (spaces, expected) in [(999, "Still open: y"), (1_000, "Still open: ")] {
            let far = format!("{}y", " ".repeat(spaces));
            assert_eq!(remind(item(TASK, Some(&far), None), "en"), expected);
        }
    }

    #[test]
    fn a_locked_screen_shows_nothing_of_it() {
        let at = moment(TODAY, 7, 0);
        let compose = |channel| {
            let items = vec![item(EVENT, Some("Doctor"), Some(9))];
            ReminderText::compose(
                ReminderBundle {
                    at,
                    channel,
                    items,
                    keys: Vec::new(),
                },
                "de",
            )
        };
        let reminder = compose(NotificationChannel::Reminders);
        assert_eq!(reminder.tag, format!("reminders:{}", at.unix_millis));
        assert_eq!(reminder.channel_name, "Erinnerungen");
        assert_eq!(reminder.lock_screen_text, "Erinnerung");
        let summary = compose(NotificationChannel::MorningSummary);
        assert_eq!(summary.tag, format!("summary:{}", at.unix_millis));
        assert_eq!(summary.channel_name, "Morgenübersicht");
        assert_eq!(summary.channel, NotificationChannel::MorningSummary);
    }

    #[test]
    fn the_test_reminder_has_a_text() {
        let content = ReminderText::compose_test("fr");
        assert_eq!(content.tag, "test");
        assert_eq!(content.title, "Test reminder");
        assert_eq!(content.lines, ["Reminders arrive on this device."]);
    }

    fn start(minutes_left: i64) -> ReminderItem {
        ReminderItem {
            minutes_left: Some(minutes_left),
            ..item(ReminderItemKind::RoutineStart, Some("Cook"), Some(17))
        }
    }

    #[test]
    fn a_routine_says_how_long_there_still_is() {
        for (minutes, english, german) in [
            (15, "In 15 minutes: Cook", "In 15 Minuten: Cook"),
            (1, "In 1 minute: Cook", "In 1 Minute: Cook"),
            (0, "Now: Cook", "Jetzt: Cook"),
        ] {
            let say = |language| {
                compose(
                    NotificationChannel::Routines,
                    vec![start(minutes)],
                    language,
                )
            };
            assert_eq!(say("en"), (english.into(), Vec::new()));
            assert_eq!(say("de"), (german.into(), Vec::new()));
        }
    }

    #[test]
    fn after_a_break_it_says_what_comes_next() {
        let over = || item(ReminderItemKind::BreakEnd, Some("Teeth"), Some(19));
        let say = |language| compose(NotificationChannel::Routines, vec![over()], language).0;
        assert_eq!(say("en"), "The break is over. Next: Teeth");
        assert_eq!(say("de"), "Die Pause ist vorbei. Weiter mit: Teeth");
        let key = ReminderKey {
            begins: Timestamp { unix_millis: 9 },
            subject: ReminderSubject::BreakEnd([1; 16]),
        };
        let bundle = ReminderBundle {
            at: Timestamp { unix_millis: 5 },
            channel: NotificationChannel::Routines,
            items: vec![over()],
            keys: vec![key],
        };
        let tag = ReminderText::compose(bundle, "en").tag;
        assert_eq!(tag, format!("routine:{}:9", "01".repeat(16)));
    }

    #[test]
    fn whoever_did_not_react_is_asked_kindly() {
        for (kind, english, german) in [
            (
                ReminderItemKind::OfferRelief,
                "Should somebody take this off you? Boots",
                "Soll dich dabei jemand entlasten? Boots",
            ),
            (
                ReminderItemKind::Unanswered,
                "Still waiting for your answer: Boots",
                "Deine Antwort fehlt noch: Boots",
            ),
        ] {
            let say = |language| {
                let items = vec![item(kind, Some("Boots"), None)];
                compose(NotificationChannel::Reminders, items, language).0
            };
            assert_eq!((say("en").as_str(), say("de").as_str()), (english, german));
        }
    }

    #[test]
    fn only_routines_that_begin_together_are_two_notifications() {
        let tag = |channel, key: Option<ReminderKey>| {
            let bundle = ReminderBundle {
                at: Timestamp { unix_millis: 5 },
                channel,
                items: vec![start(5)],
                keys: key.into_iter().collect(),
            };
            ReminderText::compose(bundle, "en").tag
        };
        let key = |number: u8, unix_millis| ReminderKey {
            begins: Timestamp { unix_millis },
            subject: ReminderSubject::RoutineStart([number; 16]),
        };
        let routine =
            |number, begins| tag(NotificationChannel::Routines, Some(key(number, begins)));
        assert_eq!(routine(1, 9), format!("routine:{}:9", "01".repeat(16)));
        assert_ne!(routine(1, 9), routine(2, 9));
        assert_ne!(routine(1, 9), routine(1, 10));
        // It is the same one whenever it comes.
        let remind = |subject| {
            let begins = Timestamp { unix_millis: 7 };
            let key = ReminderKey { begins, subject };
            tag(NotificationChannel::Reminders, Some(key))
        };
        let expected = format!("reminders:7:{}", "01".repeat(16));
        assert_eq!(remind(ReminderSubject::Entry([1; 16])), expected);
        assert_eq!(remind(ReminderSubject::PrivateTask), "reminders:7");
        let expected = format!("follow-up:7:{}", "01".repeat(16));
        assert_eq!(remind(ReminderSubject::StillOpen([1; 16])), expected);
        assert_eq!(remind(ReminderSubject::OfferRelief([1; 16])), expected);
        let expected = format!("offer:{}", "01".repeat(16));
        assert_eq!(remind(ReminderSubject::Offer([1; 16])), expected);
        assert_eq!(remind(ReminderSubject::Unanswered([1; 16])), expected);
        assert_eq!(tag(NotificationChannel::Reminders, None), "reminders:5");
        assert_eq!(tag(NotificationChannel::MorningSummary, None), "summary:5");
        let content = ReminderText::compose_test("en");
        assert_eq!(
            (content.tag.as_str(), content.channel_name),
            ("test", "Reminders")
        );
    }
}
