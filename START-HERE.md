# START HERE — read this before touching the project

This file is the single entry point for a fresh session (new chat, new agent,
future you six months from now). It answers four questions:

1. What is this repository?
2. How do I build, install and test it?
3. What is the next project, and what does it need?
4. What are the rules an agent must follow here?

Everything below was verified on this machine, not copied from a template.

---

## 1. What this repository is

**Aurora** — a minimal but complete *Rust + egui on Android* boilerplate.
The UI is drawn entirely by egui. There is no Compose, no Kotlin, no XML
layouts and no androidx. The app logic is one native library;
Android's `NativeActivity` `dlopen()`s it and calls `android_main`.

- Local path: `~/Projects/egui-android-boilerplate`
- Remote:    `git@github.com:estiaksoyeb/egui-android-boilerplate.git`
- Branch:    `master` (remote default is also `master`)
- Package:   `com.self.composestarter` (rename it when you start a real app)

What it demonstrates: scrollable content, light/dark theme, modal dialog,
bottom sheet, sliders/checkboxes/combo box/progress bars, a live clock, and
persistence through eframe's `Storage` API (RON file in the app's
`files/` directory). It also handles the soft keyboard properly — the part
that normally breaks in egui-on-Android.

Detailed reading:

| File | What it covers |
|---|---|
| `README.md` | Features, build steps, renaming the app, known limitations |
| `docs/architecture.md` | Boot path (zygote → `NativeActivity` → `android_main`), build pipeline, persistence, why the `.so` beats dex |
| `docs/egui-on-android.md` | egui fundamentals + the Android/egui pitfalls hit while building this |

The important mental model: **Gradle only packages a prebuilt `.so`.**
There is one Java class (`MainActivity`) whose only job is forwarding the
IME (keyboard) inset to Rust. Everything else is Rust.

---

## 2. Build, install, test

### Environment (this machine, verified)

```bash
export ANDROID_HOME=/opt/android-sdk-custom/android-sdk
export ANDROID_SDK_ROOT=$ANDROID_HOME
export JAVA_HOME=/usr/lib/jvm/java-17-openjdk-arm64
export ANDROID_NDK_ROOT=$ANDROID_HOME/ndk/27.0.12077973
```

| Tool | Version here |
|---|---|
| rustc | 1.99.1 |
| Rust target | `aarch64-linux-android` (installed) |
| Java | OpenJDK 17.0.19 |
| Gradle | 9.6.1 (via wrapper) |
| AGP | 9.3.1 |
| NDK | 27.0.12077973 |
| minSdk / targetSdk | 24 / 35 |
| ABI | `arm64-v8a` only |

### Build order matters

Rust **must** be built first — Gradle packages the `.so` that it produces.

```bash
cd ~/Projects/egui-android-boilerplate
./build-rust.sh                                    # -> app/src/main/jniLibs/arm64-v8a/libmain.so
./gradlew assembleDebug                            # -> app/build/outputs/apk/debug/app-debug.apk
adb install -r app/build/outputs/apk/debug/app-debug.apk
adb shell am start -n com.self.composestarter/com.self.composestarter.MainActivity
```

Notes that will save you time:

- `build-rust.sh` always does `cargo build --release`. The APK file name says
  `debug`, but that only refers to *Android* build type; the Rust code is
  fully optimized. A real Rust debug build produces a ~270 MB `.so` because
  of DWARF — don't do that on a phone install path.
- Cold start is ~360 ms. If you measure with `am start -W` while the phone is
  busy, you will get nonsense numbers (saw 1241 ms once during device
  contention).
- Logcat tag for Rust logs is `main` / `main::<module>`. Keyboard height is
  logged as `jni: ime inset = Npx`. Filter out `avc: denied ... nsfs` noise —
  it's SELinux chatter, not your app.
- Compile logs belong in `/tmp/opencode/<name>/`. Don't spam long polling
  loops; run one build and read the log.

---

## 3. The next project: reverse engineering

The next piece of work is **reverse engineering**, and the reference
toolchain for it already lives on this machine:

> **`/root/Forks/Seep-Reverse-Lab`** — Seep Reverse Lab v1.15.0

### What Seep Reverse Lab is

An "agent-native" reverse-engineering workbench: an MCP server plus skills,
knowledge base and setup scripts that let an agent do binary/APK/web
analysis with real tools instead of guessing.

- Remote: `git@github.com:easoyeb/Seep-Reverse-Lab.git`
- It registers an MCP server called `seep` exposing tools such as
  `seep_status`, `seep_apk_info`, `seep_apk_decompile` (JADX),
  `seep_apk_unpack` (apktool/smali), `seep_apk_smali_search`,
  `seep_apk_gen_hook` (Frida hooks), `seep_r2_*` (Radare2 disassembly /
  decompilation / diffing / assembling), PE triage/patch tools, and
  `seep_kb_*` for a 294-entry journal/playbook knowledge base.
