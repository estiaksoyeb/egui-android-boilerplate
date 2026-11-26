//! Aurora — a native egui app for Android.
//!
//! The whole UI is drawn by egui (no Compose, no XML layouts). Android's
//! `NativeActivity` dlopen()s `libmain.so` and calls `android_main`.
//!
//! Demonstrates: scrollable content, light/dark themes, a modal popup,
//! a bottom sheet, sliders, checkboxes, a combo box, progress bars,
//! radio buttons and a live clock/stopwatch.

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Layout, RichText, Sense, Stroke, Vec2,
};

#[cfg(target_os = "android")]
mod android;
mod persist;

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    android_logger::init_once(
        android_logger::Config::default().with_max_level(log::LevelFilter::Info),
    );
    log::info!("Aurora starting (egui/native)");

    // Keep a JVM/activity handle so the UI can talk to Android system APIs.
    android::init(&app);

    let options = eframe::NativeOptions {
        android_app: Some(app),
        persistence_path: persist::persistence_path(),
        ..Default::default()
    };
    if let Err(e) = eframe::run_native(
        "Aurora",
        options,
        // Restore here: `CreationContext::storage` is the documented hook.
        Box::new(|cc| Ok(Box::new(Aurora::restore(cc)))),
    ) {
        log::error!("eframe failed: {e}");
    }
}

// ─────────────────────────────── theme ───────────────────────────────

#[derive(Clone, Copy, PartialEq)]
enum Theme {
    Dark,
    Light,
}

/// Colours resolved from the active theme.
#[derive(Clone, Copy)]
struct Palette {
    bg: Color32,
    card: Color32,
    text: Color32,
    muted: Color32,
    line: Color32,
    sheet: Color32,
}

