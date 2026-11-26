# Aurora — Rust + egui on Android

A working template for shipping a **pure-Rust [`egui`](https://github.com/emilk/egui) GUI as an Android app**.

No Jetpack Compose, no XML layouts, and no app logic outside Rust. The UI,
state, and persistence are all `libmain.so`; the only Java is a ~20-line
`MainActivity` that forwards the soft-keyboard height (the one thing `winit`
cannot see on Android). See [Soft keyboard](#soft-keyboard).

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

`MainActivity` extends `NativeActivity`, so Android still loads `libmain.so`
and calls the Rust `android_main`. Java only observes window insets.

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
| `MainActivity` (keyboard inset only) | `app/src/main/java/.../MainActivity.java` |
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
6. **Java package** — move `app/src/main/java/com/self/composestarter/MainActivity.java`
   into your new package, update its `package` line and the manifest
   `android:name`, and rename the Rust symbol
   `Java_com_self_composestarter_MainActivity_nativeSetImeHeight` in
   `rust/src/android.rs` to match.
7. `./build-rust.sh && ./gradlew assembleDebug`

The Rust symbol name is derived from the Java package, so steps 1 and 6 must
stay in sync.

---

## Documentation

| Doc | Contents |
|---|---|
| [`docs/architecture.md`](docs/architecture.md) | The full boot path, build pipeline, persistence design, verified versions |
| [`docs/egui-on-android.md`](docs/egui-on-android.md) | egui fundamentals plus the Android pitfalls that actually bit us |

---

## Soft keyboard

`winit` 0.30 cannot help here: it exposes no Android window insets, and its
`set_ime_cursor_area` is an empty stub. `android:windowSoftInputMode=
"adjustResize"` is requested, but on many devices the native window keeps its
full height when the keyboard opens, so a bottom-docked text field ends up
underneath it.

The fix is the only Java in the project — `MainActivity`:

```java
getWindow().getDecorView().setOnApplyWindowInsetsListener((v, insets) -> {
    int ime = Build.VERSION.SDK_INT >= 30
        ? insets.getInsets(WindowInsets.Type.ime()).bottom : 0;
    nativeSetImeHeight(ime);   // rust/src/android.rs
    return insets;
});
```

Rust stores the height in an atomic. The input bar lives in its own
`Panel::bottom`, outside the page scroll area, and reserves that many points
below itself, so the field is never drawn under the keyboard.

If you change the package name, rename the native symbol with it:
`Java_<package_with_underscores>_MainActivity_nativeSetImeHeight`. Below API 30
the height is unknown (the inset reader returns `0`).

### Current behaviour (known rough edges)

The mechanism above works — the field stays visible and typing is possible —
but the interaction is not yet polished. Verified on device:

- **Keyboard appears with a delay**, and dismissing it shows a brief black
  frame before the UI repaints. egui only repaints on demand, so nothing
  redraws during the system keyboard animation. A continuous repaint while
  the inset is changing would fix the blank frame.
- **Tapping the "Last action" label makes the keyboard flicker**
  focused/unfocused/focused in a loop. Cause not yet confirmed; the label sits
  in the same card as other widgets, so the likely culprit is touch handling
  re-targeting focus, or repeated inset callbacks causing a relayout that
  steals focus back.

These are UI-polish issues, not failures of the inset mechanism.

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
