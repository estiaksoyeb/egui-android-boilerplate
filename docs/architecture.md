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

## What the JVM is actually doing

"The app is just the `.so`" is true of the *logic*, not of the boot. Android
is still a JVM platform, and three things run on the Java side before any
Rust executes:

1. **Zygote fork.** The launcher asks the system to start the app. Zygote
   (a pre-warmed process with `libart.so`, the core library and
   `ActivityThread` already loaded) forks a child. No app code runs yet.
2. **`ActivityThread` main.** The child binds to the system and calls
   `Instrumentation.newActivity()` → the constructor of
   `com.self.composestarter.MainActivity`. Art instantiates it and runs the
   `static { System.loadLibrary("main"); }` block.
3. **`NativeActivity` machinery.** `onCreate` runs `MainActivity.onCreate`
   (our single `setOnApplyWindowInsetsListener` call) plus
   `NativeActivity`'s own bookkeeping: `android_app_create` →
   `ANativeActivity_onCreate` → spawn the native thread. From here the JVM
   only shows up when the framework delivers an event.

So the amount of interpreted (JIT) bytecode is *bounded by the framework*,
and this project keeps it as small as possible:

| Launcher-side cost | This app |
|---|---|
| `Application` subclass | none |
| third-party libraries (`androidx`, Compose, Kotlin) | none — 0 classes |
| XML layout inflation | none — no `layout/` files |
| our own classes | `MainActivity` + its lambda + generated `R` |
| views created | one `DecorView` by the framework; egui draws into a `SurfaceView` |

The APK's `classes*.dex` is ~116 KB total and is only *verified* (not
AOT-compiled) at install, which is enough because almost none of it runs.
Meanwhile `libmain.so` is 9.4 MB of already-compiled ARM64 machine code in
one file — no class loading, no verifier, no JIT warm-up, and mapping it into
the process is a single `mmap` of a page-cache-warm file.

### Why the native code feels so much faster than the dex

* **AOT vs JIT.** Rust is compiled to machine code ahead of time. Art
  interprets or JIT-compiles each method the first time it is used, and a
  cold start pays for that.
* **No method call overhead.** A Java call crosses the interpreter/JIT
  boundary, dispatches virtually, and boxes as it goes. Rust calls are direct
  and monomorphised.
* **No allocation tax.** Every `new` in Java bothers the GC. egui's hot path
  reuses its meshes every frame, so a steady-state frame is usually
  allocation-free.
* **No reflection or class loading in the render loop.** Once the surface is
  up, the UI path never touches the JVM at all — unless the keyboard inset
  changes, which is the one deliberate JNI hop (see below).

The boundary is crossed exactly once per event in the other direction: every
touch, key and inset change is passed to `android_main`'s event loop through
the `android-activity` glue. That is a few indirect calls, not a JVM
execution.

### Where the bytes go

Measured on the debug APK after removing the Kotlin stdlib:

```
lib/arm64-v8a/libmain.so   9,877,456   (all the app + eframe + egui + winit)
classes3.dex                 113,660   (framework shims Art ships anyway)
classes2.dex                   2,524   (generated R)
classes.dex                    2,580   (MainActivity + lambda)
resources.arsc                 3,712
the rest                      ~200 KB  (icons, manifest, rules)
```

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