fn palette(t: Theme) -> Palette {
    match t {
        Theme::Dark => Palette {
            bg: Color32::from_rgb(0x0B, 0x0D, 0x14),
            card: Color32::from_rgb(0x18, 0x1D, 0x30),
            text: Color32::from_rgb(0xE9, 0xEC, 0xF5),
            muted: Color32::from_rgb(0xAE, 0xB6, 0xC9),
            line: Color32::from_rgb(0x2A, 0x31, 0x48),
            sheet: Color32::from_rgb(0x1E, 0x24, 0x3A),
        },
        Theme::Light => Palette {
            bg: Color32::from_rgb(0xF6, 0xF5, 0xFF),
            card: Color32::WHITE,
            text: Color32::from_rgb(0x16, 0x18, 0x1F),
            muted: Color32::from_rgb(0x5A, 0x5F, 0x70),
            line: Color32::from_rgb(0xE2, 0xE0, 0xF2),
            sheet: Color32::WHITE,
        },
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Screen {
    Home,
    Focus,
    Settings,
}

struct Aurora {
    screen: Screen,
    theme: Theme,
    /// Set when persisted fields change; cleared once written.
    dirty: bool,
    // popup / sheet
    show_new_event: bool,
    show_actions: bool,
    // demo state
    event_title: String,
    event_minutes: f32,
    event_remind: bool,
    event_kind: usize,
    // stopwatch
    running: bool,
    start: Option<std::time::Instant>,
    accumulated: f64,
    laps: Vec<f64>,
    // tasks
    tasks: Vec<(String, bool)>,
    // slider demo
    intensity: f32,
    notifications: bool,
    weekly_goal: i32,
    last_action: String,
    /// Draft text for the docked "add a task" bar.
    quick_add: String,
    /// Keyboard height sampled this frame, in points (`0` = hidden).
    keyboard_pts: f32,
    /// Height actually reserved, animated toward `keyboard_pts` so the layout
    /// follows the system keyboard instead of jumping.
    keyboard_shown_pts: f32,
    /// When the keyboard height last changed, used to drive repaints while
    /// the system animates the keyboard.
    ime_changed_at: Option<std::time::Instant>,
}

impl Aurora {
    /// Restore from eframe's [`Storage`](eframe::Storage), falling back to the
    /// sample data on first run. This is the documented restore point.
    fn restore(cc: &eframe::CreationContext<'_>) -> Self {
        let mut app = Aurora::default();
        if let Some(saved) = cc.storage.and_then(persist::load) {
            log::info!("persist: restored state from storage");
            app.theme = if saved.light { Theme::Light } else { Theme::Dark };
            app.weekly_goal = saved.weekly_goal;
            app.notifications = saved.notifications;
            app.intensity = saved.intensity;
            app.event_kind = saved.event_kind;
            if !saved.tasks.is_empty() {
                app.tasks = saved.tasks;
            }
        } else {
            log::info!("persist: no saved state, using defaults");
        }
        app
    }

    /// Snapshot the fields worth keeping.
    fn snapshot(&self) -> persist::Saved {
        persist::Saved::from(&*self)
    }
}

impl Default for Aurora {
    fn default() -> Self {
        Self {
            screen: Screen::Home,
            theme: Theme::Dark,
            dirty: false,
            show_new_event: false,
            show_actions: false,
            event_title: String::new(),
            event_minutes: 30.0,
            event_remind: true,
            event_kind: 0,
            running: false,
            start: None,
            accumulated: 0.0,
            laps: Vec::new(),
            tasks: vec![
                ("Drink water".into(), true),
                ("Read 10 pages".into(), false),
                ("Walk 6k steps".into(), true),
                ("Stretch".into(), false),
                ("No sugar".into(), false),
                ("Journal".into(), true),
            ],
            intensity: 0.6,
            notifications: true,
            weekly_goal: 5,
            last_action: "Welcome to Aurora".into(),
            quick_add: String::new(),
            keyboard_pts: 0.0,
            keyboard_shown_pts: 0.0,
            ime_changed_at: None,
        }
    }
}

impl Aurora {
    fn elapsed(&self) -> f64 {
        self.accumulated
            + self.start.map(|s| s.elapsed().as_secs_f64()).unwrap_or(0.0)
    }
}

impl eframe::App for Aurora {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let before = self.snapshot();
        let pal = palette(self.theme);

        // Build an egui Visuals from our palette.
        let mut v = match self.theme {
            Theme::Dark => egui::Visuals::dark(),
            Theme::Light => egui::Visuals::light(),
        };
        v.panel_fill = pal.bg;
        v.window_fill = pal.bg;
        v.extreme_bg_color = if self.theme == Theme::Dark {
            Color32::from_rgb(0x0A, 0x0C, 0x12)
        } else {
            Color32::from_rgb(0xEC, 0xEA, 0xFA)
        };
        v.override_text_color = Some(pal.text);
        v.widgets.noninteractive.bg_fill = pal.card;
        v.widgets.noninteractive.bg_stroke = Stroke::NONE;
        v.widgets.inactive.bg_fill = pal.card;
        v.widgets.hovered.bg_fill = VIOLET.gamma_multiply(0.5);
        ctx.set_visuals(v);
        sync_system_bars(self.theme);
        ctx.all_styles_mut(|s| {
            s.interaction.selectable_labels = false;
            s.spacing.item_spacing = egui::vec2(8.0, 8.0);
            s.spacing.button_padding = egui::vec2(12.0, 8.0);
        });

        // Sample the keyboard height once per frame. Android updates it from
        // the UI thread, possibly between frames, so compare and remember when
        // it last moved.
        let kb_pts = keyboard_inset_points(&ctx);
        if (kb_pts - self.keyboard_pts).abs() > 0.5 {
            self.keyboard_pts = kb_pts;
            self.ime_changed_at = Some(std::time::Instant::now());
        }
        // Follow the system keyboard animation. The inset jumps from 0 to
        // its final height in one callback; reserving that instantly makes
        // the layout snap, so ease toward it and keep repainting meanwhile.
        let dt = ctx.input(|i| i.stable_dt).min(0.1);
        if (self.keyboard_shown_pts - kb_pts).abs() > 0.5 {
            let t = (dt * 18.0).clamp(0.0, 1.0);
            self.keyboard_shown_pts += (kb_pts - self.keyboard_shown_pts) * t;
            ctx.request_repaint();
        } else {
            self.keyboard_shown_pts = kb_pts;
        }

        if self.running {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }

        // egui only redraws on input or on request, so while the system
        // animates the keyboard nothing would be drawn: the app shows stale
        // frames, or an undefined (black) surface after the animation ends.
        // Keep repainting for a moment after every inset change.
        if let Some(since) = self.ime_changed_at {
            if since.elapsed() < std::time::Duration::from_millis(450) {
                ctx.request_repaint();
            } else {
                self.ime_changed_at = None;
                ctx.request_repaint();
            }
        }

        // Safe area for the Android status bar.
        egui::Panel::top("safe")
            .show_separator_line(false)
            .frame(egui::Frame::NONE.fill(pal.bg))
            .show(ui, |ui| ui.set_height(28.0));

        // ── header ────────────────────────────────────────────
        egui::Panel::top("hdr")
            .show_separator_line(false)
            .frame(egui::Frame::NONE.fill(pal.bg).inner_margin(egui::Margin::symmetric(20, 4)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("aurora").size(30.0).strong().color(VIOLET));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        // theme toggle button
                        let label = if self.theme == Theme::Dark { "Light" } else { "Dark" };
                        if pill(ui, label, pal) {
                            self.theme = if self.theme == Theme::Dark { Theme::Light } else { Theme::Dark };
                        }
                    });
                });
                accent_rule(ui);
            });

        // ── docked input bar ──────────────────────────────────
        // Sits in its own bottom panel, outside the page scroll area, so the
        // page cannot scroll it away. The keyboard is handled by lifting the
        // whole row with a fixed-height margin *below* it: the row's own y
        // never changes while the keyboard animates, which is what stops
        // focus from being retargeted mid-animation.
        egui::Panel::bottom("input")
            .show_separator_line(false)
            .frame(
                egui::Frame::NONE
                    .fill(pal.bg)
                    .inner_margin(egui::Margin::symmetric(12, 6)),
            )
            .show(ui, |ui| {
                let row_w = ui.available_width();
                let btn_w = 76.0;
                let mut submit = false;
                let mut add = false;
                ui.horizontal(|ui| {
                    // Capture the row width first: `available_width` shrinks
                    // as widgets are added, which would misalign the button.
                    let resp = ui.add_sized(
                        egui::vec2(row_w - btn_w - 8.0, 46.0),
                        egui::TextEdit::singleline(&mut self.quick_add)
                            .id(egui::Id::unique("aurora_quick_add"))
                            .hint_text("Add a task…")
                            .margin(egui::Margin::symmetric(14, 12)),
                    );
                    submit = resp.lost_focus()
                        && ui.ctx().input(|i| i.key_pressed(egui::Key::Enter));
                    add = ui
                        .add_sized(
                            egui::vec2(btn_w, 46.0),
                            egui::Button::new(RichText::new("Add").color(Color32::WHITE)),
                        )
                        .clicked();
                });
                if submit || add {
                    let title = self.quick_add.trim().to_string();
                    if !title.is_empty() {
                        self.tasks.push((title.clone(), false));
                        self.last_action = format!("Added \"{title}\"");
                        self.quick_add.clear();
                    }
                }
            });

        // Reserve the keyboard's height above the nav bar. Its own panel, so
        // the input row above never moves when the height changes.
        if self.keyboard_shown_pts > 0.5 {
            let h = self.keyboard_shown_pts;
            egui::Panel::bottom("ime")
                .show_separator_line(false)
                .frame(egui::Frame::NONE.fill(pal.bg))
                .show(ui, |ui| ui.set_height(h));
        }

        // ── bottom nav ────────────────────────────────────────
        egui::Panel::bottom("nav")
            .show_separator_line(false)
            .frame(egui::Frame::NONE.fill(pal.card).inner_margin(egui::Margin::symmetric(12, 10)))
            .show(ui, |ui| {
                let row_w = ui.available_width();
                ui.horizontal(|ui| {
                    ui.set_width(row_w);
                    let w = (row_w - 16.0) / 3.0;
                    let items = [
                        ("Home", Screen::Home),
                        ("Focus", Screen::Focus),
                        ("Settings", Screen::Settings),
                    ];
                    for (label, sc) in items {
                        if nav_btn(ui, w, label, self.screen == sc, pal) {
                            self.screen = sc;
                        }
                    }
                });
            });

        // ── body (scrollable) ─────────────────────────────────
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(pal.bg))
            .show(ui, |ui| {
                let panel_w = ui.available_width();
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .max_width(panel_w)
                    .show(ui, |ui| {
                        egui::Frame::NONE
                            .inner_margin(egui::Margin::symmetric(12, 10))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                match self.screen {
                                    Screen::Home => self.home_ui(ui, pal),
                                    Screen::Focus => self.focus_ui(ui, pal),
                                    Screen::Settings => self.settings_ui(ui, pal),
                                }
                                ui.add_space(20.0);
                            });
                    });
            });

        // ── modal popup ───────────────────────────────────────
        if self.show_new_event {
            self.new_event_modal(&ctx);
        }

        // ── bottom sheet ──────────────────────────────────────
        if self.show_actions {
            self.actions_sheet(&ctx);
        }

        // Write through eframe's storage as soon as something changed, so a
        // force-stop doesn't lose the edit. `save` remains as the periodic
        // safety net eframe calls on its own schedule.
        if self.snapshot() != before {
            self.dirty = true;
            if let Some(storage) = frame.storage_mut() {
                persist::save(storage, &self.snapshot());
                self.dirty = false;
            }
        }
    }

    fn auto_save_interval(&self) -> std::time::Duration {
        std::time::Duration::from_secs(3)
    }

    /// eframe calls this on shutdown and every `auto_save_interval()`.
    /// We also write eagerly when `dirty`, so a force-stop can't lose data.
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        if !self.dirty {
            return;
        }
        persist::save(storage, &self.snapshot());
        self.dirty = false;
    }

    /// The colour eframe uses to clear the framebuffer before egui draws.
    ///
    /// The default is transparent. On Android the surface is opaque, so a
    /// transparent clear shows whatever was in the buffer — the black flash
    /// when the keyboard resize/repaint races the compositor.
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        let c = palette(self.theme).bg;
        [
            c.r() as f32 / 255.0,
            c.g() as f32 / 255.0,
            c.b() as f32 / 255.0,
            1.0,
        ]
    }
}

