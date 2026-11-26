# egui notes & Android gotchas

Practical things learned while building this template. Each entry is something
that actually broke, not theory.

---

## egui basics worth knowing

**Immediate mode.** The whole UI is one function that runs every frame. There is
no widget tree to mutate — you read state, draw, and respond to input in a
single pass. Consequence: never do expensive work inside `ui()`; cache it in
your struct or in `egui::Context::data`.

**`Ui` vs `Context`.**
- `Context` (`ctx`) — global: input, repaint requests, styles, fonts, ids.
- `Ui` — a region with a cursor and a `max_rect`. Widgets are placed at the
  cursor and advance it.

**Layout sizing is the #1 source of bugs.** A `Ui` has a `max_rect` (the space
it may occupy) and a `min_rect` (what it has actually used). Widgets can force
the `max_rect` to grow. Once grown, a parent **cannot shrink it back** — see the
`INFINITY` trap below.

**Ids.** Most widgets derive an id from their position. Two identical widgets in
the same spot collide. Use `Id::unique(...)` / `ui.push_id(...)` to disambiguate.
`Id::new` is deprecated in 0.37 in favour of `Id::unique`.

**Repaint economy.** egui redraws on input, and otherwise only when asked:

```rust
ctx.request_repaint();                              // next frame ASAP
ctx.request_repaint_after(Duration::from_millis(500)); // lazy ticking
```

A clock only needs the lazy variant.

---

## Android / eframe specific

### `android_main` is the entry point

Not `main()`. And the library **must** be named `main`:

```toml
[lib]
name = "main"
crate-type = ["cdylib"]
```

because the manifest says `android.app.lib_name = "main"` and Android looks for
`libmain.so`.

### Almost no Java — but the keyboard needs it

App logic all lives in the `.so`. There is exactly one Java class,
`MainActivity`, and it only exists because the soft-keyboard inset cannot be
obtained any other way: an `OnApplyWindowInsetsListener` is a Java interface,
so it cannot be implemented from Rust without `define_class` gymnastics.
`winit` gives nothing here — `set_ime_cursor_area` is an empty stub on Android
and no insets are exposed. Prefer JNI for everything else (see
`rust/src/android.rs`).

### The keyboard needs a repaint, not just an inset

Relaying the inset is only half of it. egui repaints on input or on request,
so while the system animates the keyboard nothing redraws: the app shows stale
(or black) frames until the animation ends. If the keyboard feels slow or
flashes, that's the missing piece — request a repaint for as long as the inset
is changing.

### Sliders steal focus inside scroll areas

`Slider` uses `Sense::drag()`. Inside a `ScrollArea`, a tap that drifts a few
pixels (which is every tap on a phone, but especially while the layout is
moving) registers as a drag and pulls focus away from whatever had it. If you
have a text field and a slider on the same page, that shows up as the keyboard
flickering. Keep pure text as `Sense::hover()` + `selectable(false)`.

### Don't rely on `adjustResize` alone

Setting `windowSoftInputMode="adjustResize"` suggests the window shrinks with
the keyboard. On the device this template was built on it does not: the
surface keeps its full height and the keyboard simply covers the bottom. Any
bottom-docked widget must reserve the inset itself.

### eframe has no storage path on Android

`eframe::storage_dir()` returns `None` for `OS::Android | OS::IOS`. You must set
`NativeOptions::persistence_path` yourself, which means asking Java for
`getFilesDir()`. This is the single unavoidable platform `#[cfg]`.

### The status bar is a hand-managed inset

`winit` on Android does not yet expose window insets, so this template reserves
a fixed `Panel::top("safe")` spacer. It is not adaptive to notch height or
landscape; treat it as a placeholder.

### Debug builds are enormous

A debug `.so` pulls in unstripped DWARF for every crate. It can exceed 200 MB.
Always ship `--release`; `build-rust.sh` does.

---

## Pitfalls that cost real time here

