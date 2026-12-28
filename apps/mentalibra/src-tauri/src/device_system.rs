//! What the system says about the power of this device.
// Asks Windows directly, and Android with raw pointers.
#![cfg_attr(any(windows, target_os = "android"), allow(unsafe_code))]

use mentalibra_household::device_provider::DeviceProvider;

/// The device this app runs on.
#[derive(Debug)]
pub struct DeviceSystem;

impl DeviceProvider for DeviceSystem {
    fn has_mains_power(&self) -> bool {
        #[cfg(target_os = "android")]
        return android::is_charging().unwrap_or(false);
        #[cfg(windows)]
        return windows::has_mains_power();
        #[cfg(not(any(windows, target_os = "android")))]
        return linux::has_mains_power(std::path::Path::new("/sys/class/power_supply"));
    }
}

#[cfg(target_os = "android")]
mod android {
    use jni::{
        JNIEnv, JavaVM,
        errors::Result,
        objects::{JObject, JValue},
    };

    use crate::android_context::with_context;

    /// Must not be called from within `with_context`.
    pub fn is_charging() -> Result<bool> {
        with_context(|| {
            let android = ndk_context::android_context();
            // SAFETY: both stay valid as long as the context is installed, and
            // `with_context` waits for that.
            let (vm, context) = unsafe {
                (
                    JavaVM::from_raw(android.vm().cast())?,
                    JObject::from_raw(android.context().cast()),
                )
            };
            let mut env = vm.attach_current_thread()?;
            let answer = ask(&mut env, &context);
            if answer.is_err() {
                // Otherwise the next call into Android ends the app.
                env.exception_clear()?;
            }
            answer
        })
    }

    fn ask(env: &mut JNIEnv<'_>, context: &JObject<'_>) -> Result<bool> {
        let name = env.new_string("batterymanager")?;
        let battery = env.call_method(
            context,
            "getSystemService",
            "(Ljava/lang/String;)Ljava/lang/Object;",
            &[JValue::Object(&name)],
        )?;
        env.call_method(battery.l()?, "isCharging", "()Z", &[])?.z()
    }
}

#[cfg(windows)]
pub use windows::listen_for_wake_up;

#[cfg(windows)]
mod windows {
    use std::{ffi::c_void, ptr};

    use windows_sys::Win32::{
        System::Power::{
            DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, GetSystemPowerStatus,
            PowerRegisterSuspendResumeNotification, SYSTEM_POWER_STATUS,
        },
        UI::WindowsAndMessaging::{DEVICE_NOTIFY_CALLBACK, PBT_APMRESUMEAUTOMATIC},
    };

    use crate::sync::sync_after_sleep;

    /// Syncs whenever this computer wakes up, for as long as the app runs.
    pub fn listen_for_wake_up() {
        let mut parameters = DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
            Callback: Some(on_power),
            Context: ptr::null_mut(),
        };
        let mut registration = ptr::null_mut();
        // SAFETY: Windows reads the parameters only during the call, and the
        // callback is a function that stays.
        let failed = unsafe {
            PowerRegisterSuspendResumeNotification(
                DEVICE_NOTIFY_CALLBACK,
                (&raw mut parameters).cast(),
                &raw mut registration,
            )
        };
        if failed != 0 {
            eprintln!("no sync when the computer wakes up: {failed}");
        }
    }

    unsafe extern "system" fn on_power(
        _context: *const c_void,
        event: u32,
        _setting: *const c_void,
    ) -> u32 {
        if event == PBT_APMRESUMEAUTOMATIC {
            sync_after_sleep();
        }
        0
    }

    const ONLINE: u8 = 1;
    const NO_BATTERY: u8 = 128;
    const UNKNOWN: u8 = 255;

    pub fn has_mains_power() -> bool {
        let mut status = SYSTEM_POWER_STATUS::default();
        // SAFETY: Windows writes into the struct, and only during the call.
        if unsafe { GetSystemPowerStatus(&raw mut status) } == 0 {
            return false;
        }
        let has_battery = status.BatteryFlag == UNKNOWN || status.BatteryFlag & NO_BATTERY == 0;
        status.ACLineStatus == ONLINE || !has_battery
    }
}

#[cfg(not(any(windows, target_os = "android")))]
mod linux {
    use std::{fs, path::Path};

    /// A computer without a battery is always plugged in.
    pub fn has_mains_power(supplies: &Path) -> bool {
        let Ok(supplies) = fs::read_dir(supplies) else {
            return false;
        };
        let mut has_battery = false;
        for supply in supplies.flatten() {
            let read = |file| fs::read_to_string(supply.path().join(file)).unwrap_or_default();
            // A mouse has a battery, too.
            if read("scope").trim() == "Device" {
                continue;
            }
            match read("type").trim() {
                "Battery" => has_battery = true,
                _ if read("online").trim() == "1" => return true,
                _ => {}
            }
        }
        !has_battery
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn supplies(supplies: &[&[(&str, &str)]]) -> bool {
            let folder = std::env::temp_dir().join(format!("mentalibra-power-{}", supplies.len()));
            let _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(&folder).unwrap();
            for (number, files) in supplies.iter().enumerate() {
                let supply = folder.join(number.to_string());
                fs::create_dir(&supply).unwrap();
                for (file, content) in *files {
                    fs::write(supply.join(file), format!("{content}\n")).unwrap();
                }
            }
            let answer = has_mains_power(&folder);
            fs::remove_dir_all(&folder).unwrap();
            answer
        }

        #[test]
        fn only_a_laptop_on_its_battery_has_no_mains_power() {
            let battery = &[("type", "Battery"), ("scope", "System")][..];
            let mouse = &[("type", "Battery"), ("scope", "Device")][..];
            let plugged = &[("type", "Mains"), ("online", "1")][..];
            let unplugged = &[("type", "Mains"), ("online", "0")][..];
            assert!(supplies(&[]));
            assert!(supplies(&[mouse]));
            assert!(!supplies(&[battery]));
            assert!(supplies(&[battery, plugged]));
            assert!(!supplies(&[unplugged, battery, mouse]));
            assert!(!has_mains_power(Path::new("/does/not/exist")));
        }
    }
}