/// How many points at the bottom of the window the soft keyboard covers.
///
/// Android reports the exact height from `WindowInsets.Type.ime()` through
/// `MainActivity` (see `rust/src/android.rs`). `winit` cannot see insets at
/// all, and `adjustResize` does not actually shrink the window on every
/// device, so the height must be reserved explicitly.
///
/// `0` when the keyboard is hidden, and on every non-Android target.
fn keyboard_inset_points(ctx: &egui::Context) -> f32 {
    #[cfg(target_os = "android")]
    {
        let px = android::ime_inset_px() as f32;
        if px <= 0.0 {
            return 0.0;
        }
        // Reported in physical pixels; egui lays out in points.
        px / ctx.pixels_per_point()
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = ctx;
        0.0
    }
}

impl Aurora {
    // ── HOME ──
    fn home_ui(&mut self, ui: &mut egui::Ui, pal: Palette) {
        let (h, m, s) = local_hms();
        let done = self.tasks.iter().filter(|t| t.1).count();
        let total = self.tasks.len();
        let progress = if total == 0 { 0.0 } else { done as f32 / total as f32 };

        // Big hero with clock + progress
        card(ui, pal, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(6.0);
                ui.label(RichText::new(format!("{h:02}:{m:02}")).size(60.0).strong().color(pal.text));
                ui.label(RichText::new(format!(":{s:02}  ·  local time")).size(16.0).color(pal.muted));
                ui.add_space(12.0);
            });
            let bar_w = ui.available_width();
            ui.add(
                egui::ProgressBar::new(progress)
                    .text(format!("{done} / {total} tasks"))
                    .desired_width(bar_w),
            );
            ui.add_space(4.0);
        });

        ui.add_space(14.0);

        section_label(ui, "TODAY", pal);

        // quick action buttons → open sheet / modal
        let row_w = ui.available_width();
        let w = (row_w - 8.0) / 2.0;
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(row_w, 46.0), Sense::hover());
        let left = egui::Rect::from_min_size(rect.min, Vec2::new(w, 46.0));
        let right = egui::Rect::from_min_size(
            egui::pos2(rect.left() + w + 8.0, rect.top()),
            Vec2::new(w, 46.0),
        );
        if paint_btn(ui, left, "+  New event", VIOLET) {
            self.event_title.clear();
            self.show_new_event = true;
        }
        if paint_btn(ui, right, "*  Quick actions", INDIGO) {
            self.show_actions = true;
        }

        ui.add_space(6.0);

        // task checklist (scrollable page content)
        let mut changed = false;
        for (i, (name, done)) in self.tasks.iter_mut().enumerate() {
            let label = name.clone();
            let before = *done;
            card_tight(ui, pal, |ui| {
                ui.horizontal(|ui| {
                    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                    let c = if *done { TEAL } else { pal.line };
                    ui.painter().rect_filled(rect, CornerRadius::same(7), c);
                    if *done {
                        let c = rect.center();
                        let s = rect.width();
                        let p = |x: f32, y: f32| egui::pos2(c.x + x * s, c.y + y * s);
                        let stroke = Stroke::new(2.4, Color32::WHITE);
                        ui.painter().line_segment([p(-0.28, 0.02), p(-0.06, 0.24)], stroke);
                        ui.painter().line_segment([p(-0.06, 0.24), p(0.30, -0.22)], stroke);
                    }
                    let txt = ui.add(
                        egui::Label::new(
                            RichText::new(label)
                                .size(16.0)
                                .color(if *done { pal.muted } else { pal.text }),
                        )
                        .sense(Sense::click()),
                    );
                    if resp.clicked() || txt.clicked() {
                        *done = !*done;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("x").clicked() {
                            self.last_action = format!("Removed task #{}", i + 1);
                        }
                    });
                });
            });
            if *done != before {
                changed = true;
            }
            ui.add_space(6.0);
        }
        if changed {
            self.last_action = format!("{} / {} done", self.tasks.iter().filter(|t| t.1).count(), self.tasks.len());
        }

        ui.add_space(10.0);
        section_label(ui, "STATUS", pal);
        card(ui, pal, |ui| {
            // Not a widget: nothing here should take focus or be a drag
            // target. While the keyboard animates the page relayouts under
            // the finger, and an interactive label/drag area there makes
            // focus bounce between the text field and this card.
            ui.add(
                egui::Label::new(
                    RichText::new(format!("Last action: {}", self.last_action)).color(pal.muted),
                )
                .selectable(false)
                .sense(Sense::hover()),
            );
            ui.add_space(6.0);
            // `Sense::drag` on a slider inside a scroll area turns a drifting
            // tap into a drag. On touch, require a real drag to engage.
            ui.add(egui::Slider::new(&mut self.intensity, 0.0..=1.0).text("Intensity"));
        });
    }

    // ── FOCUS (stopwatch) ──
    fn focus_ui(&mut self, ui: &mut egui::Ui, pal: Palette) {
        let t = self.elapsed();
        card(ui, pal, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(8.0);
                ui.label(RichText::new(fmt_time(t)).size(54.0).strong().color(TEAL));
                ui.add_space(14.0);
                let row_w = ui.available_width();
                ui.horizontal(|ui| {
                    ui.set_width(row_w);
                    let bw = (row_w - 12.0) / 2.0;
                    if primary_btn(ui, bw, 50.0, if self.running { "Pause" } else { "Start" }, VIOLET) {
                        if self.running {
                            self.accumulated = self.elapsed();
                            self.start = None;
                            self.running = false;
                        } else {
                            self.start = Some(std::time::Instant::now());
                            self.running = true;
                        }
                    }
                    if primary_btn(ui, bw, 50.0, "Lap", INDIGO) && self.running {
                        self.laps.push(self.elapsed());
                    }
                });
                ui.add_space(6.0);
                if ui.add(egui::Button::new(RichText::new("Reset").color(pal.muted))).clicked() {
                    self.running = false;
                    self.start = None;
                    self.accumulated = 0.0;
                    self.laps.clear();
                }
                ui.add_space(6.0);
            });
        });

        if !self.laps.is_empty() {
            ui.add_space(14.0);
            section_label(ui, "LAPS", pal);
            card(ui, pal, |ui| {
                for (i, l) in self.laps.iter().rev().take(10).enumerate() {
                    let n = self.laps.len() - i;
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("#{n}")).color(pal.muted).monospace());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(fmt_time(*l)).color(pal.text).monospace());
                        });
                    });
                }
            });
        }

        ui.add_space(14.0);
        section_label(ui, "WHY IT WORKS", pal);
        hud_card(ui, pal, "Native egui", "Everything on screen — sliders, sheets, modals — is immediate-mode Rust. No XML, no View system.");
    }

    // ── SETTINGS ──
    fn settings_ui(&mut self, ui: &mut egui::Ui, pal: Palette) {
        section_label(ui, "APPEARANCE", pal);
        card(ui, pal, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Theme").color(pal.text));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    egui::ComboBox::from_id_salt("theme_combo")
                        .selected_text(if self.theme == Theme::Dark { "Dark" } else { "Light" })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.theme, Theme::Dark, "Dark");
                            ui.selectable_value(&mut self.theme, Theme::Light, "Light");
                        });
                });
            });
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(RichText::new("Accent intensity").color(pal.text));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add(egui::Slider::new(&mut self.intensity, 0.0..=1.0).show_value(false));
                });
            });
        });

        ui.add_space(14.0);
        section_label(ui, "BEHAVIOUR", pal);
        card(ui, pal, |ui| {
            ui.checkbox(&mut self.notifications, RichText::new("Notifications").color(pal.text));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Weekly goal").color(pal.text));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    egui::ComboBox::from_id_salt("goal_combo")
                        .selected_text(format!("{} days", self.weekly_goal))
                        .show_ui(ui, |ui| {
                            for g in [3, 4, 5, 6, 7] {
                                ui.selectable_value(&mut self.weekly_goal, g, format!("{g} days"));
                            }
                        });
                });
            });
            ui.add_space(6.0);
            ui.label(RichText::new("Event type").color(pal.text));
            for (i, name) in ["Work", "Personal", "Health"].iter().enumerate() {
                ui.radio_value(&mut self.event_kind, i, RichText::new(*name).color(pal.text));
            }
        });

        ui.add_space(14.0);
        section_label(ui, "ABOUT", pal);
        card(ui, pal, |ui| {
            for (k, v) in [
                ("UI", "egui 0.37"),
                ("Framework", "eframe (glow)"),
                ("Activity", "NativeActivity"),
                ("Bridge", "android_main → libmain.so"),
            ] {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(k).color(pal.muted));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(v).color(TEAL).monospace());
                    });
                });
            }
        });
    }

    // ── MODAL ──
    fn new_event_modal(&mut self, ctx: &egui::Context) {
        let pal = palette(self.theme);
        let mut close = false;
        egui::Modal::new(egui::Id::unique("aurora_modal")).show(ctx, |ui| {
            ui.set_width(300.0);
            ui.label(RichText::new("New event").size(22.0).strong().color(pal.text));
            ui.add_space(10.0);
            ui.label(RichText::new("Title").color(pal.muted));
            ui.add(
                egui::TextEdit::singleline(&mut self.event_title)
                    .hint_text("e.g. Morning run")
                    .desired_width(ui.available_width()),
            );
            ui.add_space(8.0);
            ui.label(RichText::new("Duration").color(pal.muted));
            ui.add(egui::Slider::new(&mut self.event_minutes, 5.0..=120.0).suffix(" min").step_by(5.0));
            ui.add_space(6.0);
            ui.checkbox(&mut self.event_remind, RichText::new("Remind me").color(pal.text));
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if ui.add(egui::Button::new(RichText::new("Cancel").color(pal.muted))).clicked() {
                    close = true;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if primary_btn(ui, 110.0, 40.0, "Create", VIOLET) {
                        let title = if self.event_title.trim().is_empty() {
                            "Untitled event".to_string()
                        } else {
                            self.event_title.trim().to_string()
                        };
                        self.last_action = format!(
                            "Created \"{}\" · {} min{}",
                            title,
                            self.event_minutes as i32,
                            if self.event_remind { " · reminder" } else { "" }
                        );
                        self.tasks.push((title, false));
                        close = true;
                    }
                });
            });
        });
        if close {
            self.show_new_event = false;
        }
    }

    // ── BOTTOM SHEET ──
    fn actions_sheet(&mut self, ctx: &egui::Context) {
        let pal = palette(self.theme);
        let screen = ctx.content_rect();
        let mut close = false;

        // Dim the background.
        let mut dim = egui::Area::new(egui::Id::unique("aurora_sheet_dim"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.left_top())
            .interactable(true);
        dim = dim.constrain(false);
        dim.show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(rect, CornerRadius::ZERO, Color32::from_black_alpha(140));
            if resp.clicked() {
                close = true;
            }
        });

        egui::Area::new(egui::Id::unique("aurora_sheet"))
            .order(egui::Order::Foreground)
            .anchor(Align2::LEFT_BOTTOM, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(screen.width());
                egui::Frame::NONE
                    .fill(pal.sheet)
                    .corner_radius(CornerRadius {
                        nw: 24,
                        ne: 24,
                        sw: 0,
                        se: 0,
                    })
                    .inner_margin(egui::Margin::same(20))
                    .show(ui, |ui| {
                        // grabber
                        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 18.0), Sense::hover());
                        ui.painter().rect_filled(
                            egui::Rect::from_center_size(r.center(), Vec2::new(40.0, 5.0)),
                            CornerRadius::same(3),
                            pal.line,
                        );
                        ui.add_space(6.0);
                        ui.label(RichText::new("Quick actions").size(20.0).strong().color(pal.text));
                        ui.add_space(8.0);

                        let actions = [
                            ("+", "New task", "Add to today's list"),
                            (">", "Start focus", "Begin a focus session"),
                            ("T", "Toggle theme", "Switch light / dark"),
                            ("R", "Reset day", "Clear all completions"),
                        ];
                        for (icon, title, sub) in actions {
                            let (rect, resp) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), 56.0),
                                Sense::click(),
                            );
                            if resp.hovered() {
                                ui.painter().rect_filled(rect, CornerRadius::same(14), pal.card);
                            }
                            ui.painter().text(
                                egui::pos2(rect.left() + 12.0, rect.center().y),
                                Align2::LEFT_CENTER,
                                icon,
                                FontId::proportional(22.0),
                                VIOLET,
                            );
                            ui.painter().text(
                                egui::pos2(rect.left() + 52.0, rect.center().y - 9.0),
                                Align2::LEFT_CENTER,
                                title,
                                FontId::proportional(16.0),
                                pal.text,
                            );
                            ui.painter().text(
                                egui::pos2(rect.left() + 52.0, rect.center().y + 10.0),
                                Align2::LEFT_CENTER,
                                sub,
                                FontId::proportional(12.0),
                                pal.muted,
                            );
                            if resp.clicked() {
                                match title {
                                    "New task" => {
                                        self.tasks.push(("New task".into(), false));
                                        self.last_action = "Added a task".into();
                                    }
                                    "Start focus" => {
                                        self.screen = Screen::Focus;
                                        self.start = Some(std::time::Instant::now());
                                        self.running = true;
                                        self.last_action = "Focus started".into();
                                    }
                                    "Toggle theme" => {
                                        self.theme = if self.theme == Theme::Dark { Theme::Light } else { Theme::Dark };
                                    }
                                    "Reset day" => {
                                        for t in self.tasks.iter_mut() {
                                            t.1 = false;
                                        }
                                        self.last_action = "Day reset".into();
                                    }
                                    _ => {}
                                }
                                close = true;
                            }
                        }
                        ui.add_space(10.0);
                        if ui
                            .add_sized(
                                [ui.available_width(), 44.0],
                                egui::Button::new(RichText::new("Close").color(pal.text)),
                            )
                            .clicked()
                        {
                            close = true;
                        }
                    });
            });

        if close {
            self.show_actions = false;
        }
    }
}

