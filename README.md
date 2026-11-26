# Aurora — Rust + egui on Android

A working template for shipping a **pure-Rust [`egui`](https://github.com/emilk/egui) GUI as an Android app**.

No Jetpack Compose, no XML layouts, no Java or Kotlin sources. The APK contains
no DEX code at all — just resources and one native library.

Verified on a real ARM64 Android device.

---

## How it works

```mermaid
flowchart TD
    A["rust/src/lib.rs<br/>the entire UI"] -->|"cargo build<br/>target aarch64-linux-android"| B["libmain.so<br/>cdylib"]
    B -->|"build-rust.sh"| C["app/src/main/jniLibs/arm64-v8a/"]
    C -->|"gradlew assembleDebug"| D["app-debug.apk"]
    D -->|"adb install"| E["android.app.NativeActivity"]
    E -->|"dlopen libmain.so"| F["ANativeActivity_onCreate"]
    F --> G["android_main(AndroidApp)"]
    G --> H["eframe::run_native"]
    H --> I["glow / OpenGL ES"]
    I --> J["egui draws every pixel"]
```

Android's `NativeActivity` loads `libmain.so` and calls the Rust `android_main`.
No Java is involved at any point.

---

## Quick start

```sh
# one-time
rustup target add aarch64-linux-android

# every build — order matters, see note below
./build-rust.sh
./gradlew assembleDebug

# install
adb install -r app/build/outputs/apk/debug/app-debug.apk
```

Requires `ANDROID_HOME` and `ANDROID_NDK_ROOT` to be set; `build-rust.sh`
derives the compiler and linker from `$ANDROID_NDK_ROOT` on its own. JDK 17 for
Gradle.

> **The Rust step must run before Gradle.** Gradle only packages a prebuilt
> `.so`; it never calls Cargo. Skipping `build-rust.sh` produces an APK that
> dies on launch with `UnsatisfiedLinkError: dlopen failed: library
> "libmain.so" not found`.

---

## What's in the box

| Piece | Location |
|---|---|
| `android_main` entry point | `rust/src/lib.rs` |
| `android-native-activity` feature (winit glue) | `rust/Cargo.toml` |
| `android.app.lib_name = "main"` | `app/src/main/AndroidManifest.xml` |
| `android:hasCode="false"` (no Java/Kotlin) | same manifest |
| Cross-compile script | `build-rust.sh` |
| Linker/CC config, no manual exports | `rust/.cargo/config.toml` |
| Cross-platform persistence | `rust/src/persist.rs` |
| JNI bridge (files dir, system bars) | `rust/src/android.rs` |
| Launcher icon generator | `tools/make_icon.py` |

The demo app itself is **Aurora**: a small habit/streak tracker with a live
clock, a stopwatch, light/dark themes, a modal dialog, a bottom sheet, and
persisted state. Replace `rust/src/lib.rs` and you have your own app.

---

## Turning this into your app

1. **Package name** — `app/build.gradle.kts`:
   ```kotlin
   namespace = "com.yourco.yourapp"
   applicationId = "com.yourco.yourapp"
   ```
2. **App label** — `app/src/main/res/values/strings.xml`.
3. **UI** — rewrite `rust/src/lib.rs`. That file is the whole application.
4. **Persisted shape** — adjust `Saved` in `rust/src/persist.rs`.
5. **Icon** — edit the palette/geometry in `tools/make_icon.py`, then
   `python3 tools/make_icon.py` to regenerate every density.
6. `./build-rust.sh && ./gradlew assembleDebug`

The `namespace` only affects the generated `R` class and the manifest package;
the `.so` and the `NativeActivity` wiring are unaffected.

---

## Documentation

| Doc | Contents |
|---|---|
| [`docs/architecture.md`](docs/architecture.md) | The full boot path, build pipeline, persistence design, verified versions |
| [`docs/egui-on-android.md`](docs/egui-on-android.md) | egui fundamentals plus the Android pitfalls that actually bit us |

---

## Known limitations

- **Status bar inset** — `winit` does not expose Android window insets yet, so
  the header reserves a fixed spacer. Not adaptive to notches or landscape.
- **API < 30** — the dynamic status-bar icon switch is a no-op; the static theme
  setting applies instead.
- **arm64 only** — `build-rust.sh` targets `aarch64-linux-android`. Add
  `armv7` / `x86_64` targets and an `abiFilters` entry for wider support.
- **Persistence needs `--release`-grade care** — state is written through on
  change, so a force-stop is safe; a mid-write power loss is covered by
  eframe's own file handling.

---

## License

Use it however you like as a starting point.
