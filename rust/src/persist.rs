//! App persistence, the way eframe documents it.
//!
//! eframe ships a `Storage` backend plus `get_value` / `set_value` helpers
//! (serde + RON) for exactly this purpose:
//!
//! * `NativeOptions::persistence_path` tells eframe *where* to write.
//! * `eframe::App::save(&mut self, storage)` is called by eframe on shutdown
//!   and every `auto_save_interval()` (default 30s).
//! * Use `eframe::{get_value, set_value}` against that `storage`.
//!
//! We only add the piece eframe cannot know: on Android `storage_dir()`
//! returns `None`, so we point `persistence_path` at the app's private
//! `files` directory (obtained over JNI).

use serde::{Deserialize, Serialize};

use crate::Theme;

/// Key under which our state blob is stored (eframe's own key is `"app"`).
pub const KEY: &str = "aurora";

/// The persisted subset of the app state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    /// `true` = light theme.
    pub light: bool,
    /// `(title, done)` pairs.
    pub tasks: Vec<(String, bool)>,
    pub weekly_goal: i32,
    pub notifications: bool,
    pub intensity: f32,
    pub event_kind: usize,
}

impl Default for Saved {
    fn default() -> Self {
        Self {
            light: false,
            tasks: Vec::new(),
            weekly_goal: 5,
            notifications: true,
            intensity: 0.6,
            event_kind: 0,
        }
    }
}

impl From<&crate::Aurora> for Saved {
    fn from(app: &crate::Aurora) -> Self {
        Self {
            light: app.theme == Theme::Light,
            tasks: app.tasks.clone(),
            weekly_goal: app.weekly_goal,
            notifications: app.notifications,
            intensity: app.intensity,
            event_kind: app.event_kind,
        }
    }
}

/// Load previously saved state, if any.
pub fn load(storage: &dyn eframe::Storage) -> Option<Saved> {
    eframe::get_value::<Saved>(storage, KEY)
}

/// Write the current state into eframe's storage and flush it to disk.
pub fn save(storage: &mut dyn eframe::Storage, saved: &Saved) {
    eframe::set_value(storage, KEY, saved);
    storage.flush();
}

/// Where eframe should write on this platform.
///
/// Uses the app-private Android `files` dir; falls back to eframe's default
/// resolution on other targets (it returns `None` when unsupported).
pub fn persistence_path() -> Option<std::path::PathBuf> {
    #[cfg(target_os = "android")]
    {
        crate::android::files_dir().map(|d| {
            let p = d.join("aurora.ron");
            log::info!("persist: using {p:?}");
            p
        })
    }
    #[cfg(not(target_os = "android"))]
    {
        eframe::storage_dir("aurora")
    }
}
