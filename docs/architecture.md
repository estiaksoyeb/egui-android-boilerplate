# Architecture

How a Rust `egui` UI ends up running as a normal Android app.

---

## The core trick: `NativeActivity`

Android ships an activity called `android.app.NativeActivity` whose entire job
is to:

1. read `<meta-data android:name="android.app.lib_name" android:value="main"/>`
2. `dlopen()` `/data/app/.../lib/arm64-v8a/libmain.so`
3. call the exported `android_main(ANativeActivity*)`

`android-activity` (pulled in by `winit`'s `android-native-activity` feature)
provides the `ANativeActivity_onCreate` glue: it spawns a worker thread, builds
the `AndroidApp` handle, and calls **our** `android_main`. We never write Java.

```
Android boot
   │
   └─ android.app.NativeActivity
        └─ dlopen("libmain.so")
             └─ ANativeActivity_onCreate        (android-activity crate)
                  └─ thread: android_main(app)  (rust/src/lib.rs)
                       └─ eframe::run_native
                            ├─ winit event loop (touch/input)
                            └─ glow renderer → OpenGL ES
                                 └─ egui draws the whole UI
```

`MainActivity` is a thin subclass of `NativeActivity` whose only job is to
forward the soft-keyboard inset to Rust (Java is the only way to observe
`WindowInsets`). It contains no app logic: everything else is in the `.so`.

---

## Repository layout

```
rust/                       the entire application
├── Cargo.toml              cdylib named "main" + eframe/egui deps
├── Cargo.lock              committed (this is an app, not a library)
├── .cargo/config.toml      linker/CC for aarch64-linux-android
└── src/
    ├── lib.rs              app state + all UI
    ├── android.rs          JNI bridge (files dir, system bars, IME height)
    └── persist.rs          save/load via eframe's Storage API

app/
├── build.gradle.kts        packages the prebuilt .so; Java only for MainActivity
└── src/main/
    ├── AndroidManifest.xml MainActivity + lib_name=main
    ├── java/.../MainActivity.java  forwards the IME inset to Rust
    ├── jniLibs/            libmain.so lands here (git-ignored, generated)
    └── res/                icons + theme

build-rust.sh               cargo build → copy into jniLibs
tools/make_icon.py          regenerates every launcher icon
```

---

## Build pipeline

```
./build-rust.sh
   ├─ PATH += $ANDROID_NDK_ROOT/toolchains/llvm/prebuilt/*/bin
   ├─ cargo build --release --target aarch64-linux-android
   └─ cp target/.../libmain.so app/src/main/jniLibs/arm64-v8a/

./gradlew assembleDebug
   ├─ mergeDebugNativeLibs     (picks up lib/arm64-v8a/libmain.so)
   ├─ processDebugResources    (icons, manifest)
   └─ packageDebug → app-debug.apk
```

Gradle **never** invokes Cargo. If you forget `build-rust.sh`, Gradle happily
builds an APK with no `.so` and the app dies instantly with
`java.lang.UnsatisfiedLinkError: dlopen failed: library "libmain.so" not found`.
Always run the Rust step first.

### Why the toolchain comes from `$ANDROID_NDK_ROOT`

`rust/.cargo/config.toml` pins:

```toml
[target.aarch64-linux-android]
ar = "llvm-ar"
linker = "aarch64-linux-android24-clang"
```

Those names are resolved from `PATH`, and `build-rust.sh` prepends the NDK's
`bin` directory. Nothing needs to be `export`ed by hand — and the `24` in the
compiler name is the **API level**, which is why `minSdk = 24`.

---

## State and persistence

`Aurora` is one plain struct. Persistence goes through eframe's documented
`Storage` API, never through ad-hoc file code:

```
startup   → NativeOptions::persistence_path
          → CreationContext::storage → persist::load → Aurora::restore
runtime   → any change sets `dirty`
          → Frame::storage_mut() → persist::save  (write-through)
shutdown  → eframe::App::save(storage)             (safety net)
```

`persist::save` is just:

```rust
eframe::set_value(storage, KEY, saved);   // serde + RON
storage.flush();
```

Only the *location* differs per platform:

| Target | Where |
|---|---|
| Android | `files_dir()` via JNI → `/data/user/0/<pkg>/files/aurora.ron` |
| Desktop | `eframe::storage_dir("aurora")` |
| Web | eframe swaps in Local Storage automatically |

eframe returns `None` for Android/iOS because plain Rust cannot discover a
writable app directory — only Java's `Context.getFilesDir()` knows. That single
JNI call is the whole platform seam.

---

## The JNI bridge (`android.rs`)

Two responsibilities, both implemented with the `jni` crate against the
`JavaVM` + activity global ref captured at startup:

**1. Files directory** — `getFilesDir().getAbsolutePath()` once at boot.

**2. Status/navigation bar icons** — `WindowInsetsController.setSystemBarsAppearance`
with `APPEARANCE_LIGHT_STATUS_BARS`, so icons flip to dark when the app theme is
light. Below API 30 this is a no-op and the static theme applies.

Threading note: the window/decor *lookup* must happen on the Android **UI
thread**. egui renders elsewhere, so the controller is resolved during `init`
and cached as a global ref; later calls only use the already-resolved object.

---

## Performance notes

- `egui` is immediate mode: `ui()` runs every frame and re-lays-out the UI.
  Keep per-frame work trivial; here it is a handful of labels and shapes.
- The clock repaints ~2×/s (`request_repaint_after`) instead of continuously;
  only the running stopwatch requests a full repaint.
- `--release` matters a lot: a debug `.so` is ~270 MB, release ~8 MB, because
  debug keeps full DWARF info for the whole egui/winit/glium stack.

---

## Verified environment

Built and run on an ARM64 Android device (chroot/Termux-X11 host) with:

| Tool | Version |
|---|---|
| Rust | 1.95.0 (`aarch64-linux-android` target) |
| eframe / egui | 0.37 |
| Android Gradle Plugin | 9.3.1 |
| Gradle | 9.6.1 |
| JDK | 17 |
| NDK | 27.0.12077973 |
| minSdk / targetSdk | 24 / 35 |