// ─────────────────────────────── ui helpers ───────────────────────────────

/// Tell Android to use dark vs light status/navigation-bar icons for the theme.
fn sync_system_bars(theme: Theme) {
    use std::sync::atomic::{AtomicU8, Ordering};
    static LAST: AtomicU8 = AtomicU8::new(0xFF);
    let want = match theme {
        Theme::Dark => 1u8,  // light (white) icons on the dark background
        Theme::Light => 0u8, // dark icons on the light background
    };
    if LAST.load(Ordering::Relaxed) != want {
        LAST.store(want, Ordering::Relaxed);
        #[cfg(target_os = "android")]
        android::set_light_system_bars(want == 1);
    }
}

const VIOLET: Color32 = Color32::from_rgb(0x7C, 0x5C, 0xFF);
const INDIGO: Color32 = Color32::from_rgb(0x4F, 0x6B, 0xFF);
const TEAL: Color32 = Color32::from_rgb(0x23, 0xC4, 0xB9);

fn card(ui: &mut egui::Ui, pal: Palette, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::NONE
        .fill(pal.card)
        .corner_radius(CornerRadius::same(22))
        .inner_margin(egui::Margin::same(16))
        .show(ui, |ui| {
            add(ui);
        });
}

fn card_tight(ui: &mut egui::Ui, pal: Palette, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::NONE
        .fill(pal.card)
        .corner_radius(CornerRadius::same(16))
        .inner_margin(egui::Margin::symmetric(14, 8))
        .show(ui, |ui| {
            add(ui);
        });
}

