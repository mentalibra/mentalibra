//! Alarms and notifications of the system this app runs on.

#[cfg(not(target_os = "android"))]
pub use desktop::DesktopReminders as ReminderSystem;

#[cfg(target_os = "android")]
pub use android::AndroidReminders as ReminderSystem;

/// Android keeps the alarm while the app is closed. See `Reminders.kt`.
#[cfg(target_os = "android")]
pub mod android {
    use jni::{
        JNIEnv,
        errors::Result,
        objects::{JObject, JString, JValue},
    };
    use mentalibra_core::{
        household::Timestamp,
        reminder::{NotificationAccess, NotificationChannel, NotificationContent},
    };
    use mentalibra_household::{
        alarm_provider::AlarmProvider, notification_provider::NotificationProvider,
    };

    use crate::android_bridge::AndroidBridge;

    static BRIDGE: AndroidBridge = AndroidBridge::new();

    /// Without this, nothing rings or shows. `reminders` is the Kotlin object.
    pub fn install_context(
        env: &JNIEnv<'_>,
        reminders: &JObject<'_>,
        context: &JObject<'_>,
    ) -> Result<()> {
        BRIDGE.connect(env, reminders, context)
    }

    #[derive(Debug, Default)]
    pub struct AndroidReminders;

    impl AlarmProvider for AndroidReminders {
        fn set(&self, at: Timestamp) {
            set_alarm(at, false);
        }

        fn cancel(&self) {
            BRIDGE.call(|env, class, context| {
                let context = JValue::Object(context);
                env.call_static_method(
                    class,
                    "cancelAlarm",
                    "(Landroid/content/Context;)V",
                    &[context],
                )?;
                Ok(())
            });
        }

        fn set_test_alarm(&self, at: Timestamp) {
            set_alarm(at, true);
        }
    }

    impl NotificationProvider for AndroidReminders {
        fn read_access(&self) -> NotificationAccess {
            find_access("readAccess")
        }

        fn request_access(&self) -> NotificationAccess {
            find_access("requestAccess")
        }

        fn show(&self, content: &NotificationContent) -> bool {
            // The names are the ones in `Reminders.kt`.
            let channel = match content.channel {
                NotificationChannel::Reminders => "reminders",
                NotificationChannel::MorningSummary => "morning_summary",
                NotificationChannel::Routines => "routines",
                NotificationChannel::Updates => "updates",
            };
            let is_shown = BRIDGE.call(|env, class, context| {
                let texts = [
                    channel,
                    &content.tag,
                    content.channel_name,
                    content.lock_screen_text,
                    &content.title,
                    &content.lines.join("\n"),
                ];
                let mut strings = Vec::new();
                for text in texts {
                    strings.push(env.new_string(text)?);
                }
                let mut values = vec![JValue::Object(context)];
                values.extend(strings.iter().map(|text| JValue::Object(text)));
                env.call_static_method(
                    class,
                    "show",
                    "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;\
                     Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;\
                     Ljava/lang/String;)Z",
                    &values,
                )?
                .z()
            });
            is_shown.unwrap_or(false)
        }

        fn hide_all(&self) {
            BRIDGE.call(|env, class, context| {
                let context = JValue::Object(context);
                env.call_static_method(
                    class,
                    "hideAll",
                    "(Landroid/content/Context;)V",
                    &[context],
                )?;
                Ok(())
            });
        }

        fn read_language(&self) -> String {
            let language = BRIDGE.call(|env, class, _| {
                let language =
                    env.call_static_method(class, "readLanguage", "()Ljava/lang/String;", &[])?;
                let language = JString::from(language.l()?);
                Ok(String::from(env.get_string(&language)?))
            });
            language.unwrap_or_default()
        }
    }

    fn set_alarm(at: Timestamp, is_test: bool) {
        BRIDGE.call(|env, class, context| {
            env.call_static_method(
                class,
                "setAlarm",
                "(Landroid/content/Context;JZ)V",
                &[
                    JValue::Object(context),
                    JValue::Long(at.unix_millis),
                    JValue::from(is_test),
                ],
            )?;
            Ok(())
        });
    }

    /// The numbers are the ones in `Reminders.kt`.
    fn find_access(method: &str) -> NotificationAccess {
        let access = BRIDGE.call(|env, class, context| {
            let context = JValue::Object(context);
            env.call_static_method(class, method, "(Landroid/content/Context;)I", &[context])?
                .i()
        });
        match access {
            Some(0) => NotificationAccess::Allowed,
            Some(1) => NotificationAccess::Inexact,
            _ => NotificationAccess::NotAllowed,
        }
    }
}

/// Rings only while the app runs.
#[cfg(not(target_os = "android"))]
mod desktop {
    use std::{
        sync::{Condvar, Mutex, MutexGuard, PoisonError},
        time::Duration,
    };

    use mentalibra_core::{
        household::Timestamp,
        reminder::{AlarmKind, NotificationAccess, NotificationContent},
    };
    use mentalibra_household::{
        alarm_provider::AlarmProvider, clock_provider::ClockProvider,
        notification_provider::NotificationProvider,
    };

