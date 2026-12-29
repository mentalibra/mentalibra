// Notifications are written in Rust, so both read these.
import reminderTexts from "../../../../crates/core/src/reminder_texts.json";

/**
 * Minimal translations. English is the source language; German is the first
 * translation. A proper i18n library can replace this once the UI grows.
 */
export const messages = {
  en: {
    ...reminderTexts.en,
    night: "Good night",
    morning: "Good morning",
    day: "Good afternoon",
    evening: "Good evening",
    nothingToday: "Nothing is planned for today.",
    todayNotShown: "Today could not be shown. Please try again.",
    eventsToday: "Events today",
    dueToday: "Today for you",
    stillOpenToday: "Still open",
    unassignedToday: "Still open who",
    takeOn: "I’ll do it",
    takeOnTask: "Take on “{title}”",
    tomorrow: "Tomorrow",
    version: "Version",
    syncTest: "Sync test",
    syncTestIntro:
      "Test for developers: syncs one test entry with another device. Do not enter personal data.",
    thisDevice: "This device",
    copy: "Copy",
    copied: "Copied",
    entry: "Test entry",
    save: "Save",
    otherDevice: "ID of the other device",
    syncNow: "Sync now",
    syncing: "Syncing …",
    connectTime: "Connected after",
    totalTime: "In sync after",
    path: "Path",
    pathDirect: "direct",
    pathRelay: "via relay",
    pathUnknown: "unknown",
    receivedChanges: "Received changes",
    yes: "yes",
    no: "no",
    changedByPeer: "Updated by another device",
    reminderTest: "Reminder test",
    reminderTestIntro:
      "Test for developers: schedules four local reminders (2 min, 30 min, 8 h, 24 h). Leave the phone untouched and note when each one arrives.",
    allowNotifications: "Allow notifications",
    notificationsBlocked: "Notifications are not allowed.",
    startTest: "Start test",
    cancelTest: "Cancel test",
    plannedFor: "planned for",
    statusWaiting: "waiting",
    statusDue: "due – check the notification time",
    statusMissing: "missing – Android dropped it",
    reminderTitle: "Mentalibra test reminder",
    aiTest: "AI test",
    aiTestIntro:
      "Test for developers: measures local language models and German speech recognition on this device. Nothing leaves the device.",
    thisBuild: "This build",
    languageModel: "Language model",
    speechRecognition: "Speech recognition",
    available: "available",
    notInBuild: "not in this build",
    cpuThreads: "CPU threads",
    memoryUse: "Memory use",
    models: "Models on this device",
    none: "none",
    download: "Download",
    downloading: "Downloading …",
    attempt: "attempt",
    spikeTests: "Developer tests",
    fitWindow: "Fit the 30 s window to the sentence (faster)",
    threadsShort: "threads",
    window: "window",
    retryIn: "trying again in",
    customModel: "Other model (https URL and file name)",
    model: "Model",
    prompt: "Prompt",
    maxTokens: "Max. tokens",
    repeatFiveMinutes: "Repeat for 5 minutes (battery test)",
    run: "Run",
    running: "Running …",
    loadTime: "Model loaded in",
    promptSpeed: "Prompt (tokens/s)",
    generationSpeed: "Generation (tokens/s)",
    battery: "Battery",
    runs: "Runs",
    record: "Record",
    stop: "Stop and transcribe",
    heard: "Heard",
    errorRate: "Word error rate",
    realTime: "Time / audio length",
    average: "Average",
    scanTest: "Scan test",
    scanTestIntro:
      "Test for developers: measures how fast this device finds a document in a photo. Nothing is stored or sent.",
    runBenchmark: "Measure 20 frames",
    measuring: "Measuring …",
    perFrame: "Per frame (min / median / max)",
    pickPhoto: "Try a photo",
    documentArea: "Document area",
    noDocument: "No document found",
    back: "Back",
    setupTitle: "Create a household",
    setupIntro: "Everything you enter stays encrypted on your own devices.",
    householdName: "Name of the household",
    memberName: "Your name",
    deviceName: "Name of this device",
    newPin: "App PIN, at least 6 digits",
    repeatPin: "Repeat the app PIN",
    nameMissing: "Please enter a name.",
    pinTooShort: "The app PIN needs at least 6 digits.",
    pinsDiffer: "The two entries differ. Please type the app PIN again.",
    createHousehold: "Create household",
    creatingHousehold: "Creating …",
    householdNotSaved:
      "The household could not be saved on this device. Check the free storage and try again.",
    unlockTitle: "Unlock Mentalibra",
    pin: "App PIN",
    unlock: "Unlock",
    unlocking: "Unlocking …",
    wrongPin: "That is not the right app PIN. Please try again.",
    waitSeconds:
      "Too many wrong attempts. Please wait {seconds} seconds and try again.",
    attemptNotSaved:
      "The attempt could not be saved on this device. Please try again.",
    privateTitle: "Private area",
    vaultTitle: "Vault",
    vaultIntro:
      "The vault stays locked when someone has access to your unlocked app or open private area. It is stored only on this device.",
    vaultPasswordAdvice:
      "Choose four random words for your vault password. Avoid using your app PIN.",
    vaultNewPassword: "Vault password, at least 12 characters",
    vaultPassword: "Vault password",
    vaultPasswordTooShort: "Enter at least 12 characters.",
    vaultLoss:
      "I understand that I will lose everything in the vault if I forget the password or lose this device.",
    vaultConfirmLoss:
      "Confirm that you understand when the vault contents are lost.",
    vaultPrivateLocked: "Open your private area to use the vault.",
    vaultAlreadyExists: "A vault already exists on this device.",
    vaultSetUp: "Create vault",
    vaultUnlock: "Open vault",
    vaultOpen:
      "The vault is open. It locks after one minute without input or when you leave the app.",
    vaultWrongPassword: "That password did not open the vault.",
    vaultSaveFailed: "The vault could not be saved on this device.",
    vaultReadFailed: "The vault could not be read on this device.",
    vaultLockFailed: "The vault could not be locked. Try locking it again.",
    vaultLocking: "Locking vault …",
    privateOpen:
      "Your private area is open. Your private entries will appear here soon. It locks after 5 minutes without input and as soon as you leave the app.",
    privateLocked: "Your private area is locked. Your app PIN opens it.",
    openPrivate: "Open",
    opening: "Opening …",
    lockNow: "Lock now",
    mainPages: "Main pages",
    todayTab: "Today",
    tasksTitle: "Tasks",
    calendarTitle: "Calendar",
    calendarNotShown: "The calendar could not be read.",
    calendarView: "What the calendar shows",
    viewWeek: "Week",
    viewMonth: "Month",
    pageBefore: "Earlier",
    pageAfter: "Later",
    newEvent: "New event",
    editEvent: "Edit event",
    eventTrash: "Deleted events",
    eventTrashIntro: "Deleted events stay here until you bring them back.",
    backToCalendar: "Back to the calendar",
    eventMissing:
      "This event is not there any more, or somebody has changed it.",
    eventBlockMissing:
      "The event is saved, but the others do not see yet that you are busy. Please open it and save it once more.",
    eventOutdated:
      "Somebody has changed this event meanwhile. Please go back and look at it first.",
    eventTimeMissing: "Please enter when it starts and ends.",
    eventNeedsPin:
      "This event belongs into your private area. Your app PIN opens it, then the event is saved.",
    eventAllDaysChange:
      "This event repeats. What you change here counts for all of its days, also past ones.",
    eventTitle: "What is it?",
    eventPlace: "Place (optional)",
    eventPlaceTooLong: "Please shorten the place to 200 characters.",
    eventWholeDay: "All day",
    eventStart: "Starts on",
    eventStartTime: "at",
    eventEnd: "Ends on",
    eventEndTime: "at",
    eventEndBeforeStart: "It ends before it starts. Please check the times.",
    eventTimeZone: "These are the times in {place}.",
    eventLastDate: "Last day (optional)",
    eventLastDateBeforeStart: "The last day is before the first one.",
    eventSeriesGoesOn:
      "The series goes on in another way later. The last day has to be before that.",
    eventTooLongToRepeat: "An event that repeats can last 31 days at most.",
    eventVisibility: "What do the others see?",
    eventShared: "Everything",
    eventSharedHint: "Everybody in the household sees and can change it.",
    eventBusyOnly: "Only that I am busy",
    eventBusyOnlyHint:
      "They see your name and when, and only the reason you choose.",
    eventPrivate: "Nothing",
    eventPrivateHint: "Only you see it, with your app PIN.",
    eventWasShared:
      "The others may already know what it was. Their devices have seen it.",
    eventRevealsTimeZone:
      "So that every day is right, the others’ devices also get to know the time zone ({place}).",
    eventPersons: "Who is it about? (optional)",
    eventUnknownDays:
      "This event repeats in a way this app does not know. Only the first day is shown.",
    eventUntil: "until {day}",
    scopeOfEdit: "What do you want to change?",
    scopeOfDelete: "What do you want to delete?",
    scopeOnlyThis: "Only this event",
    scopeFromHereOn: "This and all following",
    scopeAll: "The whole series",
    scopeFrom: "from {day}",
    scopeFromUntil: "from {day} until {last}",
    eventRestChanges:
      "What you change here counts from this day on. Who can see it can be changed afterwards, for the whole series.",
    eventChangedDaysStay:
      "Days that were changed on their own stay as they are.",
    eventRestDeleted: "“{title}” does not take place any more from {day} on.",
    deleteChosen: "Delete",
    eventDayDeleted: "“{title}” does not take place on {day}.",
    seriesDeleted:
      "“{title}” is in the trash with all of its days. To only end it, bring it back and choose “This and all following”.",
    wholeDay: "all day",
    busyOnlyMark: "others see “{reason}”",
    busyShort: "busy",
    busyReason: "What do they see as the reason?",
    busyNoReason: "None, only “busy”",
    busyWork: "Work",
    busyDoctor: "Doctor",
    busySport: "Sport",
    busyTravel: "Travelling",
    busyMeeting: "Meeting up",
    busyTitle: "The title",
    busyOther: "Another reason",
    busyTitleHint:
      "Everybody in the household sees the title. It also stays in the history of their devices.",
    you: "You",
    busyMe: "You are busy",
    busyPerson: "{name} is busy",
    somebody: "Somebody",
    noEvents: "No events",
    oneEvent: "1 event",
    countEvents: "{count} events",
    emptyWeek: "Nothing is planned this week.",
    untitledEvent: "untitled",
    fromFeed: "from {name}, read-only",
    feedsTitle: "Subscribed calendars",
    feedsNotShown: "The subscribed calendars could not be read.",
    feedsIntro:
      "School holidays, closing days or club dates that somebody offers as a link. Everybody in the household sees them unless they are only for you, and nobody can change them.",
    noFeeds: "No calendar is subscribed to yet.",
    newFeed: "Subscribe to a calendar",
    editFeed: "Change the subscription",
    feedLink: "Link to the calendar",
    feedLinkHint:
      "It often ends in .ics and may contain a key. The app keeps it encrypted and does not show it again.",
    feedNewLink: "New link (optional)",
    feedNewLinkHint: "Leave it empty to keep the link as it is.",
    feedLook: "Look at the calendar",
    feedLooking: "Looking …",
    feedSubscribe: "Subscribe",
    feedEmpty: "This calendar has no events right now.",
    feedNext: "Next: {title}, {day}",
    feedNothingAhead: "None is still to come.",
    feedName: "Name",
    feedReminds: "Remind of its events",
    feedRemindsHint: "Otherwise they only show in the calendar.",
    feedPrivate: "Only for me",
    feedPrivateHint:
      "Nobody else in the household sees this calendar or its events, not even that you are busy.",
    feedIsPrivate:
      "This calendar is only for you. To share it, remove it and subscribe to it again.",
    feedIsShared:
      "Everybody in the household sees this calendar. To have it only for you, remove it and subscribe to it again.",
    feedNeedsPin:
      "Your private area is locked. Enter the app PIN, then the calendar is saved.",
    feedsLocked: "Calendars only for you show once your private area is open.",
    feedNameMissing: "Please enter a name.",
    feedNameTooLong: "This name is too long.",
    feedAlreadyThere: "Your household already has this calendar.",
    feedTooMany: "Your household has as many calendars as this app can handle.",
    feedMissing: "Somebody has removed this calendar in the meantime.",
    feedNotSaved:
      "That did not work. Check the connection and the free storage and try again.",
    feedRemove: "Remove",
    feedRemovePrivateQuestion:
      "Remove this calendar and all of its events? To get it back you need its link.",
    feedRemoveQuestion:
      "Remove this calendar and all of its events for everybody? To get it back you need its link.",
    serverNotReachable:
      "The server cannot be reached right now. Check the link and the connection.",
    serverWrongPassword: "The server does not accept the password.",
    serverNotSecure:
      "The connection is not encrypted. The link must begin with https:// or webcal://.",
    serverAddressNotAllowed:
      "This is no link to a calendar on the internet. It must begin with https:// or webcal://.",
    serverTooLarge: "This calendar is too large for this app.",
    serverUnreadable:
      "There is no calendar at this link that the app can read.",
    serverRefused:
      "The server does not hand out the calendar ({status}). Perhaps the link has changed.",
    wakeTitle: "Faster updates",
    wakeIntro:
      "Mentalibra syncs about every 15 minutes. With the free app ntfy it takes seconds.",
    wakePrivacy:
      "ntfy only learns that there is something new, not what. Its server sees when this phone is woken, and from which internet address.",
    wakeOff: "Off. This phone looks for news about every 15 minutes.",
    wakeRegistering:
      "Almost done: ntfy still has to answer. If this takes longer, open ntfy once.",
    wakeOn: "On. News from your other devices arrive within seconds.",
    wakeAppMissing:
      "The app that woke this phone is gone. Until you choose another one, it looks for news about every 15 minutes.",
    wakeAppGone: "This app is not installed any more.",
    wakeNotShown: "This could not be read.",
    wakeNotSaved: "This could not be saved. Please try again.",
    wakeTurnOn: "Turn on with {app}",
    wakeTurnOff: "Turn off",
    ntfyAtFDroid: "ntfy at F-Droid",
    ntfyAtGooglePlay: "ntfy at Google Play",
    wakeLater: "Later",
    wakeContinue: "Continue",
    backgroundTitle: "In the background",
    backgroundIntro:
      "Your devices share this work. A plugged-in computer goes first, and a phone steps in for it.",
    backgroundNotShown: "This could not be read.",
    noJobs: "There is nothing to do in the background.",
    jobUnnamed: "Something else",
    jobUnknownKind: "Only a newer version of Mentalibra knows this work.",
    jobWaitsForPower: "Waits for a device that is plugged in.",
    jobNeverDone: "Not fetched yet",
    jobLastDone: "Last fetched: {time}",
    jobNext: "Next time: {time}",
    jobSoon: "Next time: soon",
    jobNow: "Fetch now",
    jobRunning: "Fetching …",
    oneEventUnreadable:
      "One event could not be read. The others are up to date.",
    eventsUnreadable:
      "{count} events could not be read. The others are up to date.",
    listsTitle: "Lists",
    moreTitle: "More",
    settingsTitle: "Settings",
    settingsNotShown: "The settings could not be shown. Please try again.",
    settingsNotSaved:
      "The settings could not be saved on this device. Check the free storage and try again.",
    settingsSaved: "Saved.",
    timeMissing: "Please enter every time.",
    remindersNotAllowed:
      "Notifications are not allowed on this device, so no reminder arrives.",
    remindersInexact:
      "This device does not allow exact alarms. Reminders may come some minutes late.",
    remindAtTime: "Remind me at the time",
    remindAtTimeHint: "Of your tasks and events that have a time.",
    eventLead: "Before an event",
    leadNone: "when it begins",
    leadOutOfRange: "At most 12 hours before are possible.",
    morningSummaryHint: "What the day brings. Nothing comes on an empty day.",
    summaryTime: "Time of the morning summary",
    summaryInQuietHours: "At that time it is still quiet.",
    useTime: "Take {time}",
    quietHours: "Quiet hours",
    quietHoursHint:
      "Nothing comes in between. If both times are the same, there are none.",
    quietFrom: "From",
    quietUntil: "Until",
    remindHere: "Remind on this device",
    remindHereHint:
      "Everything else applies to all your devices. On a computer, reminders come only while Mentalibra is running.",
    autostartTitle: "Without a window",
    autostart: "Start with Windows",
    autostartHint:
      "Mentalibra then starts at sign-in without a window and keeps running next to the clock when you close it. What is private stays locked.",
    autostartNotSaved: "Windows did not allow the change.",
    autostartOffer:
      "Should Mentalibra start when you sign in? Then appointments and reminders arrive even if no window is open.",
    autostartAccept: "Yes, start with Windows",
    autostartDecline: "No, thanks",
    updates: "Updates",
    updateReady: "New version ready: {version}",
    updateAvailable: "New version: {version}",
    upToDate: "Mentalibra is up to date.",
    updateNotSupported:
      "This version does not update itself. It was not built as a release.",
    updateNotReachable:
      "The update could not be loaded. Please check your connection and try again later.",
    updateNotGenuine:
      "What was offered as an update does not come from the Mentalibra project. Nothing was installed.",
    updateNotInstalled: "The update could not be installed.",
    updateNotAllowed:
      "Android first has to allow Mentalibra to install its own updates. Turn that on, come back and tap “Install” again.",
    updateOpenTwice:
      "Mentalibra is open twice. Close the other window and try again.",
    installUpdate: "Install",
    installingUpdate: "Installing …",
    updateAutomatically: "Update automatically",
    updateAutomaticallyHint:
      "Loads new versions over Wi-Fi and installs them while Mentalibra is closed.",
    checkForUpdates: "Check now",
    checkingForUpdates: "Checking …",
    lastUpdateCheck: "last checked",
    testReminderHint:
      "Shows whether reminders arrive here. You can turn the screen off.",
    sendTestReminder: "Remind me in a minute",
    testReminderScheduled: "The test reminder comes in a minute.",
    testReminderFailed: "The test reminder could not be set. Please try again.",
    remindersPrivacy:
      "Private entries appear only with their time, never with their title.",
    householdTitle: "Household",
    caredForPersons: "Cared-for persons",
    caredForPersonsIntro:
      "People you look after, for example children. They have no device of their own here. All members can see and change them.",
    addCaredForPerson: "Add a person",
    personName: "Name",
    birthDate: "Date of birth (optional)",
    birthDateInFuture:
      "This date is in the future. Leave it empty if you do not know it yet.",
    personNotSaved:
      "The person could not be saved on this device. Check the free storage and try again.",
    edit: "Edit",
    cancel: "Cancel",
    discard: "Discard",
    discardInput: "Your input is not saved yet.",
    me: "you",
    oneDevice: "1 device",
    deviceCount: "{count} devices",
    householdNotShown: "The household could not be shown. Please try again.",
    openPrivateArea: "Open private area",
    lockPrivateNow: "Lock private area",
    newTask: "New task",
    taskTitle: "What is to be done?",
    taskTitleMissing: "Please enter what is to be done.",
    taskTitleTooLong: "Please use at most 200 characters.",
    taskDate: "Date (optional)",
    seasonOpen: "In time for a season",
    season: "Which season?",
    seasonNone: "Please choose",
    seasonSpring: "Spring (from March 1)",
    seasonSummer: "Summer (from June 1)",
    seasonAutumn: "Autumn (from September 1)",
    seasonWinter: "Winter (from December 1)",
    seasonMonths: "How many months before?",
    seasonHint:
      "This fills in the date, and the task comes back every year. You can change both.",
    seasonFailed: "No date could be suggested. Please choose one yourself.",
    taskTime: "Time (optional)",
    taskNotes: "Notes",
    taskNotesField: "What is known already? Links work too. (optional)",
    taskNotesTooLong: "Please use at most 4,000 characters for the notes.",
    taskCannotAsk:
      "This cannot be done right now. Either somebody else takes care of it, or nobody can be asked on a device.",
    linkLeadsTo: "This link leads to",
    openInBrowser: "Open in the browser",
    linkNotOpened: "The link could not be opened.",
    taskAssignee: "Who takes care of it?",
    nobodyYet: "Still open who",
    assignTask: "Change who takes care of “{title}”",
    assignScope: "For how long?",
    onlyThisTime: "Only this time",
    fromNowOn: "From now on",
    onlyThisTimeBy: "{name} (only this time)",
    taskPersons: "Who is it for? (optional)",
    editTask: "Edit “{title}”",
    editTaskTitle: "Edit task",
    taskElsewhere:
      "This entry was a task before, and that one is now in the other area. Please edit it there.",
    listsNotShown: "The lists could not be shown. Please try again.",
    newList: "New list",
    renameList: "Rename list",
    rename: "Rename",
    resetList: "Use again",
    listWasReset: "Everything is open again.",
    copyList: "Copy list",
    copyListIntro:
      "You get a new list with the same entries, all of them open. This one stays as it is.",
    listTooLongToCopy: "This list is too long to copy.",
    deleteList: "Delete list",
    listName: "Name",
    listNameMissing: "Please enter a name.",
    textTooLong: "Please use at most 200 characters.",
    listKind: "What kind of list?",
    listTopic: "Topic",
    listTopicHint: "Ideas, packing, things to remember",
    listShopping: "Shopping list",
    listShoppingHint: "With stores and what is needed soon",
    listPrivateHint:
      "Nobody else in the household sees this list. This cannot be changed later.",
    listNeedsPin:
      "Your private area is locked. Enter the app PIN, then the list is saved.",
    listNotSaved:
      "This could not be saved on this device. Check the free storage and try again.",
    listMissing: "This list is not here any more. Maybe somebody deleted it.",
    itemMissing:
      "This has changed in the meantime. The list is up to date now.",
    listTrash: "Deleted lists",
    listTrashIntro:
      "Deleted lists stay here with all their entries until you bring them back.",
    backToLists: "All lists",
    noLists: "No lists yet.",
    goShopping: "Go shopping",
    shoppingTitle: "Shopping",
    whichStore: "Which store",
    allStores: "All",
    anyStore: "Any store",
    nothingToBuy: "Nothing to buy right now.",
    newItem: "New entry",
    addItem: "Add",
    itemText: "Entry",
    itemTextMissing: "Please enter something.",
    editItem: "Edit entry",
    itemStore: "Store (optional)",
    knownStores: "Stores used before",
    itemUrgency: "How soon?",
    urgencySoon: "soon",
    urgencySomeTime: "some time",
    removeItem: "Remove “{text}”",
    itemRemoved: "“{text}” was removed.",
    listEmpty: "Nothing open here.",
    doneItems: "Done ({count})",
    again: "Add again",
    againItem: "Add “{text}” again",
    turnIntoTask: "Turn into a task",
    taskFromList: "The task is for everybody in the household, like the list.",
    taskFromPrivate: "The task is only for you, like the list.",
    taskFromListNamed: "From the list “{name}”",
    toTask: "Go to the task",
    itemIsTask: "Is a task now",
    itemIsDoneTask: "Was done as a task",
    itemIsTrashedTask: "The task is in the trash",
    taskDateUnreadable:
      "This app cannot read the date, so the family would not get it. Please update the app, or choose a new date.",
    taskAssignedToSomeoneElse:
      "Somebody else takes care of this task. Take it on first, then you can make it private.",
    taskOutdated:
      "This task has changed in the meantime. Go back to the list and look at it again.",
    taskBecomesPrivate:
      "After saving, the others no longer see this task. Older versions of it stay in the history on their devices.",
    taskBecomesShared:
      "After saving, everybody in the household sees this task, also what was done of it so far.",
    repeat: "Repeat",
    repeatNever: "Never",
    repeatDays: "Daily",
    repeatWeeks: "Weekly",
    repeatMonths: "Monthly",
    repeatYears: "Yearly",
    repeatEveryDays: "Every how many days?",
    repeatEveryWeeks: "Every how many weeks?",
    repeatEveryMonths: "Every how many months?",
    repeatEveryYears: "Every how many years?",
    repeatOn: "On",
    everyDay: "every day",
    everyDays: "every {count} days",
    everyWeek: "every week on {days}",
    everyWeeks: "every {count} weeks on {days}",
    everyMonth: "every month",
    everyMonths: "every {count} months",
    everyYear: "every year",
    everyYears: "every {count} years",
    rhythmFrom: "{rhythm}, first on {day}",
    onlyThisOneMoves: "Only this one moves, the rhythm stays.",
    asks: "Is it a question?",
    asksNothing: "No, something to tick off",
    asksYesNo: "Yes or no",
    asksSize: "Whether a size still fits",
    afterYes: "After “Yes”",
    afterNo: "After “No”",
    afterNewSize: "After a new size",
    afterNewSizeHint:
      "Write {value} where the new size should stand, for example: Buy shoes in {value}.",
    answerYes: "Yes",
    answerNo: "No",
    answerFits: "Still fits",
    answerNewSize: "New size …",
    answersDiffer: "You have answered differently. What is right?",
    answerLeadsTo: "then: {titles}",
    latestSize: "The last one was {value}.",
    questionOutdated:
      "The question has changed meanwhile. This is what it is now.",
    unreadableQuestion:
      "A newer version of Mentalibra asks something here that this one cannot show. Please update.",
    sizeFromAnswer: "from an answer",
    taskSizeQuestionPrivate:
      "Everybody can see sizes. A private task cannot ask for one.",
    nextAdLower: "Lower the price",
    nextTitle: "What follows once it is done",
    nextOpen: "Plan what follows",
    nextHint:
      "Mentalibra counts from the day it is done and brings the next tasks in time.",
    nextTask: "Next task {number}",
    nextDayLater: "{days} day later",
    nextDaysLater: "{days} days later",
    nextEveryDay: ", then every day",
    nextThenEvery: ", then every {days} days",
    nextAfterDays: "Due how many days later?",
    nextEveryDays: "Comes back every … days (empty: only once)",
    nextEndsAfter: "Ends after … days (empty: no end)",
    nextEnding: "What ends then?",
    nextEndNothing: "Nothing",
    nextEndSeries: "This task does not come back",
    nextEndGroup: "Everything that came with it",
    nextAdd: "Add a next task",
    nextRemove: "Remove “{title}”",
    nextAd: "Use the template for a classified ad",
    nextAdTitle: "Put the ad online",
    nextAdSold: "Is it sold?",
    nextAdCheaper: "Lower the price?",
    nextAdExtend: "Extend the ad",
    taskTooManySteps:
      "At most five things can follow a task, and only two times in a row.",
    taskStepTitleUnusable:
      "Please give every next task a title of at most 200 characters.",
    taskStepDaysOutOfRange:
      "Please enter days up to 999 for the next tasks. The end must not come before the first time.",
    taskFollowsAnother:
      "This task follows another one or a birthday and stays as private or shared as that one.",
    taskNoWeekday: "Please choose at least one weekday.",
    taskEveryOutOfRange: "Please enter a number from 1 to 999.",
    taskDateOutOfRange: "There is no such date. Please choose an earlier one.",
    taskPrivate: "Only for me",
    taskPrivateHint: "Nobody else in the household sees this task.",
    taskNeedsPin:
      "Your private area is locked. Enter the app PIN, then the task is saved.",
    taskNotSaved:
      "The task could not be saved on this device. Check the free storage and try again.",
    tasksNotShown: "The tasks could not be shown. Please try again.",
    trash: "Trash",
    trashIntro: "Deleted tasks stay here until you bring them back.",
    backToTasks: "Back to the tasks",
    deleteTask: "Delete “{title}”",
    restoreTask: "Bring back “{title}”",
    bringBack: "Bring back",
    taskDeleted: "“{title}” is in the trash.",
    undo: "Undo",
    taskMissing:
      "This has changed in the meantime. The list is up to date now.",
    taskFilters: "Which tasks",
    filterMine: "Mine",
    filterAll: "All",
    filterPrivate: "Private",
    filterDone: "Done",
    completeTask: "“{title}” is done",
    reopenTask: "Reopen “{title}”",
    reopen: "Reopen",
    doneOn: "done {day}",
    doneOnBy: "done {day} by {name}",
    noTasks: "Nothing here right now.",
    routinesToday: "Your routines",
    runGoal: "Done by {time}",
    runExpected: "Then done by {time}",
    runSpare: "{minutes} minutes to spare",
    runFinished: "Done for today.",
    runSkipped: "Not today.",
    runNotShown: "The routine could not be shown. Please try again.",
    runBegin: "Begin: {title}",
    runNext: "Go on: {title}",
    runReopen: "Go on after all: {title}",
    runFinish: "Everything done",
    runMoreTime: "More time for “{title}”",
    runMore: "+{minutes} min",
    runUndo: "Undo “{title}”",
    runSkip: "Not today",
    stepLeftOut: "left out",
    birthdaysTitle: "Birthdays",
    birthdaysIntro:
      "Choose whose birthday goes into the calendar. Everybody in the household then sees the name and the date.",
    birthdaysKnown: "Your household knows these",
    birthdayIsAdded: "in the calendar",
    birthdaySomebodyElse: "Somebody else",
    birthdayName: "Name",
    birthdayDay: "Day",
    birthdayMonth: "Month",
    birthdayYear: "Year of birth (optional)",
    birthdayGift: "Gift",
    birthdayHasGift: "Remind us of a gift",
    birthdayHasGiftHint: "There will be a task every year before the birthday.",
    birthdayGiftDays: "How many days before?",
    birthdaysAdd: "Add to the calendar",
    birthdaysSaved: "It is in the calendar now.",
    birthdaysOpenCalendar: "Open the calendar",
    birthdayOf: "Birthday: {name}",
    giftFor: "Gift for {name}",
    birthdayNobodyChosen: "Please choose somebody or enter a name.",
    birthdayPersonMissing:
      "Somebody you chose does not belong to the household any more.",
    birthdayNameMissing: "Please enter a name.",
    birthdayNameTooLong: "This name is too long.",
    birthdayNoSuchDate: "There is no such day, or it is in the future.",
    birthdayLeadOutOfRange: "Please enter a number from 1 to 180.",
    birthdaysNotSaved: "That could not be saved.",
    birthdaysNotShown: "The birthdays could not be read.",
    sizesTitle: "Sizes",
    sizesIntro:
      "So that nobody has to ask in the shop. Everybody in the household sees them.",
    noSizes: "No sizes yet.",
    sizesNotShown: "The sizes could not be read.",
    newSize: "New size",
    sizePerson: "Whose size is it?",
    sizeKind: "What is it for?",
    sizeShoes: "Shoes",
    sizeClothes: "Clothes",
    sizeOther: "Something else",
    sizeLabel: "For example a helmet or gloves",
    sizeValue: "Size",
    sizeMeasuredOn: "Since when does it fit?",
    sizeSince: "since {day}",
    sizeRemove: "Remove size {value} ({kind}, {name})",
    sizeRemoved: "Size {value} was removed.",
    sizeNotSaved:
      "The size could not be saved on this device. Please check the free space and try again.",
    sizeMissing: "Somebody has already removed this size.",
    sizePersonMissing: "Please choose whose size it is.",
    sizeLabelMissing: "Please enter what it is for.",
    sizeLabelTooLong: "This has at most 40 characters.",
    sizeValueMissing: "Please enter the size.",
    sizeValueTooLong: "A size has at most 20 characters.",
    sizeDateInFuture: "Please choose a day that is not in the future.",
    weekPlanTitle: "Week plan",
    weekPlanIntro:
      "Made from your daily routines and shared events. Private ones never get into it.",
    planLook: "Look",
    planForChildren: "With large pictures",
    planForAdults: "Compact",
    planPersons: "For whom",
    planPersonsHint: "Without a choice it is for everybody.",
    planUnassigned: "Also what is for nobody in particular",
    planOneWeek: "Also single events of one week",
    planOneWeekHint:
      "Without it you see the usual week that comes back again and again.",
    planWeekOf: "A day of this week",
    planTimes: "Show times",
    planPrint: "Print",
    planPrintHint: "In the print dialog you can also save it as a PDF file.",
    planNotPrinted: "The print dialog could not be opened.",
    planChanged:
      'Something has changed in the meantime. Have a look at the plan and tap "Print" again.',
    planNotShown: "The week plan could not be shown. Please try again.",
    planMorning: "Morning",
    planAfternoon: "Afternoon",
    planEvening: "Evening",
    planEveryWeeks: "every {weeks} weeks",
    planMore: "and {count} more",
    planEmpty:
      "Nothing yet. Routines and shared events that come back every week show up here.",
    planNothing: "Nothing planned",
    planFor: "Week plan for {names}",
    planPreview: "The sheet",
    planPicturesHint: "Tap an entry to choose its picture.",
    planPicturesFrom: "Pictures: OpenMoji, CC BY-SA 4.0",
    symbolChoose: "Picture for {title}",
    symbolNone: "No picture",
    symbolNotSaved:
      "The picture could not be saved on this device. Check the free storage and try again.",
    symbolMissing:
      "This entry is not here any more. Maybe somebody deleted it or made it private.",
    symbolSchool: "School",
    symbolBag: "Pack the bag",
    symbolHomework: "Homework",
    symbolPlay: "Play",
    symbolPlayground: "Playground",
    symbolPuzzle: "Puzzles",
    symbolFootball: "Football",
    symbolSwimming: "Swimming",
    symbolRunning: "Sports",
    symbolCycling: "Cycling",
    symbolDancing: "Dancing",
    symbolRiding: "Riding",
    symbolMusic: "Music",
    symbolArt: "Painting",
    symbolRead: "Reading",
    symbolTelevision: "Television",
    symbolNature: "Nature",
    symbolDog: "Dog",
    symbolBreakfast: "Breakfast",
    symbolEat: "Meal",
    symbolCook: "Cooking",
    symbolShopping: "Shopping",
    symbolBroom: "Tidying up",
    symbolBath: "Bath",
    symbolShower: "Shower",
    symbolTeeth: "Brushing teeth",
    symbolSleep: "Sleeping",
    symbolDoctor: "Doctor",
    symbolDentist: "Dentist",
    symbolVisit: "Visit",
    symbolGrandparents: "Grandparents",
    symbolGift: "Party",
    symbolBus: "Bus",
    symbolCar: "Car",
    symbolWork: "Work",
    responsibilitiesTitle: "Responsibilities",
    responsibilitiesIntro:
      "What somebody takes care of for good. Remembering it and doing it can be two people.",
    responsibilityUpdateFirst:
      "Please update Mentalibra on all your devices first. Once there is a responsibility, older versions do not sync any more until they are updated.",
    newResponsibility: "New responsibility",
    noResponsibilities: "No responsibilities yet.",
    responsibilityTrash: "Deleted responsibilities",
    responsibilityTrashIntro:
      "Deleted responsibilities stay here until you bring them back. Their tasks come back with them.",
    backToResponsibilities: "All responsibilities",
    responsibilitiesNotShown:
      "The responsibilities could not be shown. Please try again.",
    responsibilityNotSaved:
      "The responsibility could not be saved on this device. Check the free storage and try again.",
    responsibilityMissing:
      "This responsibility is not here any more. Maybe somebody deleted it.",
    responsibilityChanged:
      "This has changed in the meantime. Please choose again.",
    responsibilityCannotAsk:
      "Mentalibra can ask one person at a time, and only somebody with a connected device. Please leave one part open and hand it over later.",
    responsibilityConflict:
      "Two of you have changed this at the same time. This is what counts now:",
    responsibilityName: "What is it about?",
    responsibilityTitleMissing: "Please enter what it is about.",
    responsibilityAsksFirst:
      "We ask first. Until there is an answer, that part stays open.",
    responsibilityTasks: "Open tasks",
    responsibilityDeleteTasks:
      "Its open tasks ({count}) vanish as well until you bring it back.",
    responsibilitiesOpen: "Still open",
    knowledge: "Good to know (optional)",
    knowledgeTitle: "Good to know",
    knowledgeHint:
      "Sizes, addresses, how it usually goes: whatever helps whoever takes over.",
    knowledgeTooLong: "This text has at most 4000 characters.",
    knowledgeOutdated:
      "Somebody has changed this text in the meantime. Your text is still above. Please add what is missing and save again. This is there now:",
    whoRemembers: "Who remembers it?",
    whoDoes: "Who does it?",
    iRemember: "You remember it",
    otherRemembers: "{name} remembers it",
    mentalibraRemembers: "Mentalibra remembers it",
    nobodyRemembers: "Still open who remembers it",
    iDo: "You do it",
    otherDoes: "{name} does it",
    nobodyDoes: "Still open who does it",
    remember: "Remembering it",
    do: "Doing it",
    rememberAndDo: "Remembering it and doing it",
    openTask: "{count} open task",
    openTasks: "{count} open tasks",
    forYou: "For you",
    offeredToMe: "{name} asks whether you would take this on: {parts}",
    askedOfMe: "{name} would like to take this over from you: {parts}",
    offerWaiting:
      "You have asked {name}: {parts}. Until there is an answer, everything stays as it is.",
    taskOfferedToMe: "{name} asks whether you would do this.",
    taskAskedOfMe: "{name} would like to do this for you.",
    taskOfferWaiting:
      "You have asked {name}. Until there is an answer, everything stays as it is.",
    taskOfferDeclined: "{name} would rather not right now.",
    offerUrgent: "It cannot wait",
    offerUrgentHint:
      "Then the question arrives as soon as the phone can be reached, but never in the quiet hours. Otherwise it waits for the next morning overview.",
    offerPending: "{name} was asked",
    offerPendingLong: "{name} was asked, no answer yet",
    offerUnanswered:
      "You have asked {name}: {parts}. No answer yet, so everything stays as it is.",
    taskOfferUnanswered:
      "You have asked {name}. No answer yet, so everything stays as it is.",
    openSince: "Open since {day}",
    followUpQuestion: "Should somebody take this off you?",
    followUpAsk: "Yes, ask somebody",
    followUpLater: "Later",
    followUpDone: "It is done",
    followUpDays: "After how many days should we ask how it is going?",
    followUpDaysHint:
      "Only whoever does it is asked, and the others do not hear of it.",
    followUpDaysOutOfRange: "Please enter 1 to 30 days.",
    reliefQuestion: "Who may be asked if you do not get round to it?",
    reliefNobody: "Nobody",
    reliefHint:
      "Only you see this. If a task has waited for long and you did not react, Mentalibra asks in your name whether this person takes it on this time.",
    reliefNotAllowed:
      "This has changed in the meantime. You see how it is now.",
    privateNotAvailable:
      "This device cannot keep that yet. Please open the private area with your PIN once, then try again.",
    offerDeclined: "{name} would rather not right now: {parts}",
    offerAccept: "I’ll do it",
    offerAgree: "Yes, gladly",
    offerDecline: "Not right now",
    offerDeclineNote: "A word about it (optional)",
    offerWithdraw: "Take back the question",
    offerRead: "Got it",
    offerOutdated: "This has changed in the meantime. You see how it is now.",
    offerLater:
      "Somebody has asked at the same time as you. Their question comes first.",
    offerNote: "A word about it (optional)",
    handOver: "Hand over",
    handOverWhat: "What is it about?",
    handOverTo: "Who takes it on?",
    handOverAsksFirst:
      "{name} is asked first. Until there is an answer, everything stays as it is.",
    handOverReplaces: "This replaces your earlier question.",
    handOverAsk: "Ask {name}",
    toMe: "I do",
    leaveOpen: "Leave it open",
    taskResponsibility: "Does it belong to a responsibility?",
    noResponsibility: "No",
    taskFollows: "{owner}. That is why nobody has to be chosen here.",
    routinesTitle: "Daily routines",
    routinesIntro:
      "A routine counts back from its goal and nudges you before the first step.",
    newRoutine: "New routine",
    routineEdit: "Edit routine",
    noRoutines: "No routines yet.",
    routineTrash: "Deleted routines",
    routineTrashIntro: "Deleted routines stay here until you bring them back.",
    backToRoutines: "All routines",
    routinesNotShown: "The routines could not be shown. Please try again.",
    routineNotSaved:
      "The routine could not be saved on this device. Check the free storage and try again.",
    routineMissing:
      "This routine is not here any more. Maybe somebody deleted it.",
    routineOutdated:
      "Somebody has changed this routine in the meantime. Go back and look at it again.",
    routineChanged:
      "This routine has changed in the meantime. The list is up to date now.",
    routineTemplatesIntro:
      "Choose what to begin with. You can change everything.",
    routineEmpty: "Empty routine",
    routineEvening: "Evening",
    routineMorning: "Morning",
    routinePickUp: "Pick up from school",
    routineHomework: "Homework",
    stepCook: "Cook",
    stepEat: "Eat",
    stepParentsBreak: "Break for the parents",
    stepTeeth: "Teeth and pyjamas",
    stepRead: "Read a story",
    stepWake: "Wake up",
    stepBreakfast: "Breakfast",
    stepTeethMorning: "Teeth and clothes",
    stepShoes: "Shoes and jacket",
    stepPackSnack: "Pack a snack",
    stepWay: "On the way",
    stepSnack: "Snack and rest",
    stepHomework: "Homework",
    stepPackBag: "Pack the school bag",
    routineName: "Name",
    routineTitleMissing: "Please enter a name.",
    routineGoal: "Done by",
    routineGoalMissing: "Please enter when it should be done.",
    routineTimeZone: "All times are those in {zone}.",
    routineSteps: "Steps",
    stepTitle: "Step",
    stepTitleMissing: "Please enter what each step is.",
    stepMinutes: "Minutes",
    minutesShort: "min",
    stepBreak: "Break",
    stepAdd: "Add a step",
    stepUp: "Move “{title}” up",
    stepDown: "Move “{title}” down",
    stepRemove: "Remove “{title}”",
    stepMinutesOutOfRange: "Each step takes between 1 and 240 minutes.",
    routineNoStep: "Please add at least one step.",
    routineTooManySteps: "A routine has at most 20 steps.",
    routineTooLong: "All steps together take at most 12 hours.",
    routineDays: "On these days",
    routineDaily: "Every day",
    routineMembers: "Who carries it out?",
    routineNoMember: "Please choose who carries it out.",
    routineLead: "Nudge before the first step",
    routineLeadNone: "When it begins",
    routineLeadHint:
      "Everybody who carries it out is nudged, also in the quiet hours.",
    routineHoldsBack: "Quiet while it runs",
    routineHoldsBackHint:
      "Your other reminders wait until it is over. Appointments that begin meanwhile still come through.",
    routineLeadOutOfRange: "The nudge comes at most 4 hours before.",
    routinePause: "Paused until and including (optional)",
    routinePausedUntil: "paused until {day}",
    routineTimes: "{start} to {goal}",
    routineDelete: "Delete",
    routineTwoVersions:
      "Two people changed the steps at the same time. Which ones do you want?",
    routineKeepThis: "Keep these",
    routineTakeThis: "Take these",
    routineLongerStep:
      "{title} usually takes about {minutes} minutes. Shall I plan more time for it? Then it begins at {start}.",
    routineLaterStart:
      "It usually begins at about {start}. Would {goal} suit you better as the goal?",
    routineSeeSuggestion: "Have a look",
    routineDecline: "No, thanks",
    routineUnreadable:
      "This routine cannot be read and does not remind you. Maybe it comes from a newer version of Mentalibra.",
    privateTasksLocked: "Your private area is locked.",
    groupStillOpen: "Still open",
    groupToday: "Today",
    groupThisWeek: "This week",
    groupLater: "Later",
    groupWithoutDate: "Without a date",
    taskFor: "for {names}",
    privateMark: "private",
    unreadableDue:
      "The date comes from a newer version of Mentalibra and cannot be shown here.",
    noticeAppUpdateNeeded:
      "Another device uses a newer version of Mentalibra. Please update Mentalibra on this device. Until then, it keeps what it has.",
    noticeInvalidChanges:
      "Changes from “{device}” do not fit your household and were not taken over. Everything on this device is still there.",
    noticeHistoryRepaired:
      "A device sent changes that contradict each other. Mentalibra has brought everything together again. This only happens if a changed app runs on a device. Check under “Devices” whether you know all of them.",
    noticeUnusableKey:
      "A key from or for “{device}” cannot be used. Syncing goes on. If you do not know this device, remove it under “Devices”.",
    noticeNewerEntries:
      "“{device}” uses a newer version of Mentalibra. Please update Mentalibra on this device. Until then, nothing is synced.",
    noticeManyEntries:
      "“{device}” changes your device list very often. If you do not know why, remove it under “Devices”.",
    noticeThisDeviceRemoved:
      "This device no longer belongs to your household. Everything on it is still there, but it does not sync any more.",
    noticeUnusableSheet:
      "Your recovery sheet does not work any more. Please create a new one as soon as you can.",
    noticeUnknownDevice: "unknown device",
    disputeTitle: "Which removal should count?",
    disputeIntro:
      "Devices of your household removed each other without knowing it. One of them may be lost or stolen. Until you answer, the devices named here take no part in the exchange, and a new recovery sheet does not work yet. Your answer is only for this device. The others ask too, so agree on one answer.",
    hasRemoved: "removed:",
    removalCounts: "This counts. The removed devices stay out.",
    removalDoesNotCount: "This does not count.",
    saveAnswer: "Save answer",
    answerSaved: "Answer saved.",
    answerNotSaved:
      "The answer could not be saved on this device. Check the free storage and try again.",
    disputeAnswers: "Removals that contradicted each other",
    disputeAnswersIntro:
      "These answers count on this device. It may have taken them over from the device that let it in. You can change them.",
    deviceSince: "since",
    droppedNotice:
      "no longer belongs to your household, because the device that let it in was removed. If you know it, set Mentalibra up again on it and add it under “Devices”.",
    devicesTitle: "Devices",
    thisDeviceMark: "this device",
    unknownMember: "unknown person",
    joinTitle: "Join a household",
    joinInstead:
      "Does your household already use Mentalibra on another device?",
    joinIntro:
      "On a device of the household, open “Devices” and create an invitation. Then type its code here.",
    invitationCode: "Invitation code",
    findInviter: "Find the other device",
    offerOwnDevice:
      "Found. The other device invites this one as another device of the same person. That person’s private area will be on both.",
    offerNewPerson:
      "Found. The other device invites you as a new person, with a private area of your own.",
    agreeOnlyIfExpected: "Only go on if that is what you expect.",
    askToJoin: "Ask to join",
    searchingInviter:
      "Looking for the other device … This can take half a minute.",
    askingInviter: "Asking the other device …",
    typeNumberThere: "Type this number on the other device:",
    waitingForConfirmation:
      "You can also read it out to the person who invited you. This page goes on by itself.",
    joiningHousehold: "You are joining “{household}” with {people}.",
    doesOtherDeviceConfirm:
      "Did the other device accept {number}, and does it say “{device} is in”?",
    otherDeviceConfirms: "Yes, it says so",
    otherDeviceDoesNot: "No",
    joinDeclined:
      "Nothing was saved on this device. If the other one lists a new device now, remove it there. Then create a new invitation.",
    otherDeviceFaster:
      "Another device was faster, or the invitation has ended. Create a new invitation to try again.",
    inviterUntrusted:
      "Something is wrong here, so this device broke off. Create a new invitation to try again.",
    invalidCode:
      "This code has a typo. Please compare it with the other device.",
    inviterNotReachable:
      "The other device was not found, or the invitation has expired. Check that both devices are online and Mentalibra is open on the other one, or create a new invitation. Both devices need the latest version of the app.",
    joinRejected:
      "The other device did not let this one in, or the connection broke. Create a new invitation to try again.",
    joinApproved:
      "This device now belongs to “{household}”. Choose an app PIN for it.",
    finishJoin: "Finish",
    finishingJoin: "Saving …",
    inviteOwnDevice: "Add my other device",
    newPersonName: "Name of the new person",
    invitePerson: "Invite person",
    formerMembersIntro:
      "Someone lost every device and has a new one? Invite them as the same person. Everything that was theirs is theirs again.",
    inviteFormerMember: "{name} is coming back",
    formerMemberUnavailable:
      "This person has a device by now or is no longer in the household.",
    isBackAgain: "Is back again",
    whoIsItToday: "Who is {name} today?",
    mergeMembersConfirm:
      "Everything of {former} (without a device) will belong to {name}. This cannot be undone.",
    mergeMembers: "Merge",
    membersMerged: "Done. Everything belongs to {name} now.",
    mergeMembersUnavailable:
      "This is not possible any more: something about the devices has changed. Please look again.",
    mergeMembersFailed: "This could not be saved. Please try again.",
    lostDeviceQuestion: "Is someone here twice?",
    lostDeviceHint:
      "Someone who lost a device can come back as a new person. Remove the lost device first. Then you can merge both here.",
    invitationTitle: "Invitation",
    invitationIntro:
      "On the new device, choose “Join a household” and type this code. Keep Mentalibra open here until the device asks.",
    qrCode: "Invitation as a QR code",
    invitationValid: "Valid until {time}, for one device.",
    ownDeviceAsks: "Your device “{device}” wants to join.",
    personAsks: "{person} wants to join with the device “{device}”.",
    confirmOnlyKnown:
      "Only confirm if this is the device you have just invited.",
    pinToShareArea:
      "Your other device gets your private area too. Your app PIN opens it.",
    numberOnOtherDevice: "Which number does it show?",
    readNumberYourself:
      "Read the number yourself or have the person read it out to you. Never type one that somebody else sent.",
    wrongNumber: "That is another number. Please look again.",
    wrongNumberLast:
      "That is another number. One try is left, then you need a new invitation.",
    tooManyTries:
      "The number was wrong three times, so the device was turned away. Create a new invitation to try again.",
    letIn: "Let in",
    turnAway: "Turn away",
    removeDevice: "Remove device",
    confirmDeviceRemoval: "Remove this device from the household?",
    removeDevices: "Remove {count} devices",
    ownCompanions:
      "Devices that joined through it and belong to the same person:",
    otherCompanions:
      "Devices of others that joined through it. Select those you do not know:",
    selectWholePerson: "Select all devices of this person",
    addedBy: "added by",
    devicesRemoved: "Devices removed.",
    deviceRemovalUnavailable:
      "Nothing was removed: one of the devices is already gone, or this device was removed itself.",
    cancelDeviceRemoval: "Cancel",
    deviceRemoved: "Device removed.",
    deviceRemovalFailed: "The device removal could not be saved.",
    deviceAdded: "“{device}” is in.",
    deviceAddedUnheard:
      "“{device}” is in the list, but it did not confirm the answer. If it does not show your household, remove it here and invite it again.",
    deviceAddedBefore:
      "“{device}” is in the list already. If it did not work there, remove it here first.",
    requestExpired:
      "The invitation has expired, so the device was turned away. Create a new one to try again.",
    requestOutdated:
      "This request does not wait any more. Nobody was let in just now. Create a new invitation if the device is not in the list.",
    deviceTurnedAway:
      "The device was turned away. Its invitation is no longer valid.",
    rejectionFailed:
      "The other device could not be turned away. Please try again.",
    deviceNotSaved:
      "The device could not be saved, so it was turned away. Check the free storage and create a new invitation.",
    deviceNotAllowed:
      "This device cannot let the other one in right now, or the invitation has expired. It was turned away. Create a new invitation or use another device of your household.",
    storageProblemTitle: "Your household cannot be opened",
    keystoreUnavailable:
      "The key that protects your household is not available from this device’s system. Restart the device and try again.",
    householdDamaged:
      "Files of your household on this device are missing or damaged.",
    unknownFormat:
      "Your household was saved by a newer version of Mentalibra. Please update the app.",
    nothingChanged: "Mentalibra has not deleted or changed anything.",
    tryAgain: "Try again",
    sheetTitle: "Recovery sheet",
    sheetPurpose:
      "The recovery sheet helps if nobody in your household can unlock the app anymore. Without it, your data would be lost for good.",
    sheetPaper: "It only exists on paper. Have a pen ready, or a printer.",
    createSheet: "Create recovery sheet",
    sheetHousehold: "Household",
    sheetNumber: "Sheet",
    sheetCreated: "Created on",
    sheetKeepSafe:
      "Keep this sheet like an important document. Together with a device of the household, it opens your family’s data.",
    sheetNotSaved:
      "Mentalibra does not save these digits. If you close the app before confirming the sheet, you will get a new one and this one is worthless.",
    sheetPrintNote:
      "When printing, your system may keep a temporary copy. Copying the digits by hand avoids that.",
    printSheet: "Print",
    sheetCopied: "I have the sheet on paper",
    testLineTitle: "Confirm the recovery sheet",
    testLineIntro:
      "Type one line from your paper. This makes sure that your sheet can be read.",
    testLine: "Line",
    lineTypo:
      "This line has a typo. Compare it with your paper digit by digit.",
    lineMismatch:
      "This line is from another sheet. Check the sheet number on your paper.",
    sheetNotAllowed:
      "This device cannot replace the recovery sheet right now. Use another device of your household.",
    sheetNotConfirmed:
      "The confirmation could not be saved on this device. Check the free storage and try again.",
    confirmSheet: "Confirm",
    showSheetAgain: "Show the sheet again",
    joinedPeople: "People in it:",
    joinOutdated:
      "This approval belongs to an earlier attempt. Nothing was saved. Please start again.",
    joinedWithSheet: "joined with the recovery sheet on",
    newSheet: "New recovery sheet",
    sheetJoinNotice:
      "Joined with the recovery sheet, without anybody confirming:",
    sheetReplaced:
      "Another device confirmed a new recovery sheet. The old one no longer works.",
    noticesRead: "Got it",
    newSheetAdvised:
      "Please make a new recovery sheet. A device was removed since the last one, and its person may still have a copy.",
    restoreTitle: "Restore with the recovery sheet",
    restoreIntro:
      "Type the five lines of your recovery sheet. A device of your household lets this one in, even while it is locked.",
    newestSheet: "Take the newest sheet.",
    restore: "Restore",
    linesTypo:
      "Some lines have typos. Compare the marked lines with your paper.",
    waitingForHousehold:
      "Waiting for a device of your household … Open Mentalibra on one of them, the PIN is not needed for this. This can take up to 20 minutes.",
    householdNotReachable:
      "No device of your household answered in time. Open Mentalibra on one of them, then try again here.",
    restoreNotReachable:
      "This device could not start waiting. Check the network, or whether another device is already waiting with this sheet.",
    backupTitle: "Backup",
    backupPurpose:
      "A backup brings your household back if all your devices are lost at once. It is encrypted. Your recovery sheet opens what you share.",
    backupNeverSaved: "This device has not made a backup yet.",
    backupLastSaved: "Last backup of this device:",
    backupOthersSaved: "Another device last made one on",
    backupFolder: "Folder:",
    backupChooseFolder: "Choose a folder",
    backupOtherFolder: "Choose another folder",
    backupFolderAdvice:
      "Choose a folder that is not only on this device, for example one that your cloud storage copies, or a USB stick. Mentalibra then saves there once a day if something changed.",
    backUpNow: "Back up now",
    backingUp: "Backing up …",
    backupNotHere:
      "Backups are made on the phones and Windows computers of your household. You can check one here.",
    backupNeedsSheet:
      "Backups need a recovery sheet from this version of the app. Please make a new one first.",
    backupNoSheet:
      "No backup was made, because your household has no recovery sheet that could open it.",
    backupFolderGone:
      "The folder cannot be found. Connect the drive again or choose another folder.",
    backupNoSpace: "There is not enough space in the folder.",
    backupNotWritable:
      "Mentalibra could not write to the folder. Choose another one.",
    backupTooLarge: "Your household has become too large for a backup.",
    backupCopyDamaged:
      "The new backup could not be read back correctly. The older ones are still there. Check the drive.",
    backupWouldNotOpen:
      "No backup was made, because it could not be opened later. The older ones are still there. Try it on another device.",
    backupNotShown: "The state of the backups could not be read.",
    backupFolderNotSaved:
      "The folder could not be remembered on this device. Check the free storage and try again.",
    backupCheck: "Check a backup",
    backupCheckIntro:
      "This shows whether your recovery sheet really opens the backup. Nothing is changed.",
    backupCheckPassed: "Your recovery sheet opens this backup.",
    backupFile: "Backup file",
    backupFileMissing: "Please choose the backup file.",
    backupSheetLines:
      "Type the five lines of the recovery sheet that was valid when the backup was made.",
    backupOpen: "Open the backup",
    backupOtherSheet:
      "The backup does not open with this recovery sheet. Take the sheet that was valid when the backup was made.",
    backupNoBackup: "This file is not a backup of Mentalibra.",
    backupNewerFormat:
      "A newer version of Mentalibra made this backup. Update the app first.",
    backupDamaged:
      "This backup is damaged or was not made by your household. Take another one.",
    backupNotRead: "The file could not be read. Please try again.",
    backupSavedAt: "Saved on",
    backupSavedBy: "Saved by",
    backupPeople: "People",
    backupDisputed:
      "When this backup was made, devices of your household had removed each other. Restore it only if you are sure that you can trust this device.",
    backupMayBeOutdated:
      "The app cannot tell whether there is a newer backup, or whether this device was removed later.",
    backupNotIncluded: "The vault is not in the backup yet.",
    backupGoodToKnow: "Good to know",
    backupSecondSheet:
      "If the sheet and your devices are lost in the same fire, no backup helps. Keep a second copy of the sheet somewhere else, for example with your grandparents.",
    backupOldSheet:
      "A new recovery sheet only protects new backups. If somebody else may have the old one, delete the old backups yourself, also from the bin of your cloud storage.",
    backupLostDevices:
      "Every device only deletes its own old backups. You can delete those of a lost device yourself.",
    sheetPerson: "Person",
    personalSheetTitle: "Private: your personal sheet",
    personalSheetPurpose:
      "Your personal sheet opens your private area in the backups. The recovery sheet of your household does not, so nobody else can read it.",
    createPersonalSheet: "Create personal sheet",
    newPersonalSheet: "New personal sheet",
    personalSheetKeepSafe:
      "Keep this sheet where only you can get it, apart from the recovery sheet. Whoever has it and a backup of your device reads your private entries.",
    personalSheetTest: "Confirm your personal sheet",
    personalSheetLocked:
      "Your private area is locked. Enter the app PIN to go on.",
    personalSheetElsewhere:
      "Do you have a personal sheet from another device already? Then open your private area on this device once.",
    privateNotBackedUp:
      "Your private area is not in the backup. For that you need a sheet of your own.",
    privateBackedUp:
      "Your private area is in the backup. Only your personal sheet {sheet} opens it.",
    privateBackedUpNext:
      "Your private area is not in the last backup yet. Open it once on this device, then back up. Only your personal sheet {sheet} opens it.",
    backupHasPrivatePart:
      "It also has the private area of {person}. Only their personal sheet opens it.",
    backupNoPrivatePart: "It has no private area.",
    backupOldPersonalSheet:
      "A personal sheet opens only the backups made for it. Keep an old one as long as there are such backups. Your other devices use a new sheet once your private area was open there.",
    privatePartTitle: "Your private area",
    privatePartIntro:
      "Type the five lines of your personal sheet, and your private entries come back too. Without them your private area starts empty. You can also fetch them later on the backup page.",
    privatePartOpen: "Open private area",
    recoverPrivate: "Fetch private entries from a file",
    recoverPrivateIntro:
      "Did you lose your devices or an entry? Your private tasks, events and lists come back from a backup made by a device of yours. What is here already stays as it is.",
    recoverPrivateSheet:
      "Type the five lines of the personal sheet that was valid when the backup was made.",
    recoverPrivateDate:
      "This backup is from {moment}. What you deleted since then comes back too.",
    recoverPrivateMissing:
      "There is no private area in this backup. Take one made by a device of your own.",
    recoverPrivateLocked:
      "Your private area is locked. Enter the app PIN to go on.",
    recoverPrivateOtherPerson:
      "This private area belongs to somebody else. Are you {name} and have joined again? Then first choose “Is back again” for {name} on the household page, and come back here.",
    recoverPrivateNow: "Fetch entries",
    recoverPrivateFailed: "The entries could not be saved. Please try again.",
    recoveredNothing: "Nothing was missing. Everything is here already.",
    recoveredOne: "One private entry is back.",
    recoveredCount: "{count} private entries are back.",
    recoveredNewSheet:
      "Your former personal sheet does not protect new backups. Create a new one now.",
    privatePartOpened: "Your private area comes back too.",
    privatePartOtherSheet:
      "Your private area does not open with this sheet. Take your personal sheet, not the recovery sheet, and the one that was valid when the backup was made.",
    privatePartMissing:
      "Your private area is not in this backup and starts empty. It can only be in backups made by a device of your own.",
    backupNotice:
      "No backup of your household is known from the last two weeks.",
    restoreQuestion:
      "Does Mentalibra still work on another device of your household? Then that device lets this one in, and nothing is lost.",
    restoreFromDevice: "Yes, on another device",
    restoreFromBackup: "No, restore from a backup",
    restoreBackupIntro:
      "You need the newest backup file and your recovery sheet. A new household is made with everything that is in the backup.",
    backupWho: "Who are you?",
    backupWhoMissing: "Please choose who you are.",
    backupOthersJoinAgain:
      "The other people are still shown, but have to join again with an invitation. Lost devices no longer have access.",
    backupOutdated:
      "The backup is no longer open. Nothing was saved. Please start again.",
    later: "Later",
  },
  de: {
    ...reminderTexts.de,
    night: "Gute Nacht",
    morning: "Guten Morgen",
    day: "Guten Tag",
    evening: "Guten Abend",
    nothingToday: "Heute steht nichts an.",
    todayNotShown:
      "„Heute“ konnte nicht angezeigt werden. Bitte noch einmal versuchen.",
    eventsToday: "Termine heute",
    dueToday: "Heute für dich",
    stillOpenToday: "Noch offen",
    unassignedToday: "Noch offen, wer",
    takeOn: "Übernehme ich",
    takeOnTask: "„{title}“ übernehmen",
    tomorrow: "Morgen",
    version: "Version",
    syncTest: "Abgleich-Test",
    syncTestIntro:
      "Test für Entwickler: gleicht einen Testeintrag mit einem anderen Gerät ab. Keine persönlichen Daten eingeben.",
    thisDevice: "Dieses Gerät",
    copy: "Kopieren",
    copied: "Kopiert",
    entry: "Testeintrag",
    save: "Speichern",
    otherDevice: "ID des anderen Geräts",
    syncNow: "Jetzt abgleichen",
    syncing: "Gleiche ab …",
    connectTime: "Verbunden nach",
    totalTime: "Abgeglichen nach",
    path: "Weg",
    pathDirect: "direkt",
    pathRelay: "über Relay",
    pathUnknown: "unbekannt",
    receivedChanges: "Änderungen erhalten",
    yes: "ja",
    no: "nein",
    changedByPeer: "Von einem anderen Gerät aktualisiert",
    reminderTest: "Erinnerungs-Test",
    reminderTestIntro:
      "Test für Entwickler: plant vier lokale Erinnerungen (2 Min., 30 Min., 8 Std., 24 Std.). Das Handy liegen lassen und notieren, wann jede ankommt.",
    allowNotifications: "Benachrichtigungen erlauben",
    notificationsBlocked: "Benachrichtigungen sind nicht erlaubt.",
    startTest: "Test starten",
    cancelTest: "Test abbrechen",
    plannedFor: "geplant für",
    statusWaiting: "wartet",
    statusDue: "fällig – Zeit der Benachrichtigung prüfen",
    statusMissing: "fehlt – von Android verworfen",
    reminderTitle: "Mentalibra-Testerinnerung",
    aiTest: "KI-Test",
    aiTestIntro:
      "Test für Entwickler: misst lokale Sprachmodelle und deutsche Spracherkennung auf diesem Gerät. Nichts verlässt das Gerät.",
    thisBuild: "Dieser Build",
    languageModel: "Sprachmodell",
    speechRecognition: "Spracherkennung",
    available: "verfügbar",
    notInBuild: "nicht in diesem Build",
    cpuThreads: "CPU-Threads",
    memoryUse: "Speicherverbrauch",
    models: "Modelle auf diesem Gerät",
    none: "keine",
    download: "Herunterladen",
    downloading: "Lade herunter …",
    attempt: "Versuch",
    spikeTests: "Entwickler-Tests",
    fitWindow: "30-s-Fenster an den Satz anpassen (schneller)",
    threadsShort: "Threads",
    window: "Fenster",
    retryIn: "neuer Versuch in",
    customModel: "Anderes Modell (https-URL und Dateiname)",
    model: "Modell",
    prompt: "Eingabe",
    maxTokens: "Max. Tokens",
    repeatFiveMinutes: "5 Minuten wiederholen (Akkutest)",
    run: "Starten",
    running: "Läuft …",
    loadTime: "Modell geladen in",
    promptSpeed: "Eingabe (Tokens/s)",
    generationSpeed: "Erzeugung (Tokens/s)",
    battery: "Akku",
    runs: "Durchläufe",
    record: "Aufnehmen",
    stop: "Stoppen und erkennen",
    heard: "Erkannt",
    errorRate: "Wortfehlerrate",
    realTime: "Zeit / Audiolänge",
    average: "Durchschnitt",
    scanTest: "Scan-Test",
    scanTestIntro:
      "Test für Entwickler: misst, wie schnell dieses Gerät ein Dokument auf einem Foto findet. Es wird nichts gespeichert oder gesendet.",
    runBenchmark: "20 Bilder messen",
    measuring: "Messe …",
    perFrame: "Pro Bild (min / Median / max)",
    pickPhoto: "Foto ausprobieren",
    documentArea: "Dokumentfläche",
    noDocument: "Kein Dokument gefunden",
    back: "Zurück",
    setupTitle: "Haushalt gründen",
    setupIntro:
      "Alles, was du eingibst, bleibt verschlüsselt auf deinen eigenen Geräten.",
    householdName: "Name des Haushalts",
    memberName: "Dein Name",
    deviceName: "Name dieses Geräts",
    newPin: "App-PIN, mindestens 6 Ziffern",
    repeatPin: "App-PIN wiederholen",
    nameMissing: "Bitte einen Namen eingeben.",
    pinTooShort: "Die App-PIN braucht mindestens 6 Ziffern.",
    pinsDiffer:
      "Die beiden Eingaben sind verschieden. Bitte die App-PIN noch einmal eingeben.",
    createHousehold: "Haushalt gründen",
    creatingHousehold: "Haushalt wird gegründet …",
    householdNotSaved:
      "Der Haushalt konnte auf diesem Gerät nicht gespeichert werden. Prüfe den freien Speicherplatz und versuche es noch einmal.",
    unlockTitle: "Mentalibra entsperren",
    pin: "App-PIN",
    unlock: "Entsperren",
    unlocking: "Wird entsperrt …",
    wrongPin:
      "Das ist nicht die richtige App-PIN. Bitte versuche es noch einmal.",
    waitSeconds:
      "Zu viele falsche Versuche. Bitte warte {seconds} Sekunden und versuche es dann noch einmal.",
    attemptNotSaved:
      "Der Versuch ließ sich auf diesem Gerät nicht speichern. Bitte versuche es noch einmal.",
    privateTitle: "Privater Bereich",
    vaultTitle: "Tresor",
    vaultIntro:
      "Der Tresor bleibt gesperrt, wenn jemand Zugriff auf deine entsperrte App oder deinen offenen privaten Bereich hat. Er bleibt auf diesem Gerät.",
    vaultPasswordAdvice:
      "Wähle vier zufällige Wörter für dein Tresorpasswort. Verwende dafür nicht deine App-PIN.",
    vaultNewPassword: "Tresorpasswort, mindestens 12 Zeichen",
    vaultPassword: "Tresorpasswort",
    vaultPasswordTooShort: "Gib mindestens 12 Zeichen ein.",
    vaultLoss:
      "Ich verstehe, dass ich alle Tresorinhalte verliere, wenn ich das Passwort vergesse oder dieses Gerät verliere.",
    vaultConfirmLoss:
      "Bestätige, dass du weißt, wann die Tresorinhalte verloren gehen.",
    vaultPrivateLocked:
      "Öffne deinen privaten Bereich, um den Tresor zu nutzen.",
    vaultAlreadyExists: "Auf diesem Gerät gibt es bereits einen Tresor.",
    vaultSetUp: "Tresor anlegen",
    vaultUnlock: "Tresor öffnen",
    vaultOpen:
      "Der Tresor ist offen. Er sperrt sich nach einer Minute ohne Eingabe oder wenn du die App verlässt.",
    vaultWrongPassword: "Dieses Passwort öffnet den Tresor nicht.",
    vaultSaveFailed:
      "Der Tresor konnte auf diesem Gerät nicht gespeichert werden.",
    vaultReadFailed: "Der Tresor konnte auf diesem Gerät nicht gelesen werden.",
    vaultLockFailed:
      "Der Tresor konnte nicht gesperrt werden. Versuch es erneut.",
    vaultLocking: "Tresor wird gesperrt …",
    privateOpen:
      "Dein privater Bereich ist offen. Hier erscheinen bald deine privaten Einträge. Er sperrt sich nach 5 Minuten ohne Eingabe und sobald du die App verlässt.",
    privateLocked:
      "Dein privater Bereich ist gesperrt. Deine App-PIN öffnet ihn.",
    openPrivate: "Öffnen",
    opening: "Wird geöffnet …",
    lockNow: "Jetzt sperren",
    mainPages: "Hauptseiten",
    todayTab: "Heute",
    tasksTitle: "Aufgaben",
    calendarTitle: "Kalender",
    calendarNotShown: "Der Kalender konnte nicht gelesen werden.",
    calendarView: "Was der Kalender zeigt",
    viewWeek: "Woche",
    viewMonth: "Monat",
    pageBefore: "Früher",
    pageAfter: "Später",
    newEvent: "Neuer Termin",
    editEvent: "Termin bearbeiten",
    eventTrash: "Gelöschte Termine",
    eventTrashIntro: "Gelöschte Termine bleiben hier, bis du sie zurückholst.",
    backToCalendar: "Zurück zum Kalender",
    eventMissing:
      "Diesen Termin gibt es nicht mehr, oder jemand hat ihn geändert.",
    eventBlockMissing:
      "Der Termin ist gespeichert, aber die anderen sehen noch nicht, dass du belegt bist. Bitte öffne ihn und speichere noch einmal.",
    eventOutdated:
      "Jemand hat diesen Termin inzwischen geändert. Bitte geh zurück und sieh ihn dir erst an.",
    eventTimeMissing: "Bitte gib an, wann er beginnt und endet.",
    eventNeedsPin:
      "Dieser Termin gehört in deinen privaten Bereich. Deine App-PIN öffnet ihn, dann wird der Termin gespeichert.",
    eventAllDaysChange:
      "Dieser Termin wiederholt sich. Was du hier änderst, gilt für alle seine Tage, auch für vergangene.",
    eventTitle: "Was ist es?",
    eventPlace: "Ort (freiwillig)",
    eventPlaceTooLong: "Bitte kürze den Ort auf 200 Zeichen.",
    eventWholeDay: "Ganztägig",
    eventStart: "Beginnt am",
    eventStartTime: "um",
    eventEnd: "Endet am",
    eventEndTime: "um",
    eventEndBeforeStart: "Er endet, bevor er beginnt. Bitte prüfe die Zeiten.",
    eventTimeZone: "Das sind die Uhrzeiten in {place}.",
    eventLastDate: "Letzter Tag (freiwillig)",
    eventLastDateBeforeStart: "Der letzte Tag liegt vor dem ersten.",
    eventSeriesGoesOn:
      "Die Reihe geht später anders weiter. Der letzte Tag muss davor liegen.",
    eventTooLongToRepeat:
      "Ein Termin, der sich wiederholt, darf höchstens 31 Tage dauern.",
    eventVisibility: "Was sehen die anderen?",
    eventShared: "Alles",
    eventSharedHint: "Alle im Haushalt sehen ihn und können ihn ändern.",
    eventBusyOnly: "Nur dass ich belegt bin",
    eventBusyOnlyHint:
      "Sie sehen deinen Namen und wann, und nur den Grund, den du wählst.",
    eventPrivate: "Nichts",
    eventPrivateHint: "Nur du siehst ihn, mit deiner App-PIN.",
    eventWasShared:
      "Die anderen wissen vielleicht schon, was es war. Ihre Geräte haben es gesehen.",
    eventRevealsTimeZone:
      "Damit jeder Tag stimmt, erfahren die Geräte der anderen auch die Zeitzone ({place}).",
    eventPersons: "Um wen geht es? (freiwillig)",
    eventUnknownDays:
      "Dieser Termin wiederholt sich auf eine Weise, die diese App nicht kennt. Nur der erste Tag wird gezeigt.",
    eventUntil: "bis {day}",
    scopeOfEdit: "Was möchtest du ändern?",
    scopeOfDelete: "Was möchtest du löschen?",
    scopeOnlyThis: "Nur dieser Termin",
    scopeFromHereOn: "Dieser und alle folgenden",
    scopeAll: "Die ganze Reihe",
    scopeFrom: "ab {day}",
    scopeFromUntil: "{day} bis {last}",
    eventRestChanges:
      "Was du hier änderst, gilt ab diesem Tag. Wer den Termin sieht, kannst du danach für die ganze Reihe ändern.",
    eventChangedDaysStay: "Einzeln geänderte Tage bleiben, wie sie sind.",
    eventRestDeleted: "„{title}“ findet ab {day} nicht mehr statt.",
    deleteChosen: "Löschen",
    eventDayDeleted: "„{title}“ fällt am {day} aus.",
    seriesDeleted:
      "„{title}“ liegt mit allen Tagen im Papierkorb. Soll er nur enden, hole ihn zurück und wähle „Dieser und alle folgenden“.",
    wholeDay: "ganztägig",
    busyOnlyMark: "andere sehen „{reason}“",
    busyShort: "belegt",
    busyReason: "Was sehen sie als Grund?",
    busyNoReason: "Keinen, nur „belegt“",
    busyWork: "Arbeit",
    busyDoctor: "Arzttermin",
    busySport: "Sport",
    busyTravel: "Unterwegs",
    busyMeeting: "Treffen",
    busyTitle: "Der Titel",
    busyOther: "Ein anderer Grund",
    busyTitleHint:
      "Alle im Haushalt sehen den Titel. Er bleibt auch in der Vorgeschichte auf ihren Geräten.",
    you: "Du",
    busyMe: "Du bist belegt",
    busyPerson: "{name} ist belegt",
    somebody: "Jemand",
    noEvents: "Keine Termine",
    oneEvent: "1 Termin",
    countEvents: "{count} Termine",
    emptyWeek: "In dieser Woche ist nichts geplant.",
    untitledEvent: "ohne Titel",
    fromFeed: "aus {name}, nur lesen",
    feedsTitle: "Kalenderabos",
    feedsNotShown: "Die Kalenderabos konnten nicht gelesen werden.",
    feedsIntro:
      "Schulferien, Schließtage oder Vereinstermine, die es als Link gibt. Alle im Haushalt sehen sie, außer sie sind nur für dich, und niemand kann sie ändern.",
    noFeeds: "Noch kein Kalender abonniert.",
    newFeed: "Kalender abonnieren",
    editFeed: "Abo ändern",
    feedLink: "Link zum Kalender",
    feedLinkHint:
      "Er endet oft auf .ics und kann einen Schlüssel enthalten. Die App bewahrt ihn verschlüsselt auf und zeigt ihn nicht wieder an.",
    feedNewLink: "Neuer Link (freiwillig)",
    feedNewLinkHint: "Lass das Feld leer, wenn der Link bleiben soll.",
    feedLook: "Kalender ansehen",
    feedLooking: "Wird geladen …",
    feedSubscribe: "Abonnieren",
    feedEmpty: "In diesem Kalender steht gerade nichts.",
    feedNext: "Als Nächstes: {title}, {day}",
    feedNothingAhead: "Keiner davon steht noch bevor.",
    feedName: "Name",
    feedReminds: "An diese Termine erinnern",
    feedRemindsHint: "Sonst stehen sie nur im Kalender.",
    feedPrivate: "Nur für mich",
    feedPrivateHint:
      "Niemand sonst im Haushalt sieht diesen Kalender und seine Termine, auch nicht, dass du belegt bist.",
    feedIsPrivate:
      "Dieser Kalender ist nur für dich. Um ihn zu teilen, entferne ihn und abonniere ihn neu.",
    feedIsShared:
      "Alle im Haushalt sehen diesen Kalender. Um ihn nur für dich zu haben, entferne ihn und abonniere ihn neu.",
    feedNeedsPin:
      "Dein privater Bereich ist zu. Gib die App-PIN ein, dann wird der Kalender gespeichert.",
    feedsLocked:
      "Kalender nur für dich erscheinen, sobald dein privater Bereich offen ist.",
    feedNameMissing: "Bitte gib einen Namen ein.",
    feedNameTooLong: "Dieser Name ist zu lang.",
    feedAlreadyThere: "Diesen Kalender hat dein Haushalt schon.",
    feedTooMany: "Mehr Kalender kann diese App in einem Haushalt nicht führen.",
    feedMissing: "Jemand hat dieses Abo inzwischen entfernt.",
    feedNotSaved:
      "Das hat nicht geklappt. Prüfe die Verbindung und den freien Speicher und versuche es noch einmal.",
    feedRemove: "Entfernen",
    feedRemovePrivateQuestion:
      "Diesen Kalender und alle seine Termine entfernen? Um ihn zurückzuholen, brauchst du den Link.",
    feedRemoveQuestion:
      "Diesen Kalender und alle seine Termine für alle entfernen? Um ihn zurückzuholen, brauchst du den Link.",
    serverNotReachable:
      "Der Server ist gerade nicht erreichbar. Prüfe den Link und die Verbindung.",
    serverWrongPassword: "Der Server nimmt das Passwort nicht an.",
    serverNotSecure:
      "Die Verbindung ist nicht verschlüsselt. Der Link muss mit https:// oder webcal:// beginnen.",
    serverAddressNotAllowed:
      "Das ist kein Link zu einem Kalender im Internet. Er muss mit https:// oder webcal:// beginnen.",
    serverTooLarge: "Dieser Kalender ist zu groß für diese App.",
    serverUnreadable:
      "Unter diesem Link liegt kein Kalender, den die App lesen kann.",
    serverRefused:
      "Der Server gibt den Kalender nicht heraus ({status}). Vielleicht hat sich der Link geändert.",
    wakeTitle: "Änderungen schneller sehen",
    wakeIntro:
      "Mentalibra gleicht etwa alle 15 Minuten ab. Mit der freien App ntfy geht es in Sekunden.",
    wakePrivacy:
      "ntfy erfährt nur, dass es etwas Neues gibt, nicht was. Der Server von ntfy sieht, wann dieses Handy geweckt wird und von welcher Internetadresse aus.",
    wakeOff: "Aus. Dieses Handy schaut etwa alle 15 Minuten nach Neuem.",
    wakeRegistering:
      "Fast fertig: ntfy muss noch antworten. Dauert das länger, öffne ntfy einmal.",
    wakeOn: "An. Neues von deinen anderen Geräten ist in Sekunden da.",
    wakeAppMissing:
      "Die App, die dieses Handy geweckt hat, ist nicht mehr da. Bis du eine andere wählst, schaut es etwa alle 15 Minuten nach Neuem.",
    wakeAppGone: "Diese App ist nicht mehr installiert.",
    wakeNotShown: "Das konnte nicht gelesen werden.",
    wakeNotSaved:
      "Das konnte nicht gespeichert werden. Bitte versuche es noch einmal.",
    wakeTurnOn: "Mit {app} einschalten",
    wakeTurnOff: "Ausschalten",
    ntfyAtFDroid: "ntfy bei F-Droid",
    ntfyAtGooglePlay: "ntfy bei Google Play",
    wakeLater: "Später",
    wakeContinue: "Weiter",
    backgroundTitle: "Im Hintergrund",
    backgroundIntro:
      "Deine Geräte teilen sich diese Arbeit. Ein Rechner am Strom geht vor, ein Handy springt für ihn ein.",
    backgroundNotShown: "Das konnte nicht gelesen werden.",
    noJobs: "Im Hintergrund ist nichts zu tun.",
    jobUnnamed: "Etwas anderes",
    jobUnknownKind:
      "Diese Arbeit kennt nur eine neuere Version von Mentalibra.",
    jobWaitsForPower: "Wartet auf ein Gerät am Strom.",
    jobNeverDone: "Noch nicht abgerufen",
    jobLastDone: "Zuletzt abgerufen: {time}",
    jobNext: "Nächstes Mal: {time}",
    jobSoon: "Nächstes Mal: bald",
    jobNow: "Jetzt abrufen",
    jobRunning: "Wird abgerufen …",
    oneEventUnreadable:
      "Ein Termin war nicht lesbar. Die übrigen sind auf dem neuesten Stand.",
    eventsUnreadable:
      "{count} Termine waren nicht lesbar. Die übrigen sind auf dem neuesten Stand.",
    listsTitle: "Listen",
    moreTitle: "Mehr",
    settingsTitle: "Einstellungen",
    settingsNotShown:
      "Die Einstellungen konnten nicht angezeigt werden. Bitte versuche es noch einmal.",
    settingsNotSaved:
      "Die Einstellungen konnten auf diesem Gerät nicht gespeichert werden. Prüfe den freien Speicher und versuche es noch einmal.",
    settingsSaved: "Gespeichert.",
    timeMissing: "Bitte gib alle Uhrzeiten an.",
    remindersNotAllowed:
      "Benachrichtigungen sind auf diesem Gerät nicht erlaubt, deshalb kommt keine Erinnerung an.",
    remindersInexact:
      "Dieses Gerät erlaubt keine genauen Wecker. Erinnerungen können einige Minuten später kommen.",
    remindAtTime: "Zur Uhrzeit erinnern",
    remindAtTimeHint: "An deine Aufgaben und Termine mit Uhrzeit.",
    eventLead: "Vor einem Termin",
    leadNone: "zum Beginn",
    leadOutOfRange: "Höchstens 12 Stunden vorher sind möglich.",
    morningSummaryHint:
      "Was der Tag bringt. Steht nichts an, kommt auch nichts.",
    summaryTime: "Uhrzeit der Morgenübersicht",
    summaryInQuietHours: "Um diese Zeit ist noch Ruhezeit.",
    useTime: "{time} nehmen",
    quietHours: "Ruhezeit",
    quietHoursHint:
      "In dieser Zeit kommt nichts. Sind beide Uhrzeiten gleich, gibt es keine.",
    quietFrom: "Von",
    quietUntil: "Bis",
    remindHere: "Auf diesem Gerät erinnern",
    remindHereHint:
      "Alles andere gilt für alle deine Geräte. Am Rechner kommen Erinnerungen nur, solange Mentalibra läuft.",
    autostartTitle: "Ohne Fenster",
    autostart: "Mit Windows starten",
    autostartHint:
      "Mentalibra startet dann beim Anmelden ohne Fenster und läuft neben der Uhr weiter, wenn du es schließt. Privates bleibt gesperrt.",
    autostartNotSaved: "Windows hat die Änderung nicht erlaubt.",
    autostartOffer:
      "Soll Mentalibra beim Anmelden mitstarten? Dann kommen Termine und Erinnerungen auch an, wenn kein Fenster offen ist.",
    autostartAccept: "Ja, mit Windows starten",
    autostartDecline: "Nein, danke",
    updates: "Aktualisierungen",
    updateReady: "Neue Version bereit: {version}",
    updateAvailable: "Neue Version: {version}",
    upToDate: "Mentalibra ist aktuell.",
    updateNotSupported:
      "Diese Version aktualisiert sich nicht selbst. Sie ist keine veröffentlichte Version.",
    updateNotReachable:
      "Die Aktualisierung konnte nicht geladen werden. Bitte prüfe die Verbindung und versuche es später noch einmal.",
    updateNotGenuine:
      "Was als Aktualisierung angeboten wurde, stammt nicht vom Mentalibra-Projekt. Es wurde nichts installiert.",
    updateNotInstalled: "Die Aktualisierung konnte nicht installiert werden.",
    updateNotAllowed:
      "Android muss Mentalibra zuerst erlauben, eigene Aktualisierungen zu installieren. Schalte das ein, komm zurück und tippe noch einmal auf „Installieren“.",
    updateOpenTwice:
      "Mentalibra ist zweimal geöffnet. Schließe das andere Fenster und versuche es noch einmal.",
    installUpdate: "Installieren",
    installingUpdate: "Wird installiert …",
    updateAutomatically: "Automatisch aktualisieren",
    updateAutomaticallyHint:
      "Lädt neue Versionen im WLAN und installiert sie, während Mentalibra geschlossen ist.",
    checkForUpdates: "Jetzt prüfen",
    checkingForUpdates: "Wird geprüft …",
    lastUpdateCheck: "zuletzt geprüft",
    testReminderHint:
      "Zeigt, ob Erinnerungen hier ankommen. Den Bildschirm kannst du ausschalten.",
    sendTestReminder: "In einer Minute erinnern",
    testReminderScheduled: "Die Testerinnerung kommt in einer Minute.",
    testReminderFailed:
      "Die Testerinnerung konnte nicht gestellt werden. Bitte versuche es noch einmal.",
    remindersPrivacy:
      "Private Einträge erscheinen nur mit ihrer Uhrzeit, nie mit ihrem Titel.",
    householdTitle: "Haushalt",
    caredForPersons: "Versorgte Personen",
    caredForPersonsIntro:
      "Menschen, um die ihr euch kümmert, zum Beispiel Kinder. Sie haben hier kein eigenes Gerät. Alle Mitglieder können sie sehen und ändern.",
    addCaredForPerson: "Person hinzufügen",
    personName: "Name",
    birthDate: "Geburtsdatum (freiwillig)",
    birthDateInFuture:
      "Dieses Datum liegt in der Zukunft. Lass es leer, wenn du es noch nicht kennst.",
    personNotSaved:
      "Die Person konnte auf diesem Gerät nicht gespeichert werden. Prüfe den freien Speicherplatz und versuche es noch einmal.",
    edit: "Bearbeiten",
    cancel: "Abbrechen",
    discard: "Verwerfen",
    discardInput: "Deine Eingaben sind noch nicht gespeichert.",
    me: "du",
    oneDevice: "1 Gerät",
    deviceCount: "{count} Geräte",
    householdNotShown:
      "Der Haushalt konnte nicht angezeigt werden. Bitte versuche es noch einmal.",
    openPrivateArea: "Privaten Bereich öffnen",
    lockPrivateNow: "Privaten Bereich sperren",
    newTask: "Neue Aufgabe",
    taskTitle: "Was ist zu tun?",
    taskTitleMissing: "Bitte eingeben, was zu tun ist.",
    taskTitleTooLong: "Bitte höchstens 200 Zeichen verwenden.",
    taskDate: "Datum (freiwillig)",
    seasonOpen: "Rechtzeitig vor einer Jahreszeit",
    season: "Vor welcher Jahreszeit?",
    seasonNone: "Bitte wählen",
    seasonSpring: "Frühling (ab 1. März)",
    seasonSummer: "Sommer (ab 1. Juni)",
    seasonAutumn: "Herbst (ab 1. September)",
    seasonWinter: "Winter (ab 1. Dezember)",
    seasonMonths: "Wie viele Monate vorher?",
    seasonHint:
      "Das trägt das Datum ein, und die Aufgabe kommt jedes Jahr wieder. Beides kannst du ändern.",
    seasonFailed:
      "Gerade ließ sich kein Datum vorschlagen. Wähle es bitte selbst.",
    taskTime: "Uhrzeit (freiwillig)",
    taskNotes: "Notizen",
    taskNotesField: "Was ist schon bekannt? Auch Links. (freiwillig)",
    taskNotesTooLong: "Bitte höchstens 4000 Zeichen für die Notizen verwenden.",
    taskCannotAsk:
      "Das geht gerade nicht. Entweder kümmert sich jemand anderes darum, oder es gibt kein Gerät, auf dem die Frage ankommt.",
    linkLeadsTo: "Dieser Link führt zu",
    openInBrowser: "Im Browser öffnen",
    linkNotOpened: "Der Link konnte nicht geöffnet werden.",
    taskAssignee: "Wer kümmert sich?",
    nobodyYet: "Noch offen, wer",
    assignTask: "Ändern, wer sich um „{title}“ kümmert",
    assignScope: "Für wie lange?",
    onlyThisTime: "Nur dieses Mal",
    fromNowOn: "Ab jetzt immer",
    onlyThisTimeBy: "{name} (nur dieses Mal)",
    taskPersons: "Für wen ist es? (freiwillig)",
    editTask: "„{title}“ bearbeiten",
    editTaskTitle: "Aufgabe bearbeiten",
    taskElsewhere:
      "Aus diesem Eintrag wurde schon eine Aufgabe, und die liegt inzwischen im anderen Bereich. Bitte bearbeite sie dort.",
    listsNotShown:
      "Die Listen konnten nicht angezeigt werden. Bitte versuche es noch einmal.",
    newList: "Neue Liste",
    renameList: "Liste umbenennen",
    rename: "Umbenennen",
    resetList: "Noch einmal benutzen",
    listWasReset: "Alles ist wieder offen.",
    copyList: "Liste kopieren",
    copyListIntro:
      "Du bekommst eine neue Liste mit denselben Einträgen, alle offen. Diese hier bleibt, wie sie ist.",
    listTooLongToCopy: "Diese Liste ist zu lang zum Kopieren.",
    deleteList: "Liste löschen",
    listName: "Name",
    listNameMissing: "Bitte gib einen Namen ein.",
    textTooLong: "Bitte nimm höchstens 200 Zeichen.",
    listKind: "Was für eine Liste?",
    listTopic: "Themenliste",
    listTopicHint: "Ideen, Packen, Merkzettel",
    listShopping: "Einkaufsliste",
    listShoppingHint: "Mit Läden und dem, was bald gebraucht wird",
    listPrivateHint:
      "Niemand sonst im Haushalt sieht diese Liste. Das lässt sich später nicht ändern.",
    listNeedsPin:
      "Dein privater Bereich ist zu. Gib die App-PIN ein, dann wird die Liste gespeichert.",
    listNotSaved:
      "Das konnte auf diesem Gerät nicht gespeichert werden. Prüfe den freien Speicher und versuche es noch einmal.",
    listMissing:
      "Diese Liste ist nicht mehr da. Vielleicht hat sie jemand gelöscht.",
    itemMissing:
      "Das hat sich inzwischen geändert. Die Liste ist jetzt aktuell.",
    listTrash: "Gelöschte Listen",
    listTrashIntro:
      "Gelöschte Listen bleiben mit allen Einträgen hier, bis du sie zurückholst.",
    backToLists: "Alle Listen",
    noLists: "Noch keine Listen.",
    goShopping: "Einkaufen gehen",
    shoppingTitle: "Einkaufen",
    whichStore: "Welcher Laden",
    allStores: "Alle",
    anyStore: "Egal wo",
    nothingToBuy: "Gerade ist nichts einzukaufen.",
    newItem: "Neuer Eintrag",
    addItem: "Hinzufügen",
    itemText: "Eintrag",
    itemTextMissing: "Bitte gib etwas ein.",
    editItem: "Eintrag bearbeiten",
    itemStore: "Laden (freiwillig)",
    knownStores: "Schon benutzte Läden",
    itemUrgency: "Wie bald?",
    urgencySoon: "bald",
    urgencySomeTime: "irgendwann",
    removeItem: "„{text}“ entfernen",
    itemRemoved: "„{text}“ wurde entfernt.",
    listEmpty: "Hier ist nichts offen.",
    doneItems: "Erledigt ({count})",
    again: "Noch einmal",
    againItem: "„{text}“ noch einmal",
    turnIntoTask: "Zur Aufgabe machen",
    taskFromList: "Die Aufgabe ist für alle im Haushalt, wie die Liste.",
    taskFromPrivate: "Die Aufgabe ist nur für dich, wie die Liste.",
    taskFromListNamed: "Aus der Liste „{name}“",
    toTask: "Zur Aufgabe",
    itemIsTask: "Ist jetzt eine Aufgabe",
    itemIsDoneTask: "Wurde als Aufgabe erledigt",
    itemIsTrashedTask: "Die Aufgabe liegt im Papierkorb",
    taskDateUnreadable:
      "Diese App kann das Datum nicht lesen, die Familie bekäme die Aufgabe ohne Datum. Bitte aktualisiere die App oder wähle ein neues Datum.",
    taskAssignedToSomeoneElse:
      "Um diese Aufgabe kümmert sich jemand anderes. Übernimm sie erst, dann kannst du sie privat machen.",
    taskOutdated:
      "Diese Aufgabe hat sich inzwischen geändert. Geh zurück zur Liste und sieh sie dir noch einmal an.",
    taskBecomesPrivate:
      "Nach dem Speichern sehen die anderen diese Aufgabe nicht mehr. Ältere Fassungen bleiben im Verlauf auf ihren Geräten.",
    taskBecomesShared:
      "Nach dem Speichern sehen alle im Haushalt diese Aufgabe, auch was davon schon erledigt ist.",
    repeat: "Wiederholen",
    repeatNever: "Nie",
    repeatDays: "Täglich",
    repeatWeeks: "Wöchentlich",
    repeatMonths: "Monatlich",
    repeatYears: "Jährlich",
    repeatEveryDays: "Alle wie viele Tage?",
    repeatEveryWeeks: "Alle wie viele Wochen?",
    repeatEveryMonths: "Alle wie viele Monate?",
    repeatEveryYears: "Alle wie viele Jahre?",
    repeatOn: "Am",
    everyDay: "jeden Tag",
    everyDays: "alle {count} Tage",
    everyWeek: "jede Woche am {days}",
    everyWeeks: "alle {count} Wochen am {days}",
    everyMonth: "jeden Monat",
    everyMonths: "alle {count} Monate",
    everyYear: "jedes Jahr",
    everyYears: "alle {count} Jahre",
    rhythmFrom: "{rhythm}, zuerst am {day}",
    onlyThisOneMoves: "Nur dieses Mal wird verschoben, der Rhythmus bleibt.",
    asks: "Ist es eine Frage?",
    asksNothing: "Nein, etwas zum Abhaken",
    asksYesNo: "Ja oder Nein",
    asksSize: "Ob eine Größe noch passt",
    afterYes: "Nach „Ja“",
    afterNo: "Nach „Nein“",
    afterNewSize: "Nach einer neuen Größe",
    afterNewSizeHint:
      "Schreib {value} dorthin, wo die neue Größe stehen soll, zum Beispiel: Schuhe in {value} besorgen.",
    answerYes: "Ja",
    answerNo: "Nein",
    answerFits: "Passt noch",
    answerNewSize: "Neue Größe …",
    answersDiffer: "Ihr habt verschieden geantwortet. Was stimmt?",
    answerLeadsTo: "danach: {titles}",
    latestSize: "Zuletzt war es {value}.",
    questionOutdated:
      "Die Frage hat sich inzwischen geändert. So lautet sie jetzt.",
    unreadableQuestion:
      "Hier fragt eine neuere Fassung von Mentalibra etwas, das diese nicht zeigen kann. Bitte aktualisiere sie.",
    sizeFromAnswer: "aus einer Antwort",
    taskSizeQuestionPrivate:
      "Größen sehen alle. Eine private Aufgabe kann nicht danach fragen.",
    nextAdLower: "Preis senken",
    nextTitle: "Was nach dem Erledigen folgt",
    nextOpen: "Planen, was danach folgt",
    nextHint:
      "Mentalibra zählt ab dem Tag, an dem es erledigt ist, und bringt die nächsten Aufgaben rechtzeitig.",
    nextTask: "Nächste Aufgabe {number}",
    nextDayLater: "{days} Tag danach",
    nextDaysLater: "{days} Tage danach",
    nextEveryDay: ", dann jeden Tag",
    nextThenEvery: ", dann alle {days} Tage",
    nextAfterDays: "Wie viele Tage danach fällig?",
    nextEveryDays: "Kommt alle … Tage wieder (leer: nur einmal)",
    nextEndsAfter: "Endet nach … Tagen (leer: kein Ende)",
    nextEnding: "Was endet dann?",
    nextEndNothing: "Nichts",
    nextEndSeries: "Diese Aufgabe kommt nicht wieder",
    nextEndGroup: "Alles, was damit kam",
    nextAdd: "Nächste Aufgabe hinzufügen",
    nextRemove: "„{title}“ entfernen",
    nextAd: "Vorlage für eine Kleinanzeige nehmen",
    nextAdTitle: "Anzeige einstellen",
    nextAdSold: "Ist es verkauft?",
    nextAdCheaper: "Preis senken?",
    nextAdExtend: "Anzeige verlängern",
    taskTooManySteps:
      "Auf eine Aufgabe können höchstens fünf Dinge folgen, und das nur zweimal hintereinander.",
    taskStepTitleUnusable:
      "Bitte gib jeder nächsten Aufgabe einen Titel mit höchstens 200 Zeichen.",
    taskStepDaysOutOfRange:
      "Bitte gib bei den nächsten Aufgaben höchstens 999 Tage an. Das Ende darf nicht vor dem ersten Mal liegen.",
    taskFollowsAnother:
      "Diese Aufgabe gehört zu einer anderen oder zu einem Geburtstag und bleibt so privat oder geteilt wie dort.",
    taskNoWeekday: "Bitte wähle mindestens einen Wochentag.",
    taskEveryOutOfRange: "Bitte eine Zahl von 1 bis 999 eingeben.",
    taskDateOutOfRange: "Dieses Datum gibt es nicht. Bitte wähle ein früheres.",
    taskPrivate: "Nur für mich",
    taskPrivateHint: "Niemand sonst im Haushalt sieht diese Aufgabe.",
    taskNeedsPin:
      "Dein privater Bereich ist zu. Gib die App-PIN ein, dann wird die Aufgabe gespeichert.",
    taskNotSaved:
      "Die Aufgabe konnte auf diesem Gerät nicht gespeichert werden. Prüfe den freien Speicherplatz und versuche es noch einmal.",
    tasksNotShown:
      "Die Aufgaben konnten nicht angezeigt werden. Bitte versuche es noch einmal.",
    trash: "Papierkorb",
    trashIntro: "Gelöschte Aufgaben bleiben hier, bis du sie zurückholst.",
    backToTasks: "Zurück zu den Aufgaben",
    deleteTask: "„{title}“ löschen",
    restoreTask: "„{title}“ zurückholen",
    bringBack: "Zurückholen",
    taskDeleted: "„{title}“ liegt im Papierkorb.",
    undo: "Rückgängig",
    taskMissing:
      "Das hat sich inzwischen geändert. Die Liste ist jetzt aktuell.",
    taskFilters: "Welche Aufgaben",
    filterMine: "Meine",
    filterAll: "Alle",
    filterPrivate: "Privat",
    filterDone: "Erledigt",
    completeTask: "„{title}“ ist erledigt",
    reopenTask: "„{title}“ wieder öffnen",
    reopen: "Wieder öffnen",
    doneOn: "erledigt {day}",
    doneOnBy: "erledigt {day} von {name}",
    noTasks: "Hier ist gerade nichts.",
    routinesToday: "Deine Abläufe",
    runGoal: "Fertig um {time}",
    runExpected: "Dann fertig um {time}",
    runSpare: "{minutes} Minuten Luft",
    runFinished: "Für heute geschafft.",
    runSkipped: "Heute nicht.",
    runNotShown:
      "Der Ablauf konnte nicht angezeigt werden. Bitte versuche es noch einmal.",
    runBegin: "Los: {title}",
    runNext: "Weiter: {title}",
    runReopen: "Doch weiter: {title}",
    runFinish: "Alles fertig",
    runMoreTime: "Mehr Zeit für „{title}“",
    runMore: "+{minutes} Min.",
    runUndo: "„{title}“ zurücknehmen",
    runSkip: "Heute nicht",
    stepLeftOut: "ausgelassen",
    birthdaysTitle: "Geburtstage",
    birthdaysIntro:
      "Wähle aus, wessen Geburtstag in den Kalender kommt. Name und Datum sehen dann alle im Haushalt.",
    birthdaysKnown: "Diese kennt euer Haushalt schon",
    birthdayIsAdded: "steht im Kalender",
    birthdaySomebodyElse: "Jemand anderes",
    birthdayName: "Name",
    birthdayDay: "Tag",
    birthdayMonth: "Monat",
    birthdayYear: "Geburtsjahr (freiwillig)",
    birthdayGift: "Geschenk",
    birthdayHasGift: "An ein Geschenk erinnern",
    birthdayHasGiftHint:
      "Jedes Jahr gibt es vor dem Geburtstag eine Aufgabe dafür.",
    birthdayGiftDays: "Wie viele Tage vorher?",
    birthdaysAdd: "In den Kalender",
    birthdaysSaved: "Das steht jetzt im Kalender.",
    birthdaysOpenCalendar: "Kalender öffnen",
    birthdayOf: "Geburtstag: {name}",
    giftFor: "Geschenk für {name}",
    birthdayNobodyChosen: "Bitte wähle jemanden aus oder gib einen Namen ein.",
    birthdayPersonMissing:
      "Jemand, den du ausgewählt hast, gehört nicht mehr zum Haushalt.",
    birthdayNameMissing: "Bitte gib einen Namen ein.",
    birthdayNameTooLong: "Dieser Name ist zu lang.",
    birthdayNoSuchDate:
      "Diesen Tag gibt es nicht, oder er liegt in der Zukunft.",
    birthdayLeadOutOfRange: "Bitte gib eine Zahl von 1 bis 180 ein.",
    birthdaysNotSaved: "Das ließ sich nicht speichern.",
    birthdaysNotShown: "Die Geburtstage ließen sich nicht lesen.",
    sizesTitle: "Größen",
    sizesIntro:
      "Damit im Laden niemand nachfragen muss. Alle im Haushalt sehen sie.",
    noSizes: "Noch keine Größen.",
    sizesNotShown: "Die Größen ließen sich nicht lesen.",
    newSize: "Neue Größe",
    sizePerson: "Wessen Größe ist es?",
    sizeKind: "Wofür ist sie?",
    sizeShoes: "Schuhe",
    sizeClothes: "Kleidung",
    sizeOther: "Etwas anderes",
    sizeLabel: "Zum Beispiel Helm oder Handschuhe",
    sizeValue: "Größe",
    sizeMeasuredOn: "Seit wann passt sie?",
    sizeSince: "seit {day}",
    sizeRemove: "Größe {value} entfernen ({kind}, {name})",
    sizeRemoved: "Größe {value} ist entfernt.",
    sizeNotSaved:
      "Die Größe konnte auf diesem Gerät nicht gespeichert werden. Prüfe den freien Speicherplatz und versuche es noch einmal.",
    sizeMissing: "Diese Größe hat schon jemand entfernt.",
    sizePersonMissing: "Bitte wähle, wessen Größe es ist.",
    sizeLabelMissing: "Bitte gib ein, wofür sie ist.",
    sizeLabelTooLong: "Das hat höchstens 40 Zeichen.",
    sizeValueMissing: "Bitte gib die Größe ein.",
    sizeValueTooLong: "Eine Größe hat höchstens 20 Zeichen.",
    sizeDateInFuture: "Bitte wähle einen Tag, der nicht in der Zukunft liegt.",
    weekPlanTitle: "Wochenplan",
    weekPlanIntro:
      "Entsteht aus euren Tagesabläufen und geteilten Terminen. Private stehen nie darauf.",
    planLook: "Aussehen",
    planForChildren: "Mit großen Bildern",
    planForAdults: "Kompakt",
    planPersons: "Für wen",
    planPersonsHint: "Ohne Auswahl gilt er für alle.",
    planUnassigned: "Auch, was für niemand Bestimmtes ist",
    planOneWeek: "Auch einmalige Termine einer Woche",
    planOneWeekHint:
      "Ohne das siehst du die feste Woche, die immer wiederkommt.",
    planWeekOf: "Ein Tag dieser Woche",
    planTimes: "Uhrzeiten zeigen",
    planPrint: "Drucken",
    planPrintHint: "Im Druckdialog kannst du ihn auch als PDF-Datei speichern.",
    planNotPrinted: "Der Druckdialog ließ sich nicht öffnen.",
    planChanged:
      "Inzwischen hat sich etwas geändert. Schau dir den Plan an und tippe noch einmal auf „Drucken“.",
    planNotShown:
      "Der Wochenplan konnte nicht angezeigt werden. Bitte versuche es noch einmal.",
    planMorning: "Morgen",
    planAfternoon: "Nachmittag",
    planEvening: "Abend",
    planEveryWeeks: "alle {weeks} Wochen",
    planMore: "und {count} weitere",
    planEmpty:
      "Noch nichts da. Hier erscheinen Abläufe und geteilte Termine, die jede Woche wiederkommen.",
    planNothing: "Nichts geplant",
    planFor: "Wochenplan für {names}",
    planPreview: "Das Blatt",
    planPicturesHint: "Tippe auf einen Eintrag, um sein Bild auszusuchen.",
    planPicturesFrom: "Bilder: OpenMoji, CC BY-SA 4.0",
    symbolChoose: "Bild für {title}",
    symbolNone: "Kein Bild",
    symbolNotSaved:
      "Das Bild konnte auf diesem Gerät nicht gespeichert werden. Prüfe den freien Speicher und versuche es noch einmal.",
    symbolMissing:
      "Diesen Eintrag gibt es nicht mehr. Vielleicht hat ihn jemand gelöscht oder auf privat gestellt.",
    symbolSchool: "Schule",
    symbolBag: "Tasche packen",
    symbolHomework: "Hausaufgaben",
    symbolPlay: "Spielen",
    symbolPlayground: "Spielplatz",
    symbolPuzzle: "Puzzeln",
    symbolFootball: "Fußball",
    symbolSwimming: "Schwimmen",
    symbolRunning: "Sport",
    symbolCycling: "Radfahren",
    symbolDancing: "Tanzen",
    symbolRiding: "Reiten",
    symbolMusic: "Musik",
    symbolArt: "Malen",
    symbolRead: "Lesen",
    symbolTelevision: "Fernsehen",
    symbolNature: "Natur",
    symbolDog: "Hund",
    symbolBreakfast: "Frühstück",
    symbolEat: "Essen",
    symbolCook: "Kochen",
    symbolShopping: "Einkaufen",
    symbolBroom: "Aufräumen",
    symbolBath: "Baden",
    symbolShower: "Duschen",
    symbolTeeth: "Zähne putzen",
    symbolSleep: "Schlafen",
    symbolDoctor: "Arzt",
    symbolDentist: "Zahnarzt",
    symbolVisit: "Besuch",
    symbolGrandparents: "Großeltern",
    symbolGift: "Feier",
    symbolBus: "Bus",
    symbolCar: "Auto",
    symbolWork: "Arbeit",
    // Long for a phone, so it says where it can be split.
    responsibilitiesTitle: "Zuständig\u00ADkeiten",
    responsibilitiesIntro:
      "Worum sich jemand dauerhaft kümmert. Daran denken und Erledigen können zwei Personen sein.",
    responsibilityUpdateFirst:
      "Bitte aktualisiert Mentalibra zuerst auf allen Geräten. Sobald es eine Zuständigkeit gibt, gleichen ältere Versionen erst nach dem Update wieder ab.",
    newResponsibility: "Neue Zuständigkeit",
    noResponsibilities: "Noch keine Zuständigkeiten.",
    responsibilityTrash: "Gelöschte Zuständig\u00ADkeiten",
    responsibilityTrashIntro:
      "Gelöschte Zuständigkeiten bleiben hier, bis du sie zurückholst. Ihre Aufgaben kommen dann mit zurück.",
    backToResponsibilities: "Alle Zuständigkeiten",
    responsibilitiesNotShown:
      "Die Zuständigkeiten ließen sich nicht anzeigen. Bitte versuche es noch einmal.",
    responsibilityNotSaved:
      "Die Zuständigkeit ließ sich auf diesem Gerät nicht speichern. Prüfe den freien Speicher und versuche es noch einmal.",
    responsibilityMissing:
      "Diese Zuständigkeit gibt es nicht mehr. Vielleicht hat sie jemand gelöscht.",
    responsibilityChanged:
      "Hier hat sich inzwischen etwas geändert. Bitte wähle noch einmal.",
    responsibilityCannotAsk:
      "Mentalibra kann nur eine Person auf einmal fragen, und nur jemanden mit einem verbundenen Gerät. Lass bitte einen Teil offen und übergib ihn später.",
    responsibilityConflict: "Ihr habt das gleichzeitig geändert. Jetzt gilt:",
    responsibilityName: "Worum geht es?",
    responsibilityTitleMissing: "Bitte eingeben, worum es geht.",
    responsibilityAsksFirst:
      "Wir fragen erst nach. Bis zur Antwort bleibt dieser Teil offen.",
    responsibilityTasks: "Offene Aufgaben",
    responsibilityDeleteTasks:
      "Auch ihre offenen Aufgaben ({count}) verschwinden, bis du sie zurückholst.",
    responsibilitiesOpen: "Noch offen",
    knowledge: "Gut zu wissen (freiwillig)",
    knowledgeTitle: "Gut zu wissen",
    knowledgeHint:
      "Größen, Adressen, wie es meistens läuft: alles, was beim Übernehmen hilft.",
    knowledgeTooLong: "Dieser Text hat höchstens 4000 Zeichen.",
    knowledgeOutdated:
      "Jemand hat diesen Text inzwischen geändert. Dein Text steht noch oben. Ergänze bitte, was fehlt, und speichere noch einmal. Das steht jetzt dort:",
    whoRemembers: "Wer denkt daran?",
    whoDoes: "Wer erledigt es?",
    iRemember: "Du denkst daran",
    otherRemembers: "{name} denkt daran",
    mentalibraRemembers: "Mentalibra denkt daran",
    nobodyRemembers: "Noch offen, wer daran denkt",
    iDo: "Du erledigst es",
    otherDoes: "{name} erledigt es",
    nobodyDoes: "Noch offen, wer es erledigt",
    remember: "Daran denken",
    do: "Erledigen",
    rememberAndDo: "Daran denken und erledigen",
    openTask: "{count} offene Aufgabe",
    openTasks: "{count} offene Aufgaben",
    forYou: "Für dich",
    offeredToMe: "{name} fragt, ob du das übernimmst: {parts}",
    askedOfMe: "{name} möchte das von dir übernehmen: {parts}",
    offerWaiting:
      "Du hast {name} gefragt: {parts}. Bis zur Antwort bleibt alles, wie es ist.",
    taskOfferedToMe: "{name} fragt, ob du das machst.",
    taskAskedOfMe: "{name} möchte dir das abnehmen.",
    taskOfferWaiting:
      "Du hast {name} gefragt. Bis zur Antwort bleibt alles, wie es ist.",
    taskOfferDeclined: "{name} sagt gerade nein.",
    offerUrgent: "Es eilt",
    offerUrgentHint:
      "Dann kommt die Frage an, sobald das Handy erreichbar ist, aber nie in der Ruhezeit. Sonst wartet sie auf die nächste Morgenübersicht.",
    offerPending: "{name} ist gefragt",
    offerPendingLong: "{name} ist gefragt, noch keine Antwort",
    offerUnanswered:
      "Du hast {name} gefragt: {parts}. Noch keine Antwort, deshalb bleibt alles, wie es ist.",
    taskOfferUnanswered:
      "Du hast {name} gefragt. Noch keine Antwort, deshalb bleibt alles, wie es ist.",
    openSince: "Offen seit {day}",
    followUpQuestion: "Soll dich dabei jemand entlasten?",
    followUpAsk: "Ja, jemanden bitten",
    followUpLater: "Später",
    followUpDone: "Hat sich erledigt",
    followUpDays: "Nach wie vielen Tagen sollen wir nachfragen?",
    followUpDaysHint:
      "Gefragt wird nur, wer es erledigt. Die anderen erfahren nichts davon.",
    followUpDaysOutOfRange: "Bitte gib 1 bis 30 Tage ein.",
    reliefQuestion: "Wer darf gefragt werden, wenn du nicht dazu kommst?",
    reliefNobody: "Niemand",
    reliefHint:
      "Das siehst nur du. Liegt eine Aufgabe lange und du reagierst nicht, fragt Mentalibra diese Person in deinem Namen, ob sie dieses Mal übernimmt.",
    reliefNotAllowed:
      "Hier hat sich inzwischen etwas geändert. Du siehst jetzt den neuen Stand.",
    privateNotAvailable:
      "Dieses Gerät kann sich das noch nicht merken. Öffne bitte einmal den privaten Bereich mit deiner PIN und versuche es dann noch einmal.",
    offerDeclined: "{name} sagt gerade nein: {parts}",
    offerAccept: "Mache ich",
    offerAgree: "Ja, gern",
    offerDecline: "Gerade nicht",
    offerDeclineNote: "Ein Satz dazu (freiwillig)",
    offerWithdraw: "Frage zurücknehmen",
    offerRead: "Verstanden",
    offerOutdated:
      "Hier hat sich inzwischen etwas geändert. Du siehst jetzt den neuen Stand.",
    offerLater:
      "Jemand hat gleichzeitig mit dir gefragt. Diese Frage kommt zuerst dran.",
    offerNote: "Ein Satz dazu (freiwillig)",
    handOver: "Übergeben",
    handOverWhat: "Worum geht es?",
    handOverTo: "Wer übernimmt?",
    handOverAsksFirst:
      "{name} wird erst gefragt. Bis zur Antwort bleibt alles, wie es ist.",
    handOverReplaces: "Das ersetzt deine frühere Frage.",
    handOverAsk: "{name} fragen",
    toMe: "Ich",
    leaveOpen: "Offen lassen",
    taskResponsibility: "Gehört sie zu einer Zuständigkeit?",
    noResponsibility: "Nein",
    taskFollows: "{owner}. Deshalb muss hier niemand ausgewählt werden.",
    routinesTitle: "Tagesabläufe",
    routinesIntro:
      "Ein Ablauf rechnet vom Ziel rückwärts und stupst dich vor dem ersten Schritt an.",
    newRoutine: "Neuer Ablauf",
    routineEdit: "Ablauf bearbeiten",
    noRoutines: "Noch keine Abläufe.",
    routineTrash: "Gelöschte Abläufe",
    routineTrashIntro:
      "Gelöschte Abläufe bleiben hier, bis du sie zurückholst.",
    backToRoutines: "Alle Abläufe",
    routinesNotShown:
      "Die Abläufe konnten nicht angezeigt werden. Bitte versuche es noch einmal.",
    routineNotSaved:
      "Der Ablauf konnte auf diesem Gerät nicht gespeichert werden. Prüfe den freien Speicher und versuche es noch einmal.",
    routineMissing:
      "Dieser Ablauf ist nicht mehr da. Vielleicht hat ihn jemand gelöscht.",
    routineOutdated:
      "Jemand hat diesen Ablauf inzwischen geändert. Geh zurück und sieh ihn dir noch einmal an.",
    routineChanged:
      "Dieser Ablauf hat sich inzwischen geändert. Die Liste ist jetzt aktuell.",
    routineTemplatesIntro:
      "Womit möchtest du anfangen? Du kannst alles ändern.",
    routineEmpty: "Leerer Ablauf",
    routineEvening: "Abend",
    routineMorning: "Morgen",
    routinePickUp: "Von der Schule abholen",
    routineHomework: "Hausaufgaben",
    stepCook: "Kochen",
    stepEat: "Essen",
    stepParentsBreak: "Pause der Eltern",
    stepTeeth: "Zähne und Schlafanzug",
    stepRead: "Vorlesen",
    stepWake: "Aufwachen",
    stepBreakfast: "Frühstück",
    stepTeethMorning: "Zähne und Anziehen",
    stepShoes: "Schuhe und Jacke",
    stepPackSnack: "Snack einpacken",
    stepWay: "Hinweg",
    stepSnack: "Snack und Ausruhen",
    stepHomework: "Hausaufgaben",
    stepPackBag: "Schultasche packen",
    routineName: "Name",
    routineTitleMissing: "Bitte einen Namen eingeben.",
    routineGoal: "Fertig um",
    routineGoalMissing: "Bitte eingeben, wann alles fertig sein soll.",
    routineTimeZone: "Alle Zeiten gelten in {zone}.",
    routineSteps: "Schritte",
    stepTitle: "Schritt",
    stepTitleMissing: "Bitte bei jedem Schritt eingeben, was zu tun ist.",
    stepMinutes: "Minuten",
    minutesShort: "Min.",
    stepBreak: "Pause",
    stepAdd: "Schritt hinzufügen",
    stepUp: "„{title}“ nach oben",
    stepDown: "„{title}“ nach unten",
    stepRemove: "„{title}“ entfernen",
    stepMinutesOutOfRange: "Jeder Schritt dauert 1 bis 240 Minuten.",
    routineNoStep: "Bitte mindestens einen Schritt hinzufügen.",
    routineTooManySteps: "Ein Ablauf hat höchstens 20 Schritte.",
    routineTooLong: "Alle Schritte zusammen dauern höchstens 12 Stunden.",
    routineDays: "An diesen Tagen",
    routineDaily: "Jeden Tag",
    routineMembers: "Wer führt ihn durch?",
    routineNoMember: "Bitte auswählen, wer ihn durchführt.",
    routineLead: "Anstupsen vor dem ersten Schritt",
    routineLeadNone: "Wenn er beginnt",
    routineLeadHint:
      "Wer den Ablauf durchführt, wird angestupst, auch in der Ruhezeit.",
    routineHoldsBack: "Ruhe, solange er läuft",
    routineHoldsBackHint:
      "Deine anderen Erinnerungen warten, bis er vorbei ist. Termine, die währenddessen beginnen, kommen trotzdem.",
    routineLeadOutOfRange: "Angestupst wird höchstens 4 Stunden vorher.",
    routinePause: "Pausiert bis einschließlich (freiwillig)",
    routinePausedUntil: "pausiert bis {day}",
    routineTimes: "{start} bis {goal}",
    routineDelete: "Löschen",
    routineTwoVersions:
      "Zwei Personen haben die Schritte gleichzeitig geändert. Welche sollen gelten?",
    routineKeepThis: "Diese behalten",
    routineTakeThis: "Diese übernehmen",
    routineLongerStep:
      "{title} dauert meist etwa {minutes} Minuten. Soll ich dafür mehr Zeit einplanen? Dann geht es um {start} los.",
    routineLaterStart:
      "Meist geht es gegen {start} los. Passt euch {goal} als Ziel besser?",
    routineSeeSuggestion: "Ansehen",
    routineDecline: "Nein danke",
    routineUnreadable:
      "Dieser Ablauf ist nicht lesbar und erinnert nicht. Vielleicht stammt er aus einer neueren Version von Mentalibra.",
    privateTasksLocked: "Dein privater Bereich ist zu.",
    groupStillOpen: "Noch offen",
    groupToday: "Heute",
    groupThisWeek: "Diese Woche",
    groupLater: "Später",
    groupWithoutDate: "Ohne Datum",
    taskFor: "für {names}",
    privateMark: "privat",
    unreadableDue:
      "Das Datum stammt aus einer neueren Fassung von Mentalibra und lässt sich hier nicht anzeigen.",
    noticeAppUpdateNeeded:
      "Ein anderes Gerät nutzt eine neuere Version von Mentalibra. Bitte aktualisiere Mentalibra auf diesem Gerät. Bis dahin behält es seinen Stand.",
    noticeInvalidChanges:
      "Änderungen von „{device}“ passen nicht zu eurem Haushalt und wurden nicht übernommen. Auf diesem Gerät ist noch alles da.",
    noticeHistoryRepaired:
      "Ein Gerät hat widersprüchliche Änderungen verschickt. Mentalibra hat alles wieder zusammengeführt. Das passiert nur, wenn auf einem Gerät eine veränderte App läuft. Schau unter „Geräte“ nach, ob du alle kennst.",
    noticeUnusableKey:
      "Ein Schlüssel von oder für „{device}“ ist nicht nutzbar. Der Abgleich läuft weiter. Falls du dieses Gerät nicht kennst, entferne es unter „Geräte“.",
    noticeNewerEntries:
      "„{device}“ nutzt eine neuere Version von Mentalibra. Bitte aktualisiere Mentalibra auf diesem Gerät. Bis dahin wird nichts abgeglichen.",
    noticeManyEntries:
      "„{device}“ ändert eure Geräteliste sehr oft. Falls du nicht weißt, warum, entferne es unter „Geräte“.",
    noticeThisDeviceRemoved:
      "Dieses Gerät gehört nicht mehr zum Haushalt. Auf ihm ist noch alles da, aber es gleicht nicht mehr ab.",
    noticeUnusableSheet:
      "Euer Notfallblatt funktioniert nicht mehr. Erstelle bitte bald ein neues.",
    noticeUnknownDevice: "unbekanntes Gerät",
    disputeTitle: "Welches Entfernen soll gelten?",
    disputeIntro:
      "Geräte eures Haushalts haben sich gegenseitig entfernt, ohne voneinander zu wissen. Vielleicht ist eines davon verloren oder gestohlen. Bis du antwortest, nehmen die hier genannten Geräte nicht am Abgleich teil, und ein neues Notfallblatt funktioniert noch nicht. Deine Antwort gilt nur auf diesem Gerät. Die anderen fragen auch, einigt euch also auf eine Antwort.",
    hasRemoved: "hat entfernt:",
    removalCounts: "Das gilt. Die entfernten Geräte bleiben draußen.",
    removalDoesNotCount: "Das gilt nicht.",
    saveAnswer: "Antwort speichern",
    answerSaved: "Antwort gespeichert.",
    answerNotSaved:
      "Die Antwort konnte auf diesem Gerät nicht gespeichert werden. Prüfe den freien Speicherplatz und versuch es erneut.",
    disputeAnswers: "Widersprüchliches Entfernen",
    disputeAnswersIntro:
      "Diese Antworten gelten auf diesem Gerät. Vielleicht hat es sie von dem Gerät übernommen, das es aufgenommen hat. Du kannst sie ändern.",
    deviceSince: "seit",
    droppedNotice:
      "gehört nicht mehr zu eurem Haushalt, weil das Gerät entfernt wurde, das es aufgenommen hat. Wenn du es kennst, richte Mentalibra dort neu ein und füge es unter „Geräte“ wieder hinzu.",
    devicesTitle: "Geräte",
    thisDeviceMark: "dieses Gerät",
    unknownMember: "unbekannte Person",
    joinTitle: "Haushalt beitreten",
    joinInstead:
      "Nutzt dein Haushalt Mentalibra schon auf einem anderen Gerät?",
    joinIntro:
      "Öffne auf einem Gerät des Haushalts „Geräte“ und erstelle eine Einladung. Tippe dann ihren Code hier ein.",
    invitationCode: "Einladungscode",
    findInviter: "Anderes Gerät suchen",
    offerOwnDevice:
      "Gefunden. Das andere Gerät lädt dieses als weiteres Gerät derselben Person ein. Der private Bereich dieser Person liegt dann auf beiden.",
    offerNewPerson:
      "Gefunden. Das andere Gerät lädt dich als neue Person ein, mit einem eigenen privaten Bereich.",
    agreeOnlyIfExpected: "Mach nur weiter, wenn du genau das erwartest.",
    askToJoin: "Beitritt anfragen",
    searchingInviter:
      "Das andere Gerät wird gesucht … Das kann eine halbe Minute dauern.",
    askingInviter: "Das andere Gerät wird gefragt …",
    typeNumberThere: "Tipp diese Zahl auf dem anderen Gerät ein:",
    waitingForConfirmation:
      "Du kannst sie auch der Person vorlesen, die dich eingeladen hat. Danach geht es hier von selbst weiter.",
    joiningHousehold: "Du kommst zu „{household}“ mit {people}.",
    doesOtherDeviceConfirm:
      "Hat das andere Gerät {number} angenommen und zeigt „{device} ist dabei“?",
    otherDeviceConfirms: "Ja, das steht dort",
    otherDeviceDoesNot: "Nein",
    joinDeclined:
      "Auf diesem Gerät wurde nichts gespeichert. Steht auf dem anderen jetzt ein neues Gerät in der Liste, entferne es dort. Erstelle dann eine neue Einladung.",
    otherDeviceFaster:
      "Ein anderes Gerät war schneller, oder die Einladung ist beendet. Erstelle eine neue Einladung, um es noch einmal zu versuchen.",
    inviterUntrusted:
      "Hier stimmt etwas nicht, deshalb hat dieses Gerät abgebrochen. Erstelle eine neue Einladung, um es noch einmal zu versuchen.",
    invalidCode:
      "In diesem Code ist ein Tippfehler. Bitte vergleiche ihn mit dem anderen Gerät.",
    inviterNotReachable:
      "Das andere Gerät wurde nicht gefunden, oder die Einladung ist abgelaufen. Prüfe, ob beide Geräte online sind und Mentalibra auf dem anderen offen ist, oder erstelle eine neue Einladung. Beide Geräte brauchen die neueste Version der App.",
    joinRejected:
      "Das andere Gerät hat dieses nicht aufgenommen, oder die Verbindung ist abgebrochen. Erstelle eine neue Einladung, um es noch einmal zu versuchen.",
    joinApproved:
      "Dieses Gerät gehört jetzt zu „{household}“. Wähle eine App-PIN dafür.",
    finishJoin: "Fertigstellen",
    finishingJoin: "Wird gespeichert …",
    inviteOwnDevice: "Mein weiteres Gerät hinzufügen",
    newPersonName: "Name der neuen Person",
    invitePerson: "Person einladen",
    formerMembersIntro:
      "Jemand hat alle Geräte verloren und ein neues? Lade die Person als dieselbe wieder ein. Alles, was ihr gehörte, gehört ihr dann wieder.",
    inviteFormerMember: "{name} kommt zurück",
    formerMemberUnavailable:
      "Diese Person hat inzwischen ein Gerät oder gehört nicht mehr zum Haushalt.",
    isBackAgain: "Ist wieder da",
    whoIsItToday: "Wer ist {name} heute?",
    mergeMembersConfirm:
      "Alles von {former} (ohne Gerät) gehört danach {name}. Das lässt sich nicht zurücknehmen.",
    mergeMembers: "Zusammenlegen",
    membersMerged: "Fertig. Alles gehört jetzt {name}.",
    mergeMembersUnavailable:
      "Das geht nicht mehr: An den Geräten hat sich etwas geändert. Bitte schau noch einmal.",
    mergeMembersFailed:
      "Das konnte nicht gespeichert werden. Bitte versuche es noch einmal.",
    lostDeviceQuestion: "Steht jemand doppelt hier?",
    lostDeviceHint:
      "Wer ein Gerät verloren hat, kann als neue Person zurückkommen. Entferne zuerst das verlorene Gerät. Dann kannst du beide hier zusammenlegen.",
    invitationTitle: "Einladung",
    invitationIntro:
      "Wähle auf dem neuen Gerät „Haushalt beitreten“ und tippe diesen Code ein. Lass Mentalibra hier offen, bis das Gerät anfragt.",
    qrCode: "Einladung als QR-Code",
    invitationValid: "Gültig bis {time}, für ein Gerät.",
    ownDeviceAsks: "Dein Gerät „{device}“ möchte beitreten.",
    personAsks: "{person} möchte mit dem Gerät „{device}“ beitreten.",
    confirmOnlyKnown:
      "Bestätige nur, wenn es das Gerät ist, das du gerade eingeladen hast.",
    pinToShareArea:
      "Dein weiteres Gerät bekommt auch deinen privaten Bereich. Deine App-PIN öffnet ihn.",
    numberOnOtherDevice: "Welche Zahl steht dort?",
    readNumberYourself:
      "Lies die Zahl selbst ab oder lass sie dir von der Person vorlesen. Tipp nie eine ein, die dir jemand anderes schickt.",
    wrongNumber: "Das ist eine andere Zahl. Bitte schau noch einmal nach.",
    wrongNumberLast:
      "Das ist eine andere Zahl. Du hast noch einen Versuch, danach brauchst du eine neue Einladung.",
    tooManyTries:
      "Die Zahl war dreimal falsch, deshalb wurde das Gerät abgelehnt. Erstelle eine neue Einladung, um es noch einmal zu versuchen.",
    letIn: "Aufnehmen",
    turnAway: "Ablehnen",
    removeDevice: "Gerät entfernen",
    confirmDeviceRemoval: "Dieses Gerät aus dem Haushalt entfernen?",
    removeDevices: "{count} Geräte entfernen",
    ownCompanions: "Darüber beigetretene Geräte derselben Person:",
    otherCompanions:
      "Darüber beigetretene Geräte anderer. Wähle aus, was du nicht kennst:",
    selectWholePerson: "Alle Geräte dieser Person auswählen",
    addedBy: "hinzugefügt von",
    devicesRemoved: "Geräte entfernt.",
    deviceRemovalUnavailable:
      "Nichts wurde entfernt: Eines der Geräte ist schon weg, oder dieses Gerät wurde selbst entfernt.",
    cancelDeviceRemoval: "Abbrechen",
    deviceRemoved: "Gerät entfernt.",
    deviceRemovalFailed:
      "Das Entfernen des Geräts konnte nicht gespeichert werden.",
    deviceAdded: "„{device}“ ist dabei.",
    deviceAddedUnheard:
      "„{device}“ steht in der Liste, hat die Antwort aber nicht bestätigt. Zeigt es euren Haushalt nicht an, entferne es hier und lade es neu ein.",
    deviceAddedBefore:
      "„{device}“ steht schon in der Liste. Hat es dort nicht geklappt, entferne es hier zuerst.",
    requestExpired:
      "Die Einladung ist abgelaufen, deshalb wurde das Gerät abgelehnt. Erstelle eine neue, um es noch einmal zu versuchen.",
    requestOutdated:
      "Diese Anfrage wartet nicht mehr. Eben wurde niemand aufgenommen. Steht das Gerät nicht in der Liste, erstelle eine neue Einladung.",
    deviceTurnedAway:
      "Das Gerät wurde abgelehnt. Seine Einladung gilt nicht mehr.",
    rejectionFailed:
      "Das andere Gerät ließ sich nicht ablehnen. Bitte versuche es noch einmal.",
    deviceNotSaved:
      "Das Gerät ließ sich nicht speichern und wurde deshalb abgelehnt. Prüfe den freien Speicherplatz und erstelle eine neue Einladung.",
    deviceNotAllowed:
      "Dieses Gerät kann das andere gerade nicht aufnehmen, oder die Einladung ist abgelaufen. Es wurde abgelehnt. Erstelle eine neue Einladung oder nimm ein anderes Gerät eures Haushalts.",
    storageProblemTitle: "Dein Haushalt lässt sich nicht öffnen",
    keystoreUnavailable:
      "Das System gibt den Schlüssel nicht heraus, der deinen Haushalt schützt. Starte das Gerät neu und versuche es noch einmal.",
    householdDamaged:
      "Dateien deines Haushalts fehlen auf diesem Gerät oder sind beschädigt.",
    unknownFormat:
      "Dein Haushalt wurde mit einer neueren Version von Mentalibra gespeichert. Bitte aktualisiere die App.",
    nothingChanged: "Mentalibra hat nichts gelöscht oder verändert.",
    tryAgain: "Erneut versuchen",
    sheetTitle: "Notfallblatt",
    sheetPurpose:
      "Das Notfallblatt hilft, wenn niemand in deinem Haushalt die App noch entsperren kann. Ohne das Blatt wären eure Daten dann endgültig verloren.",
    sheetPaper:
      "Es gibt das Blatt nur auf Papier. Lege einen Stift bereit oder nutze einen Drucker.",
    createSheet: "Notfallblatt erstellen",
    sheetHousehold: "Haushalt",
    sheetNumber: "Blatt",
    sheetCreated: "Erstellt am",
    sheetKeepSafe:
      "Bewahre dieses Blatt wie ein wichtiges Dokument auf. Zusammen mit einem Gerät des Haushalts öffnet es die Daten deiner Familie.",
    sheetNotSaved:
      "Mentalibra speichert diese Ziffern nicht. Schließt du die App, bevor du das Blatt bestätigt hast, bekommst du ein neues, und dieses ist wertlos.",
    sheetPrintNote:
      "Beim Drucken kann dein System eine Zwischenkopie behalten. Schreibst du die Ziffern von Hand ab, passiert das nicht.",
    printSheet: "Drucken",
    sheetCopied: "Ich habe das Blatt auf Papier",
    testLineTitle: "Notfallblatt bestätigen",
    testLineIntro:
      "Tippe eine Zeile von deinem Papier ab. So ist sicher, dass das Blatt lesbar ist.",
    testLine: "Zeile",
    lineTypo:
      "In dieser Zeile steckt ein Tippfehler. Vergleiche sie Ziffer für Ziffer mit deinem Papier.",
    lineMismatch:
      "Diese Zeile gehört zu einem anderen Blatt. Prüfe die Blattnummer auf deinem Papier.",
    sheetNotAllowed:
      "Dieses Gerät kann das Notfallblatt gerade nicht ersetzen. Nimm ein anderes Gerät eures Haushalts.",
    sheetNotConfirmed:
      "Die Bestätigung konnte auf diesem Gerät nicht gespeichert werden. Prüfe den freien Speicherplatz und versuche es noch einmal.",
    confirmSheet: "Bestätigen",
    showSheetAgain: "Blatt noch einmal zeigen",
    joinedPeople: "Darin sind:",
    joinOutdated:
      "Diese Aufnahme gehört zu einem früheren Versuch. Es wurde nichts gespeichert. Bitte fang neu an.",
    joinedWithSheet: "mit dem Notfallblatt beigetreten am",
    newSheet: "Neues Notfallblatt",
    sheetJoinNotice:
      "Mit dem Notfallblatt beigetreten, ohne dass jemand bestätigt hat:",
    sheetReplaced:
      "Ein anderes Gerät hat ein neues Notfallblatt bestätigt. Das alte gilt nicht mehr.",
    noticesRead: "Gelesen",
    newSheetAdvised:
      "Bitte lege ein neues Notfallblatt an. Seit dem letzten wurde ein Gerät entfernt, und dessen Person hat vielleicht noch eine Kopie.",
    restoreTitle: "Mit dem Notfallblatt wiederherstellen",
    restoreIntro:
      "Tippe die fünf Zeilen deines Notfallblatts ab. Ein Gerät deines Haushalts nimmt dieses dann auf, auch wenn es gesperrt ist.",
    newestSheet: "Nimm das neueste Blatt.",
    restore: "Wiederherstellen",
    linesTypo:
      "In einigen Zeilen stecken Tippfehler. Vergleiche die markierten Zeilen mit deinem Papier.",
    waitingForHousehold:
      "Warte auf ein Gerät deines Haushalts … Öffne Mentalibra auf einem davon, die PIN brauchst du dafür nicht. Das kann bis zu 20 Minuten dauern.",
    householdNotReachable:
      "Kein Gerät deines Haushalts hat rechtzeitig geantwortet. Öffne Mentalibra auf einem davon und versuche es hier noch einmal.",
    restoreNotReachable:
      "Dieses Gerät konnte nicht anfangen zu warten. Prüfe das Netz, oder ob schon ein anderes Gerät mit diesem Blatt wartet.",
    backupTitle: "Sicherung",
    backupPurpose:
      "Eine Sicherung bringt euren Haushalt zurück, wenn alle Geräte auf einmal verloren sind. Sie ist verschlüsselt. Was ihr teilt, öffnet euer Notfallblatt.",
    backupNeverSaved: "Dieses Gerät hat noch keine Sicherung gemacht.",
    backupLastSaved: "Letzte Sicherung dieses Geräts:",
    backupOthersSaved: "Ein anderes Gerät hat zuletzt gesichert am",
    backupFolder: "Ordner:",
    backupChooseFolder: "Ordner wählen",
    backupOtherFolder: "Anderen Ordner wählen",
    backupFolderAdvice:
      "Wähle einen Ordner, der nicht nur auf diesem Gerät liegt, zum Beispiel einen, den euer Cloudspeicher kopiert, oder einen USB-Stick. Mentalibra sichert dann einmal am Tag dorthin, wenn sich etwas geändert hat.",
    backUpNow: "Jetzt sichern",
    backingUp: "Sichert …",
    backupNotHere:
      "Gesichert wird auf den Handys und Windows-Rechnern eures Haushalts. Prüfen kannst du eine Sicherung auch hier.",
    backupNeedsSheet:
      "Für Sicherungen braucht ihr ein Notfallblatt aus dieser Version der App. Bitte lege zuerst ein neues an.",
    backupNoSheet:
      "Es wurde nicht gesichert, weil euer Haushalt kein Notfallblatt hat, das die Sicherung öffnen könnte.",
    backupFolderGone:
      "Der Ordner ist nicht zu finden. Schließe das Laufwerk wieder an oder wähle einen anderen Ordner.",
    backupNoSpace: "Im Ordner ist nicht genug Platz.",
    backupNotWritable:
      "Mentalibra konnte nicht in den Ordner schreiben. Wähle einen anderen.",
    backupTooLarge: "Euer Haushalt ist für eine Sicherung zu groß geworden.",
    backupCopyDamaged:
      "Die neue Sicherung ließ sich nicht richtig zurücklesen. Die älteren sind noch da. Prüfe das Laufwerk.",
    backupWouldNotOpen:
      "Es wurde nicht gesichert, weil sich die Sicherung später nicht öffnen ließe. Die älteren sind noch da. Versuch es auf einem anderen Gerät.",
    backupNotShown: "Der Stand der Sicherungen konnte nicht gelesen werden.",
    backupFolderNotSaved:
      "Der Ordner konnte auf diesem Gerät nicht gemerkt werden. Prüfe den freien Speicherplatz und versuche es noch einmal.",
    backupCheck: "Sicherung prüfen",
    backupCheckIntro:
      "So siehst du, ob euer Notfallblatt die Sicherung wirklich öffnet. Dabei wird nichts verändert.",
    backupCheckPassed: "Euer Notfallblatt öffnet diese Sicherung.",
    backupFile: "Sicherungsdatei",
    backupFileMissing: "Bitte wähle die Sicherungsdatei aus.",
    backupSheetLines:
      "Tippe die fünf Zeilen des Notfallblatts ab, das galt, als die Sicherung entstand.",
    backupOpen: "Sicherung öffnen",
    backupOtherSheet:
      "Die Sicherung geht mit diesem Notfallblatt nicht auf. Nimm das Blatt, das galt, als sie entstand.",
    backupNoBackup: "Diese Datei ist keine Sicherung von Mentalibra.",
    backupNewerFormat:
      "Diese Sicherung stammt aus einer neueren Version von Mentalibra. Aktualisiere zuerst die App.",
    backupDamaged:
      "Diese Sicherung ist beschädigt oder stammt nicht aus eurem Haushalt. Nimm eine andere.",
    backupNotRead:
      "Die Datei konnte nicht gelesen werden. Bitte versuche es noch einmal.",
    backupSavedAt: "Gesichert am",
    backupSavedBy: "Gesichert von",
    backupPeople: "Personen",
    backupDisputed:
      "Als diese Sicherung entstand, hatten sich Geräte eures Haushalts gegenseitig entfernt. Stell sie nur wieder her, wenn du sicher bist, dass du diesem Gerät trauen kannst.",
    backupMayBeOutdated:
      "Die App kann nicht erkennen, ob es eine neuere Sicherung gibt oder ob dieses Gerät später entfernt wurde.",
    backupNotIncluded: "Der Tresor ist noch nicht in der Sicherung.",
    backupGoodToKnow: "Gut zu wissen",
    backupSecondSheet:
      "Verbrennen Blatt und Geräte zusammen, hilft keine Sicherung. Bewahrt ein zweites Exemplar des Blatts woanders auf, zum Beispiel bei den Großeltern.",
    backupOldSheet:
      "Ein neues Notfallblatt schützt nur neue Sicherungen. Hat vielleicht jemand anderes das alte, lösche die alten Sicherungen selbst, auch aus dem Papierkorb des Cloudspeichers.",
    backupLostDevices:
      "Jedes Gerät löscht nur seine eigenen alten Sicherungen. Die eines verlorenen Geräts kannst du selbst löschen.",
    sheetPerson: "Person",
    personalSheetTitle: "Privat: dein persönliches Blatt",
    personalSheetPurpose:
      "Dein persönliches Blatt öffnet deinen privaten Bereich in den Sicherungen. Das Notfallblatt eures Haushalts kann das nicht, so liest ihn niemand sonst.",
    createPersonalSheet: "Persönliches Blatt erstellen",
    newPersonalSheet: "Neues persönliches Blatt",
    personalSheetKeepSafe:
      "Bewahre dieses Blatt so auf, dass nur du drankommst, und getrennt vom Notfallblatt. Wer es und eine Sicherung deines Geräts hat, liest deine privaten Einträge.",
    personalSheetTest: "Persönliches Blatt bestätigen",
    personalSheetLocked:
      "Dein privater Bereich ist gesperrt. Gib die App-PIN ein, dann geht es weiter.",
    personalSheetElsewhere:
      "Hast du schon ein persönliches Blatt von einem anderen Gerät? Dann öffne deinen privaten Bereich einmal auf diesem Gerät.",
    privateNotBackedUp:
      "Dein privater Bereich ist nicht in der Sicherung. Dafür brauchst du ein eigenes Blatt.",
    privateBackedUp:
      "Dein privater Bereich ist in der Sicherung. Nur dein persönliches Blatt {sheet} öffnet ihn.",
    privateBackedUpNext:
      "Dein privater Bereich ist in der letzten Sicherung noch nicht dabei. Öffne ihn einmal auf diesem Gerät und sichere dann. Nur dein persönliches Blatt {sheet} öffnet ihn.",
    backupHasPrivatePart:
      "Auch der private Bereich von {person} ist dabei. Nur das eigene persönliche Blatt öffnet ihn.",
    backupNoPrivatePart: "Ein privater Bereich ist nicht dabei.",
    backupOldPersonalSheet:
      "Ein persönliches Blatt öffnet nur die Sicherungen, die dafür entstanden sind. Hebe ein altes auf, solange es solche Sicherungen gibt. Deine anderen Geräte nutzen ein neues Blatt, sobald dort dein privater Bereich einmal offen war.",
    privatePartTitle: "Dein privater Bereich",
    privatePartIntro:
      "Tippe die fünf Zeilen deines persönlichen Blatts ab, dann kommen auch deine privaten Einträge zurück. Ohne sie fängt dein privater Bereich leer an. Du kannst sie auch später noch auf der Seite „Sicherung“ holen.",
    privatePartOpen: "Privaten Bereich öffnen",
    recoverPrivate: "Private Einträge aus einer Datei holen",
    recoverPrivateIntro:
      "Hast du deine Geräte oder einen Eintrag verloren? Deine privaten Aufgaben, Termine und Listen kommen aus einer Sicherung zurück, die ein Gerät von dir gemacht hat. Was schon hier ist, bleibt, wie es ist.",
    recoverPrivateSheet:
      "Tippe die fünf Zeilen des persönlichen Blatts ab, das galt, als die Sicherung entstand.",
    recoverPrivateDate:
      "Diese Sicherung ist vom {moment}. Was du seitdem gelöscht hast, kommt auch wieder.",
    recoverPrivateMissing:
      "In dieser Sicherung ist kein privater Bereich. Nimm eine, die ein eigenes Gerät von dir gemacht hat.",
    recoverPrivateLocked:
      "Dein privater Bereich ist gesperrt. Gib die App-PIN ein, dann geht es weiter.",
    recoverPrivateOtherPerson:
      "Dieser private Bereich gehört jemand anderem. Bist du {name} und neu beigetreten? Dann wähle zuerst auf der Seite „Haushalt“ bei {name} „Ist wieder da“ und komm wieder her.",
    recoverPrivateNow: "Einträge holen",
    recoverPrivateFailed:
      "Die Einträge konnten nicht gespeichert werden. Bitte versuche es noch einmal.",
    recoveredNothing: "Es fehlte nichts. Alles ist schon hier.",
    recoveredOne: "Ein privater Eintrag ist wieder da.",
    recoveredCount: "{count} private Einträge sind wieder da.",
    recoveredNewSheet:
      "Dein früheres persönliches Blatt schützt neue Sicherungen nicht. Erstelle jetzt ein neues.",
    privatePartOpened: "Dein privater Bereich kommt mit zurück.",
    privatePartOtherSheet:
      "Dein privater Bereich geht mit diesem Blatt nicht auf. Nimm dein persönliches Blatt, nicht das Notfallblatt, und zwar das, das galt, als die Sicherung entstand.",
    privatePartMissing:
      "Dein privater Bereich ist nicht in dieser Sicherung und fängt leer an. Er kann nur in Sicherungen stecken, die ein eigenes Gerät von dir gemacht hat.",
    backupNotice:
      "Aus den letzten zwei Wochen ist keine Sicherung eures Haushalts bekannt.",
    restoreQuestion:
      "Läuft Mentalibra noch auf einem anderen Gerät eures Haushalts? Dann nimmt dieses Gerät das neue auf, und nichts geht verloren.",
    restoreFromDevice: "Ja, auf einem anderen Gerät",
    restoreFromBackup: "Nein, aus einer Sicherung holen",
    restoreBackupIntro:
      "Du brauchst die neueste Sicherungsdatei und euer Notfallblatt. Es entsteht ein neuer Haushalt mit allem, was in der Sicherung steckt.",
    backupWho: "Wer bist du?",
    backupWhoMissing: "Bitte wähle aus, wer du bist.",
    backupOthersJoinAgain:
      "Die anderen Personen sind weiter zu sehen, müssen aber mit einer Einladung neu beitreten. Verlorene Geräte haben keinen Zugang mehr.",
    backupOutdated:
      "Die Sicherung ist nicht mehr geöffnet. Es wurde nichts gespeichert. Bitte fang neu an.",
    later: "Später",
  },
} as const;

export type Locale = keyof typeof messages;
export type MessageKey = keyof (typeof messages)["en"];

/** Picks a supported locale from a BCP 47 language tag, falling back to English. */
export function pickLocale(languageTag: string | undefined): Locale {
  const base = (languageTag ?? "").toLowerCase().split("-")[0];
  return base in messages ? (base as Locale) : "en";
}

export function t(locale: Locale, key: MessageKey): string {
  return messages[locale][key];
}

/** Greeting key for the time of day. */
export function greetingKey(date: Date): MessageKey {
  const hour = date.getHours();
  if (hour < 5) return "night";
  if (hour < 11) return "morning";
  if (hour < 18) return "day";
  return "evening";
}