fn hud_card(ui: &mut egui::Ui, pal: Palette, title: &str, body: &str) {
    card(ui, pal, |ui| {
        ui.label(RichText::new(title).size(18.0).strong().color(VIOLET));
        ui.add_space(4.0);
        ui.label(RichText::new(body).color(pal.muted));
    });
}

fn section_label(ui: &mut egui::Ui, text: &str, pal: Palette) {
    ui.label(RichText::new(text).small().strong().color(pal.muted));
    ui.add_space(2.0);
}

/// Thin violet→indigo→teal accent line under the header (drawn, not a frame stroke).
fn accent_rule(ui: &mut egui::Ui) {
    const VIOLET: Color32 = Color32::from_rgb(0x7C, 0x5C, 0xFF);
    const INDIGO: Color32 = Color32::from_rgb(0x4F, 0x6B, 0xFF);
    const TEAL: Color32 = Color32::from_rgb(0x23, 0xC4, 0xB9);

    ui.add_space(2.0);
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 3.0), Sense::hover());
    let steps = 64;
    let step_w = r.width() / steps as f32;
    for i in 0..steps {
        let t = i as f32 / (steps - 1) as f32;
        let (a, b, u) = if t < 0.5 {
            (VIOLET, INDIGO, t * 2.0)
        } else {
            (INDIGO, TEAL, (t - 0.5) * 2.0)
        };
        let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * u) as u8;
        let c = Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()));
        let seg = egui::Rect::from_min_size(
            egui::pos2(r.left() + step_w * i as f32, r.top()),
            Vec2::new(step_w + 0.5, 3.0),
        );
        ui.painter().rect_filled(seg, CornerRadius::ZERO, c);
    }
}

