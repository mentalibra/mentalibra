//! Calls static methods of one Kotlin object.

use std::sync::OnceLock;

use jni::{
    JNIEnv, JavaVM,
    errors::Result,
    objects::{GlobalRef, JClass, JObject},
};

/// What a call to Android takes. It stays as long as the process runs, unlike
/// the context of Tauri, and threads of Rust would not find the class by its
/// name.
#[derive(Debug, Default)]
pub struct AndroidBridge(OnceLock<Connected>);

#[derive(Debug)]
struct Connected {
    vm: JavaVM,
    context: GlobalRef,
    class: GlobalRef,
}

impl AndroidBridge {
    pub const fn new() -> Self {
        Self(OnceLock::new())
    }

    /// Before this, every call comes to nothing.
    pub fn connect(
        &self,
        env: &JNIEnv<'_>,
        object: &JObject<'_>,
        context: &JObject<'_>,
    ) -> Result<()> {
        let connected = Connected {
            vm: env.get_java_vm()?,
            context: env.new_global_ref(context)?,
            class: env.new_global_ref(env.get_object_class(object)?)?,
        };
        // The one from before is as good.
        let _ = self.0.set(connected);
        Ok(())
    }

    /// If Android refuses, the reason is in its log.
    pub fn call<T>(
        &self,
        run: impl FnOnce(&mut JNIEnv<'_>, &JClass<'_>, &JObject<'_>) -> Result<T>,
    ) -> Option<T> {
        let connected = self.0.get()?;
        let mut env = connected.vm.attach_current_thread().ok()?;
        let result = env.with_local_frame(32, |env| {
            run(
                env,
                <&JClass<'_>>::from(connected.class.as_obj()),
                connected.context.as_obj(),
            )
        });
        if result.is_err() {
            // Otherwise the next call ends the app.
            let _ = env.exception_describe();
            let _ = env.exception_clear();
        }
        result.ok()
    }
}