    /// The clock can be changed, and a computer sleeps without counting on.
    const LONGEST_SLEEP: Duration = Duration::from_secs(60);

    #[derive(Debug, Default)]
    pub struct DesktopReminders {
        alarms: Mutex<Alarms>,
        changed: Condvar,
    }

    #[derive(Debug, Default)]
    struct Alarms {
        next: Option<Timestamp>,
        test: Option<Timestamp>,
    }

    impl DesktopReminders {
        /// Waits until an alarm rings. It rings once.
        pub fn wait_for_alarm(&self) -> AlarmKind {
            let mut alarms = self.alarms();
            loop {
                let now = ClockProvider::read_clock();
                let rings = |alarm: &mut Option<Timestamp>| alarm.take_if(|at| *at <= now);
                if rings(&mut alarms.test).is_some() {
                    return AlarmKind::Test;
                }
                if rings(&mut alarms.next).is_some() {
                    return AlarmKind::NextReminder;
                }
                let upcoming = alarms.next.into_iter().chain(alarms.test).min();
                let millis = upcoming.map(|at| at.unix_millis - now.unix_millis);
                let sleep = millis.and_then(|millis| u64::try_from(millis).ok());
                let sleep = sleep.map_or(LONGEST_SLEEP, Duration::from_millis);
                alarms = self
                    .changed
                    .wait_timeout(alarms, sleep.min(LONGEST_SLEEP))
                    .unwrap_or_else(PoisonError::into_inner)
                    .0;
            }
        }

        fn alarms(&self) -> MutexGuard<'_, Alarms> {
            self.alarms.lock().unwrap_or_else(PoisonError::into_inner)
        }
    }

    impl AlarmProvider for DesktopReminders {
        fn set(&self, at: Timestamp) {
            self.alarms().next = Some(at);
            self.changed.notify_all();
        }

        fn cancel(&self) {
            self.alarms().next = None;
        }

        fn set_test_alarm(&self, at: Timestamp) {
            self.alarms().test = Some(at);
            self.changed.notify_all();
        }
    }

    impl NotificationProvider for DesktopReminders {
        /// Windows does not tell. The test reminder shows whether they arrive.
        fn read_access(&self) -> NotificationAccess {
            NotificationAccess::Allowed
        }

        fn request_access(&self) -> NotificationAccess {
            NotificationAccess::Allowed
        }

        #[cfg(windows)]
        fn show(&self, content: &NotificationContent) -> bool {
            use mentalibra_core::reminder::NotificationChannel;
            use tauri_winrt_notification::{Sound, Toast};

            let identifier = crate::sync::app_identifier();
            // Windows knows the app only once it is installed.
            let app_id = match cfg!(debug_assertions) {
                true => Toast::POWERSHELL_APP_ID,
                false => &identifier,
            };
            let sound = match content.channel {
                NotificationChannel::Reminders => Some(Sound::Reminder),
                NotificationChannel::MorningSummary
                | NotificationChannel::Routines
                | NotificationChannel::Updates => None,
            };
            let shown = Toast::new(app_id)
                .title(&content.title)
                .text1(&content.lines.join("\n"))
                .sound(sound)
                .on_activated(|_| {
                    crate::sync::open_today();
                    Ok(())
                })
                .show();
            shown
                .inspect_err(|error| eprintln!("no reminder shown: {error}"))
                .is_ok()
        }

        /// Mentalibra is for Windows and Android. Developers on other systems
        /// see that something came, not what it says.
        #[cfg(not(windows))]
        fn show(&self, content: &NotificationContent) -> bool {
            eprintln!("reminder: {}", content.tag);
            true
        }

        /// They go by themselves.
        fn hide_all(&self) {}

        fn read_language(&self) -> String {
            sys_locale::get_locale().unwrap_or_default()
        }
    }

    #[cfg(test)]
    mod tests {
        use std::{sync::Arc, thread};

        use super::*;

        fn from_now(millis: i64) -> Timestamp {
            let now = ClockProvider::read_clock().unix_millis;
            Timestamp {
                unix_millis: now + millis,
            }
        }

        #[test]
        fn each_alarm_rings_once_at_its_time() {
            let system = DesktopReminders::default();
            let at = from_now(60);
            system.set(at);
            system.set_test_alarm(from_now(-5));
            assert_eq!(system.wait_for_alarm(), AlarmKind::Test);
            assert_eq!(system.wait_for_alarm(), AlarmKind::NextReminder);
            assert!(ClockProvider::read_clock() >= at);
            let alarms = system.alarms();
            assert_eq!((alarms.next, alarms.test), (None, None));
        }

        #[test]
        fn an_earlier_alarm_ends_the_sleep() {
            let system = Arc::new(DesktopReminders::default());
            system.set(from_now(3_600_000));
            let waiting = thread::spawn({
                let system = system.clone();
                move || system.wait_for_alarm()
            });
            thread::sleep(Duration::from_millis(50));
            system.cancel();
            system.set_test_alarm(from_now(0));
            assert_eq!(waiting.join().unwrap(), AlarmKind::Test);
        }
    }
}