fn pill(ui: &mut egui::Ui, label: &str, pal: Palette) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(78.0, 30.0), Sense::click());
    ui.painter().rect_filled(rect, CornerRadius::same(15), pal.card);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(13.0),
        pal.text,
    );
    resp.clicked()
}

/// Draw a button in an explicit rect and report a click.
fn paint_btn(ui: &egui::Ui, rect: egui::Rect, label: &str, color: Color32) -> bool {
    let painter = ui.painter();
    let resp = ui.interact(rect, egui::Id::unique(label), Sense::click());
    let fill = if resp.hovered() { color.gamma_multiply(1.15) } else { color };
    painter.rect_filled(rect, CornerRadius::same(15), fill);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(17.0),
        Color32::WHITE,
    );
    resp.clicked()
}

fn primary_btn(ui: &mut egui::Ui, w: f32, h: f32, label: &str, color: Color32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let fill = if resp.hovered() { color.gamma_multiply(1.15) } else { color };
    ui.painter().rect_filled(rect, CornerRadius::same(15), fill);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(17.0),
        Color32::WHITE,
    );
    resp.clicked()
}

fn nav_btn(ui: &mut egui::Ui, w: f32, label: &str, active: bool, pal: Palette) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 46.0), Sense::click());
    let col = if active { VIOLET } else { pal.muted };
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(16.0),
        col,
    );
    if active {
        let y = rect.bottom() - 4.0;
        ui.painter().line_segment(
            [egui::pos2(rect.center().x - 16.0, y), egui::pos2(rect.center().x + 16.0, y)],
            Stroke::new(3.0, VIOLET),
        );
    }
    resp.clicked()
}

/// Local wall-clock time via libc::localtime_r (honours the device timezone).
fn local_hms() -> (u64, u64, u64) {
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&now, &mut tm).is_null() {
            let secs = now as u64 % 86400;
            return (secs / 3600 % 24, secs / 60 % 60, secs % 60);
        }
        (tm.tm_hour as u64, tm.tm_min as u64, tm.tm_sec as u64)
    }
}

fn fmt_time(t: f64) -> String {
    let m = (t / 60.0) as u64;
    let s = (t % 60.0) as u64;
    let c = ((t * 100.0) % 100.0) as u64;
    format!("{m:02}:{s:02}.{c:02}")
}