### ⚠️ `desired_width(f32::INFINITY)` breaks the whole page

```rust
ui.add(ProgressBar::new(p).desired_width(f32::INFINITY)); // DON'T
```

An infinite desired width makes the placer expand the region's `max_rect` to
infinity. **Every widget laid out afterwards** on that page then overflows off
screen. The symptom looks like "my cards are too wide" long after the real cause.

Fix: use a concrete width.

```rust
let w = ui.available_width();
ui.add(ProgressBar::new(p).desired_width(w));
```

### ⚠️ `available_width()` inside `horizontal` is the *remaining* width

```rust
ui.horizontal(|ui| {
    let w = (ui.available_width() - 8.0) / 2.0;  // shrinks after each widget!
    btn(ui, w, "A");
    btn(ui, w, "B");   // different width
});
```

Capture the row width **before** entering the layout, then constrain the row.

### ⚠️ `ui.set_width()` cannot shrink an already-expanded region

The placer does `region.max_rect |= region.min_rect`. If a child already claimed
full width, telling it to be narrower afterwards is a no-op. Set the bound
*before* the child grows — via `UiBuilder::new().max_rect(...)` or a parent
with a fixed width.

### ⚠️ Panels draw separator hairlines by default

`Panel::top/bottom` paint a 1px line using `visuals.widgets.noninteractive.bg_stroke`.
If you want a seamless header:

```rust
Panel::top("hdr").show_separator_line(false)
```

### ⚠️ Missing glyphs render as tofu boxes

egui's default font is a subset. Characters like `✓ ✕ ⚡ ☾➕` are **not** in it
and show as squares. Either bundle a font that has them, or draw the symbol:

```rust
// painted tickmark instead of the "✓" character
ui.painter().line_segment([p(-0.28, 0.02), p(-0.06, 0.24)], stroke);
ui.painter().line_segment([p(-0.06, 0.24), p(0.30, -0.22)], stroke);
```

Emoji are especially unreliable on Android's egui setup.

### ⚠️ Text is drag-selectable by default on touch

A small finger movement selects labels, leaving blue highlight everywhere:

```rust
ctx.all_styles_mut(|s| s.interaction.selectable_labels = false);
```

### ⚠️ `ctx.screen_rect()` → `ctx.content_rect()` in 0.37

The old name is gone; use `content_rect()` for the drawable area.

---

## Useful patterns from this app

```rust
// rounded card
egui::Frame::NONE.fill(pal.card)
    .corner_radius(CornerRadius::same(22))
    .inner_margin(egui::Margin::same(16))
    .show(ui, |ui| { /* … */ });

// modal dialog
egui::Modal::new(Id::unique("new_event")).show(ctx, |ui| { /* … */ });

// bottom sheet = Area anchored to the bottom edge
egui::Area::new(Id::unique("sheet"))
    .order(egui::Order::Foreground)
    .anchor(Align2::LEFT_BOTTOM, Vec2::ZERO)
    .show(ctx, |ui| { /* … */ });

// two equal buttons without layout surprises
let row_w = ui.available_width();
let w = (row_w - 8.0) / 2.0;
let (rect, _) = ui.allocate_exact_size(Vec2::new(row_w, 46.0), Sense::hover());
let left  = Rect::from_min_size(rect.min, Vec2::new(w, 46.0));
let right = Rect::from_min_size(pos2(rect.left() + w + 8.0, rect.top()), Vec2::new(w, 46.0));
```

---

## Debugging on device

```sh
adb logcat | grep -E "aurora|main::|jni:|persist:|AndroidRuntime"
```

`log::info!` from Rust shows up under the `main::<module>` tag because the
library is called `main`. Panics surface as `AndroidRuntime: FATAL EXCEPTION`
with a Rust backtrace if symbols are present.

To inspect persisted state:

```sh
adb shell run-as <your.package> cat files/aurora.ron
```