- Its own docs: `INSTALL.md` (pick Pi Agent vs. DeepSeek Harness first —
  they are two different frameworks and the wiring differs), `AGENTS.md`
  (execution contract), `MANUAL/` (SOPs), `Tool/skill/` (skills such as
  `apkseep`, `exe-reverse`, `webseep`, `softseep`).

### The "lab:" gate — read this before doing anything

Seep has a deliberate, strict rule (`/root/Forks/Seep-Reverse-Lab/AGENTS.md`):

- **Only** a user message containing `lab：` / `lab:` / `实验：` / `进入实验：`
  enables "war mode" (acting with tools on a real target).
- Merely *mentioning* APK / DLL / 破解 / 脱壳 / hook does **not** enable it.
- Exiting is `退出实验` / `exit lab`.
- State is per-session memory, not a file. A new session starts disabled.

An agent working on the RE project must respect this: if the user talks about
reverse engineering without `lab：`, discuss or explain only, and ask once —
in one sentence — whether they want war mode. Do not start creating
analysis directories or running decompilers on your own initiative.

### Current readiness on this machine (checked, not assumed)

| Requirement | Status |
|---|---|
| Python 3.11+ with `import mcp` | ❌ Python 3.12.3 present, but **`mcp` module is missing** |
| Node.js 18+ | ✅ v22.23.1 |
| Java 11+ | ✅ 17.0.19 |
| `adb` | ✅ present (Android SDK) |
| `r2`, `jadx`, `apktool`, `frida` on PATH | ❌ all missing — Seep ships/provisions these; run its setup |
| Seep MCP server registered | ❌ not yet — no `~/.dsh` / `~/.pi` config present |

So before the RE work starts, someone must run Seep's own installer
(`setup/install.sh` on Linux) and confirm `python3 -c "import mcp"` works.
Expect the first real task to be *setting up the lab*, not analysing a
target. Do not pretend the tools are available before `seep_status` passes.

### How the two projects relate

This boilerplate is the **output side**: how to build a real Rust/egui
Android app. Reverse engineering is the **input side**: understanding,
interoperating with, or auditing an existing (often third-party) Android or
PE binary. If RE work needs a test app to point tools at, this project is a
known-good, fully-Rust Android target with a readable source tree to compare
the decompiled output against — a rare luxury in RE, where you normally
have no ground truth.

---

## 4. Rules for agents working here

These come from how this project was actually built; each one was learned the
hard way.

**Do**

- Build Rust before Gradle, always.
- Install and launch the APK, then **ask the user to test the UI**. Do not
  drive the UI through adb on their behalf.
- Commit after each meaningful step. Commits are the durable knowledge for
  future projects — write the *why*, and record measured numbers (sizes,
  timings) in the message.
- Keep changes inside the project directory.
- Verify claims. Every version, size and timing in this file was read from
  the machine; keep that habit.
- Use eframe's documented APIs (`Storage`, `persistence_path`,
  `CreationContext::storage`) rather than hand-rolled file formats.

**Don't**

- Don't add Kotlin. `kotlin-stdlib` is excluded in `app/build.gradle.kts`
  precisely because nothing uses it — if you genuinely add a Kotlin
  dependency, remove or scope that exclusion, or you'll get confusing
  `NoClassDefFoundError`s.
- Don't reintroduce Compose/androidx; the whole point is that they're absent.
- Don't test the soft keyboard with Java/Kotlin additions unless necessary —
  the current design forwards one inset integer and nothing more.
- Don't assume Seep's tools are installed. Check with `seep_status` first.

**egui API drift (0.37)**

| Old | Current |
|---|---|
| `Id::new(..)` | `Id::unique(..)` |
| `ctx.screen_rect()` | `ctx.viewport_rect()` |
| `ctx.available_rect()` | `ctx.content_rect()` |

---

## 5. Quick orientation

```
rust/src/lib.rs        the entire UI, theme, modal, bottom sheet, input bar
rust/src/android.rs    JNI bridge: files dir, system bars, IME height
rust/src/persist.rs    eframe Storage save/load
app/src/main/java/.../MainActivity.java   ~20 lines, forwards keyboard inset
app/src/main/AndroidManifest.xml          NativeActivity + lib_name=main
build-rust.sh          cross-compiles libmain.so into jniLibs
tools/make_icon.py     regenerates every launcher icon density
```

If you only remember one thing: **the APK is a prebuilt `.so` inside a shell
of Gradle packaging.** Everything you'd normally look for in Java is in
`rust/src/`.
