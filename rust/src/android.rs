//! Small JNI bridge so the Rust/egui code can touch Android's Java APIs.
//!
//! eframe hides the `AndroidApp` handle after `run_native` takes it, so we
//! stash a `JavaVM` + the activity's global ref in a static at startup.
//!
//! The window / decor-view *lookup* must happen on the Android UI thread, so
//! at startup we post a `Runnable` to it that hands us back the
//! `WindowInsetsController`. After that, calling
//! `WindowInsetsController.setSystemBarsAppearance` is thread-safe, so the
//! render thread can flip the status-bar icons whenever the theme changes.

#[cfg(target_os = "android")]
mod imp {
    use jni::objects::{Global, JObject, JValue};
    use jni::{jni_sig, jni_str, JavaVM};
    use std::sync::atomic::{AtomicI32, AtomicU8, Ordering};
    use std::sync::{Mutex, OnceLock};

    struct Jvm(JavaVM, Global<JObject<'static>>);
    unsafe impl Send for Jvm {}
    unsafe impl Sync for Jvm {}

    static JVM: OnceLock<Jvm> = OnceLock::new();
    /// `WindowInsetsController` global ref, filled in by the UI thread.
    static CONTROLLER: Mutex<Option<Global<JObject<'static>>>> = Mutex::new(None);
    static STATUS_BAR_MASK: AtomicI32 = AtomicI32::new(0);
    static WANT: AtomicU8 = AtomicU8::new(0xFF);
    /// Absolute path of the app's private `files` dir, where we persist state.
    static FILES_DIR: OnceLock<std::path::PathBuf> = OnceLock::new();

    /// Call once from `android_main`, before `eframe::run_native`.
    pub fn init(app: &winit::platform::android::activity::AndroidApp) {
        // SAFETY: called on the android_main thread with a valid AndroidApp.
        let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr() as *mut jni::sys::JavaVM) };
        let Ok(global) = vm.attach_current_thread(|env| {
            let activity =
                unsafe { JObject::from_raw(env, app.activity_as_ptr() as jni::sys::jobject) };
            env.new_global_ref(activity)
        }) else {
            log::warn!("jni: could not make global ref to activity");
            return;
        };
        let _ = JVM.set(Jvm(vm, global));

        // Grab the insets controller on the UI thread.
        let jvm = JVM.get().unwrap();
        let res = jvm.0.attach_current_thread(|env| -> jni::errors::Result<()> {
            let window = env
                .call_method(
                    &jvm.1,
                    jni_str!("getWindow"),
                    jni_sig!("()Landroid/view/Window;"),
                    &[],
                )?
                .l()?;
            let decor = env
                .call_method(
                    &window,
                    jni_str!("getDecorView"),
                    jni_sig!("()Landroid/view/View;"),
                    &[],
                )?
                .l()?;
            let controller = env
                .call_method(
                    &decor,
                    jni_str!("getWindowInsetsController"),
                    jni_sig!("()Landroid/view/WindowInsetsController;"),
                    &[],
                )?
                .l()?;

            let light_status = env
                .get_static_field(
                    jni_str!("android/view/WindowInsetsController"),
                    jni_str!("APPEARANCE_LIGHT_STATUS_BARS"),
                    jni_sig!("I"),
                )
                .and_then(|v| v.i())
                .unwrap_or(0);
            let light_nav = env
                .get_static_field(
                    jni_str!("android/view/WindowInsetsController"),
                    jni_str!("APPEARANCE_LIGHT_NAVIGATION_BARS"),
                    jni_sig!("I"),
                )
                .and_then(|v| v.i())
                .unwrap_or(0);
            STATUS_BAR_MASK.store(light_status | light_nav, Ordering::Relaxed);

            // App-private storage dir: /data/data/<pkg>/files
            let files = env
                .call_method(
                    &jvm.1,
                    jni_str!("getFilesDir"),
                    jni_sig!("()Ljava/io/File;"),
                    &[],
                )?
                .l()?;
            let path = env
                .call_method(&files, jni_str!("getAbsolutePath"), jni_sig!("()Ljava/lang/String;"), &[])?
                .l()?;
            let path_str = env.cast_local::<jni::objects::JString>(path)?.try_to_string(&*env)?;
            let _ = FILES_DIR.set(std::path::PathBuf::from(path_str));

            if !controller.is_null() {
                let global = env.new_global_ref(controller)?;
                *CONTROLLER.lock().unwrap() = Some(global);
            }
            Ok(())
        });
        if let Err(e) = res {
            log::warn!("jni: init failed: {e}");
        }
        // Apply the current wish right away (if any was recorded).
        apply();
    }

    /// Absolute path to the app's private `files` directory, if available.
    pub fn files_dir() -> Option<std::path::PathBuf> {
        FILES_DIR.get().cloned()
    }

    // ── soft-keyboard height ─────────────────────────────────────────
    //
    // `MainActivity` (app/src/main/java/...) observes the window insets and
    // calls the native function below. This is the only piece of the app that
    // is not Rust; `winit` cannot see insets and its `set_ime_cursor_area` is
    // an empty stub on Android, so the height has to come from Java.

    /// Height in physical pixels covered by the soft keyboard (`0` = hidden).
    static IME_PX: AtomicI32 = AtomicI32::new(0);

    /// Height in physical pixels currently covered by the soft keyboard.
    pub fn ime_inset_px() -> i32 {
        IME_PX.load(Ordering::Relaxed)
    }

    /// Called from Java on the UI thread with the current IME inset.
    pub fn set_ime_height(px: i32) {
        let px = px.max(0);
        if IME_PX.swap(px, Ordering::Relaxed) != px {
            log::info!("jni: ime inset = {px}px");
        }
    }

    /// `light_icons == true` → white icons (dark background),
    /// `false` → dark icons (light background).
    pub fn set_light_system_bars(light_icons: bool) {
        WANT.store(u8::from(light_icons), Ordering::Relaxed);
        apply();
    }

    fn apply() {
        let want = WANT.load(Ordering::Relaxed);
        let mask = STATUS_BAR_MASK.load(Ordering::Relaxed);
        if want == 0xFF || mask == 0 {
            return;
        }
        let Some(jvm) = JVM.get() else { return };
        let appearance = if want == 1 { 0 } else { mask };
        let res = jvm.0.attach_current_thread(|env| -> jni::errors::Result<()> {
            let guard = CONTROLLER.lock().unwrap();
            if let Some(c) = guard.as_ref() {
                env.call_method(
                    c,
                    jni_str!("setSystemBarsAppearance"),
                    jni_sig!("(II)V"),
                    &[JValue::Int(appearance), JValue::Int(mask)],
                )?;
            }
            Ok(())
        });
        if let Err(e) = res {
            log::warn!("jni: set_system_bars failed: {e}");
        }
    }
}

#[cfg(target_os = "android")]
pub use imp::{files_dir, ime_inset_px, init, set_light_system_bars};

/// Called by `MainActivity` whenever the window insets change.
///
/// Must live outside `imp` so the symbol is exported even though it is only
/// used from Java, and it must be `extern "system"` with the JNI-mangled name
/// `Java_<package>_<Class>_<method>`.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_self_composestarter_MainActivity_nativeSetImeHeight(
    _env: *mut jni::sys::JNIEnv,
    _class: jni::sys::jclass,
    px: jni::sys::jint,
) {
    imp::set_ime_height(px);
}
