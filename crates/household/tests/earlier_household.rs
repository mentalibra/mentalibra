//! Households that earlier versions have written. The app updates itself, so a
//! new version meets them on every device without anybody checking before
//! (ADR 0021). The release pipeline runs this before it builds anything.
//!
//! Never change a folder in `earlier-households`. Whenever the format on the
//! disk changes, add another one with `write_household` before the change.

use std::{fs, path::Path};

use jiff::civil::date;
use mentalibra_core::{
    event::{BusyReason, EventTime},
    event_draft::EventVisibility,
    household::HouseholdDraft,
    list::ListKind,
    visibility::Visibility,
};
use mentalibra_household::{
    calendar_interactors::CalendarInteractors,
    dialog::{
        CalendarPeriod, CalendarRowSubject, CalendarView, CreateListOutcome, DueInput, EventInput,
        ItemInput, ListFilter, ListInput, TaskFilter, TaskInput,
    },
    list_interactors::ListInteractors,
    session::Session,
    setup_interactors::{SetupInteractors, StartOutcome, UnlockOutcome},
    sync_notices::SyncNotices,
    sync_queue::{SyncPauses, SyncQueue},
    task_interactors::TaskInteractors,
};
use mentalibra_store::keystore_provider::test_data::keystore_with;

/// Everything here is invented.
const PIN: &str = "482913";
const MASTER_KEY: [u8; 32] = *b"the key of an invented household";

struct App {
    setup: SetupInteractors,
    tasks: TaskInteractors,
    lists: ListInteractors,
    calendar: CalendarInteractors,
}

fn launch_app(folder: &Path) -> App {
    let session = Session::default();
    let queue = || SyncQueue::new(SyncPauses::default()).0;
    let notices = SyncNotices::default;
    App {
        setup: SetupInteractors::new(folder, keystore_with(&MASTER_KEY), session.clone()),
        tasks: TaskInteractors::new(folder, session.clone(), queue(), notices()),
        lists: ListInteractors::new(folder, session.clone(), queue(), notices()),
        calendar: CalendarInteractors::new(folder, session.clone(), queue(), notices()),
    }
}

/// Files are copied because the app may repair or move something on its way.
fn copy_folder(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_folder(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

#[test]
fn opens_households_of_earlier_versions() {
    let folders = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/earlier-households");
    let mut versions = 0;
    for household in fs::read_dir(folders).unwrap() {
        let household = household.unwrap().path();
        eprintln!("opening {}", household.display());
        let folder = tempfile::tempdir().unwrap();
        copy_folder(&household, folder.path());
        // The second start meets whatever the first has written.
        for _ in 0..2 {
            check_household(launch_app(folder.path()));
        }
        versions += 1;
    }
    assert!(versions > 0);
}

fn check_household(mut app: App) {
    assert_eq!(app.setup.start(), StartOutcome::Locked);
    let UnlockOutcome::SheetMissing(household) = app.setup.unlock_app(PIN).unwrap() else {
        panic!("the PIN does not open the household");
    };
    assert_eq!(household.household_name, "Birkenweg");
    assert_eq!(household.member_names, ["Alex"]);

    for (filter, title) in [
        (TaskFilter::All, "Water the plants"),
        (TaskFilter::Private, "Buy a present"),
    ] {
        let tasks = app.tasks.show_tasks(filter).rows;
        assert!(tasks.iter().any(|task| task.title == title), "{title}");
    }

    let lists = app.lists.show_lists(ListFilter::Active).rows;
    assert_eq!(lists.len(), 1);
    assert_eq!(lists[0].name, "Groceries");
    assert_eq!(lists[0].first_items, ["Oats"]);

    let calendar = app.calendar.show_calendar(CalendarPeriod {
        view: CalendarView::Week,
        date: Some(date(2027, 3, 10)),
    });
    let mut rows = calendar.days.iter().flat_map(|day| &day.rows);
    assert!(rows.any(|row| match &row.subject {
        CalendarRowSubject::Event(event) => event.draft.title == "Swimming",
        CalendarRowSubject::Busy { .. } => false,
    }));
}

/// Adds a household of the version that is checked out:
/// `NEW_HOUSEHOLD=v0.2.0 cargo test -p mentalibra-household --test
/// earlier_household -- --ignored`
#[test]
#[ignore = "writes a new example"]
fn write_household() {
    let name = std::env::var("NEW_HOUSEHOLD").expect("name the folder in NEW_HOUSEHOLD");
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/earlier-households")
        .join(name);
    assert!(!folder.exists(), "an example never changes");
    let mut app = launch_app(&folder);
    let draft = HouseholdDraft {
        household_name: "Birkenweg".into(),
        member_name: "Alex".into(),
        device_name: "Phone".into(),
    };
    app.setup.create_household(&draft, PIN).unwrap();
    for (title, visibility) in [
        ("Water the plants", Visibility::Shared),
        ("Buy a present", Visibility::Private),
    ] {
        let task = TaskInput {
            question: None,
            next_steps: Vec::new(),
            notes: String::new(),
            responsibility_id: None,
            title: title.into(),
            visibility,
            assignee: None,
            person_ids: Vec::new(),
            due: Some(DueInput {
                date: date(2027, 3, 10),
                time: None,
                rhythm: None,
            }),
        };
        app.tasks.create_task(task).unwrap();
    }
    let list = ListInput {
        name: "Groceries".into(),
        kind: ListKind::Shopping,
        visibility: Visibility::Shared,
    };
    let CreateListOutcome::Saved(list) = app.lists.create_list(list).unwrap() else {
        panic!("the list was not saved");
    };
    let item = ItemInput {
        text: "Oats".into(),
        store: None,
        urgency: None,
    };
    app.lists.add_list_item(&list, item).unwrap();
    let event = EventInput {
        title: "Swimming".into(),
        place: Some("Pool".into()),
        time: EventTime::AllDay {
            first_day: date(2027, 3, 10),
            last_day: date(2027, 3, 10),
        },
        rhythm: None,
        person_ids: Vec::new(),
        visibility: EventVisibility::Shared,
        busy_reason: BusyReason::BusyOnly,
    };
    app.calendar.create_event(event).unwrap();
    check_household(launch_app(&folder));
}
