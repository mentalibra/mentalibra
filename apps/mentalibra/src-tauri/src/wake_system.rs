//! The push service of the phone this app runs on. A computer has none.

use mentalibra_household::push_provider::{PushProvider, PushState};

/// See `Wake.kt`.
#[derive(Debug)]
pub struct WakeSystem;

impl WakeSystem {
    #[cfg_attr(not(target_os = "android"), expect(unused_variables))]
    pub fn open_store(is_google_play: bool) {
        #[cfg(target_os = "android")]
        android::open_store(is_google_play);
    }
}

#[cfg(not(target_os = "android"))]
impl PushProvider for WakeSystem {
    fn read_state(&self) -> Option<PushState> {
        None
    }

    fn register(&self, _distributor_id: &str) {}

    fn unregister(&self) {}
}

#[cfg(target_os = "android")]
impl PushProvider for WakeSystem {
    fn read_state(&self) -> Option<PushState> {
        android::read_state()
    }

    fn register(&self, distributor_id: &str) {
        android::register(distributor_id);
    }

    fn unregister(&self) {
        android::unregister();
    }
}

#[cfg(target_os = "android")]
pub mod android {
    use jni::{
        JNIEnv,
        errors::Result,
        objects::{JObject, JObjectArray, JString, JValue},
    };
    use mentalibra_household::push_provider::{Distributor, PushState};

    use crate::android_bridge::AndroidBridge;

    static BRIDGE: AndroidBridge = AndroidBridge::new();

    /// Without this, nobody can wake this phone. `wake` is the Kotlin object.
    pub fn install_context(
        env: &JNIEnv<'_>,
        wake: &JObject<'_>,
        context: &JObject<'_>,
    ) -> Result<()> {
        BRIDGE.connect(env, wake, context)
    }

    pub fn read_state() -> Option<PushState> {
        let texts = BRIDGE.call(|env, class, context| {
            let texts = env.call_static_method(
                class,
                "readState",
                "(Landroid/content/Context;)[Ljava/lang/String;",
                &[JValue::Object(context)],
            )?;
            let texts = JObjectArray::from(texts.l()?);
            let mut read = Vec::new();
            for index in 0..env.get_array_length(&texts)? {
                let text = env.get_object_array_element(&texts, index)?;
                let text = env.auto_local(JString::from(text));
                read.push(String::from(env.get_string(&text)?));
            }
            Ok(read)
        })?;
        let (chosen, apps) = texts.split_first()?;
        let (apps, _) = apps.as_chunks::<2>();
        let distributors = apps.iter().map(|[distributor_id, name]| Distributor {
            distributor_id: distributor_id.clone(),
            name: name.clone(),
        });
        Some(PushState {
            chosen_distributor_id: Some(chosen.clone()).filter(|chosen| !chosen.is_empty()),
            distributors: distributors.collect(),
        })
    }

    pub fn register(distributor_id: &str) {
        BRIDGE.call(|env, class, context| {
            let distributor_id = env.new_string(distributor_id)?;
            env.call_static_method(
                class,
                "register",
                "(Landroid/content/Context;Ljava/lang/String;)V",
                &[JValue::Object(context), JValue::Object(&distributor_id)],
            )?;
            Ok(())
        });
    }

    pub fn unregister() {
        BRIDGE.call(|env, class, context| {
            let context = JValue::Object(context);
            env.call_static_method(
                class,
                "unregister",
                "(Landroid/content/Context;)V",
                &[context],
            )?;
            Ok(())
        });
    }

    pub fn open_store(is_google_play: bool) {
        BRIDGE.call(|env, class, _| {
            let is_google_play = JValue::from(is_google_play);
            env.call_static_method(class, "openStore", "(Z)V", &[is_google_play])?;
            Ok(())
        });
    }
}
