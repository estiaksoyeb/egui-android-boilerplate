# Aurora — Rust + egui on Android (boilerplate)

A minimal, working template for shipping a **pure-Rust `egui` GUI as an Android app**.
No Jetpack Compose, no XML layouts, no Java/Kotlin source: Android's `NativeActivity`
`dlopen`s `libmain.so` and calls the Rust `android_main`.

Verified on a real ARM64 device (`aarch64-linux-android`, API 24+).

---

## How it works

```
rust/src/lib.rs      ← the entire UI (egui, immediate mode)
        │
        │  cargo build --target aarch64-linux-android
        ▼
libmain.so           ← package: lib / crate-type = ["cdylib"]
        │
        │  copied into app/src/main/jniLibs/arm64-v8a/
        ▼
Gradle APK           ← manifest declares android.app.NativeActivity
        │
        ▼
Android loads libmain.so → android_main(AndroidApp) → eframe runs egui
```

Key facts baked into this template:

| Piece | Where |
|---|---|
| `android_main` entry point | `rust/src/lib.rs` |
| `android-native-activity` feature (winit glue) | `rust/Cargo.toml` |
| `android.app.lib_name = "main"` | `app/src/main/AndroidManifest.xml` |
| No Java/Kotlin (`android:hasCode="false"`) | manifest |
| Cross-compile script | `build-rust.sh` |
| Linker/CC config (no manual `export`s) | `rust/.cargo/config.toml` |
| Persistence (cross-platform, eframe `Storage`) | `rust/src/persist.rs` |
| Android↔Java bridge (status bar, files dir) | `rust/src/android.rs` |

---

## Requirements

- Rust with the Android target:
  ```sh
  rustup target add aarch64-linux-android
  ```
- Android SDK + NDK. This project expects:
  ```sh
  export ANDROID_HOME=/path/to/android-sdk
  export ANDROID_NDK_ROOT=$ANDROID_HOME/ndk/<version>
  ```
  `build-rust.sh` derives the whole toolchain (`clang`, `llvm-ar`, `PATH`) from
  `$ANDROID_NDK_ROOT` — you do **not** need to export CC/linker vars.
- JDK 17 for Gradle.

## Build & install

```sh
./build-rust.sh                      # rust → app/src/main/jniLibs/arm64-v8a/libmain.so
./gradlew assembleDebug              # package the APK
adb install -r app/build/outputs/apk/debug/app-debug.apk
```

`build-rust.sh` must run **before** Gradle, because Gradle only packages the
prebuilt `.so` (it never invokes Cargo).

Logs (optional, on-device):

```sh
adb logcat | grep -E "aurora|main::|jni:|persist:"
```

---

## Starting a new app from this template

1. **Rename the package** in `app/build.gradle.kts`:
   ```kotlin
   namespace = "com.yourco.yourapp"
   applicationId = "com.yourco.yourapp"
   ```
2. **Rename the label** in `app/src/main/res/values/strings.xml`.
3. **Replace the UI** in `rust/src/lib.rs` — that is the whole app.
4. If you keep persistence, adjust `Saved` in `rust/src/persist.rs`.
5. `./build-rust.sh && ./gradlew assembleDebug`

---

## Persistence — cross-platform by design

The app state is a plain serde struct and is saved through **eframe's documented
`Storage` API** (`get_value` / `set_value`, RON under the hood):

```rust
// restore
let app = Aurora::restore(cc);           // cc.storage -> persist::load
// save (eframe calls this on exit + every auto_save_interval)
fn save(&mut self, storage: &mut dyn eframe::Storage) { ... }
```

Only the **location** is platform-specific, in one function:

```rust
fn persistence_path() -> Option<PathBuf> {
    #[cfg(target_os = "android")]
    { android::files_dir().map(|d| d.join("aurora.ron")) }   // via JNI: getFilesDir()
    #[cfg(not(target_os = "android"))]
    { eframe::storage_dir("aurora") }                         // desktop default
}
```

eframe returns `None` for Android/iOS because plain Rust cannot discover a
writable app dir — that is why a single JNI call supplies it once at startup.

---

## Notes & gotchas

- **`ui.available_width()` inside `ui.horizontal`** measures the *remaining*
  width, not the row width. Capture the row width first, or widgets overflow.
- **Never use `desired_width(f32::INFINITY)`.** It expands egui's layout
  `max_rect` to infinity and every later widget on the page overflows.
- **Status-bar icons** follow the theme via `WindowInsetsController`
  (`rust/src/android.rs`); API < 30 keeps the static theme setting.
- **Debug builds are huge** (~270 MB `.so`); release is a few MB
  (`build-rust.sh` builds `--release`).
- The status-bar area is reserved with a fixed spacer; true edge-to-edge
  insets are not yet exposed by `winit` on Android.

---

## License

Use it however you like as a starting point.
