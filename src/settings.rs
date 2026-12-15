//! Settings window: override counter, today's timeline with draggable breaks,
//! and office hours. Runs as its own short-lived process (`--settings`) so the
//! tray process never loads a GPU or UI toolkit.

use crate::{
    install,
    model::{self, Break, Config, State, Theme, hhmm},
    store::{self, CONFIG, STATE, Watch},
    win,
};
use eframe::egui::{
    self, Color32, CornerRadius, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2,
};

const SNAP: f32 = 5.0;
const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

pub fn run() {
    if !win::single_instance("Local\\Pomogularity.Settings") {
        return;
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Pomogularity")
            .with_inner_size([820.0, 680.0])
            .with_icon(icon()),
        ..Default::default()
    };
    let _ = eframe::run_native(
        "Pomogularity",
        options,
        Box::new(|_| Ok(Box::new(Settings::default()))),
    );
}

#[derive(Default)]
struct Settings {
    cfg: Config,
    state: State,
    watch_cfg: Watch,
    watch_state: Watch,
    /// `state.json` was read at least once; see `store::may_write`.
    state_ok: bool,
    /// Break being dragged on the timeline and the unspent drag in minutes.
    drag: Option<(usize, f32)>,
    /// Theme whose visuals are set on the context, so they are set only on change.
    applied: Option<Theme>,
    /// Result of the last Install click.
    installed: Option<Result<(), String>>,
}

impl eframe::App for Settings {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.reload();
        if self.applied != Some(self.cfg.theme) {
            ui.ctx().set_visuals(visuals(self.cfg.theme));
            self.applied = Some(self.cfg.theme);
        }
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs(1));
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                self.counter(ui);
                ui.separator();
                ui.heading(format!("Today, {}", self.state.date));
                self.timeline(ui);
                ui.add_space(8.0);
                self.break_list(ui);
                ui.separator();
                self.office_hours(ui);
                ui.separator();
                self.windows(ui);
                ui.separator();
                research(ui);
            });
        });
    }
}

impl Settings {
    fn reload(&mut self) {
        if store::refresh(CONFIG, &mut self.watch_cfg, &mut self.cfg) {
            self.cfg.sanitize();
        }
        if self.drag.is_none() {
            self.state_ok |= store::refresh(STATE, &mut self.watch_state, &mut self.state);
        }
        if store::may_write(self.state_ok, STATE)
            && model::roll_day(&mut self.state, &self.cfg, &win::now().date)
        {
            self.save_state();
        }
    }

    /// Save without reordering, so list rows stay under the cursor while editing.
    fn save_state(&mut self) {
        let _ = store::save(STATE, &self.state);
        self.watch_state.mark(STATE);
        // What we wrote is now the truth; later day rolls may write again.
        self.state_ok = true;
    }

    fn save_cfg(&mut self) {
        let _ = store::save(CONFIG, &self.cfg);
        self.watch_cfg.mark(CONFIG);
    }

    fn counter(&self, ui: &mut egui::Ui) {
        let red = palette(self.cfg.theme).red;
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(self.state.overrides.to_string())
                    .size(96.0)
                    .strong()
                    .color(red),
            );
            ui.vertical(|ui| {
                ui.add_space(28.0);
                ui.label(RichText::new("breaks overridden").size(22.0).color(red));
                ui.label("All time. Each override snoozes the break by 1 hour.");
            });
        });
    }

    /// Start menu, Installed apps and start with Windows.
    fn windows(&mut self, ui: &mut egui::Ui) {
        ui.heading("Windows");
        if install::is_installed_copy() {
            let mut on = install::autostart();
            if ui.checkbox(&mut on, "Start with Windows").changed() {
                let _ = install::set_autostart(on);
            }
            ui.label(
                "Installed for you. To remove it, use Windows Settings → Apps → Installed apps.",
            );
            return;
        }
        match &self.installed {
            Some(Ok(())) => {
                ui.label("Installed. Pomogularity now runs from the Start menu and starts with Windows. You can delete this copy.");
            }
            Some(Err(e)) => {
                ui.colored_label(palette(self.cfg.theme).red, format!("Install failed: {e}"));
            }
            None => {}
        }
        ui.label(format!(
            "Install copies Pomogularity to {}, adds it to the Start menu and Installed apps, and starts it with Windows. No admin rights needed. Run a newer version and click Install again to update.",
            install::dir().display()
        ));
        if ui.button("Install for this user").clicked() {
            self.installed = Some(install::install().map_err(|e| e.to_string()));
        }
    }

    fn timeline(&mut self, ui: &mut egui::Ui) {
        let pal = palette(self.cfg.theme);
        let (lo, hi) = (self.cfg.office_start as f32, self.cfg.office_end as f32);
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 90.0), Sense::hover());
        // Inset so the first and last hour labels are not clipped.
        let bar = Rect::from_min_max(
            rect.min + Vec2::new(20.0, 18.0),
            rect.max - Vec2::new(20.0, 0.0),
        );
        let px_per_min = bar.width() / (hi - lo).max(1.0);
        let x = |m: f32| bar.left() + (m - lo) * px_per_min;
        let p = ui.painter_at(rect);

        p.rect_filled(bar, CornerRadius::same(4), pal.track);
        let lunch = Rect::from_x_y_ranges(
            x(self.cfg.lunch_start as f32)..=x(self.cfg.lunch_end as f32),
            bar.y_range(),
        );
        p.rect_filled(lunch, CornerRadius::ZERO, pal.lunch);
        p.text(
            lunch.center(),
            egui::Align2::CENTER_CENTER,
            "Lunch",
            egui::FontId::proportional(13.0),
            pal.lunch_text,
        );
        for h in (self.cfg.office_start.div_ceil(60))..=(self.cfg.office_end / 60) {
            let hx = x((h * 60) as f32);
            p.line_segment(
                [Pos2::new(hx, bar.top()), Pos2::new(hx, bar.top() + 6.0)],
                Stroke::new(1.0, pal.tick),
            );
            p.text(
                Pos2::new(hx, rect.top()),
                egui::Align2::CENTER_TOP,
                format!("{h}:00"),
                egui::FontId::proportional(12.0),
                pal.tick,
            );
        }

        let mut dropped = false;
        for i in 0..self.state.breaks.len() {
            let b = &self.state.breaks[i];
            let r = Rect::from_x_y_ranges(
                x(b.start as f32)..=x(b.end() as f32).max(x(b.start as f32) + 4.0),
                bar.shrink(10.0).y_range(),
            );
            // Wider hit area than the drawn block, so short breaks are easy to grab.
            let resp = ui.interact(
                r.expand2(Vec2::new(5.0, 0.0)),
                ui.scope_id().with(("break", i)),
                Sense::drag(),
            );
            let color = if b.overridden {
                pal.red
            } else if resp.hovered() || resp.dragged() {
                pal.brk_hot
            } else {
                pal.brk
            };
            p.rect_filled(r, CornerRadius::same(3), color);
            p.rect_stroke(
                r,
                CornerRadius::same(3),
                Stroke::new(1.0, pal.edge),
                StrokeKind::Inside,
            );
            let tip = format!(
                "{} – {}{}",
                hhmm(b.start),
                hhmm(b.end()),
                if b.overridden { " (overridden)" } else { "" }
            );
            let resp = resp.on_hover_text(tip);
            if b.overridden {
                continue;
            }
            if resp.dragged() {
                let acc = self.drag.map_or(0.0, |(_, a)| a) + resp.drag_delta().x / px_per_min;
                let steps = (acc / SNAP).trunc();
                let b = &mut self.state.breaks[i];
                let max = self.cfg.office_end.saturating_sub(b.dur) as f32;
                let moved = ((b.start as f32 + steps * SNAP) / SNAP).round() * SNAP;
                b.start = moved.clamp(lo, max.max(lo)) as u32;
                self.drag = Some((i, acc - steps * SNAP));
            }
            if resp.drag_stopped() {
                dropped = true;
            }
        }
        let now = win::now().minute as f32;
        if (lo..=hi).contains(&now) {
            p.line_segment(
                [
                    Pos2::new(x(now), bar.top()),
                    Pos2::new(x(now), bar.bottom()),
                ],
                Stroke::new(2.0, pal.now),
            );
        }
        if dropped {
            self.drag = None;
            self.state.breaks.sort_by_key(|b| b.start);
            self.save_state();
        }
    }

    fn break_list(&mut self, ui: &mut egui::Ui) {
        let red = palette(self.cfg.theme).red;
        let (lo, hi) = (self.cfg.office_start, self.cfg.office_end);
        let mut changed = false;
        let mut remove = None;
        egui::Grid::new("breaks").striped(true).show(ui, |ui| {
            ui.strong("Start");
            ui.strong("Minutes");
            ui.strong("");
            ui.end_row();
            for (i, b) in self.state.breaks.iter_mut().enumerate() {
                ui.add_enabled_ui(!b.overridden, |ui| {
                    changed |= commit(&time_edit(ui, &mut b.start, lo, hi.saturating_sub(b.dur)));
                });
                ui.add_enabled_ui(!b.overridden, |ui| {
                    let r = ui.add(egui::DragValue::new(&mut b.dur).range(1..=60));
                    if r.changed() {
                        // Keep the longer break inside office hours.
                        b.start = b.start.min(hi.saturating_sub(b.dur)).max(lo);
                    }
                    changed |= commit(&r);
                });
                if b.overridden {
                    ui.label(RichText::new("overridden").color(red));
                } else if ui.button("Remove").clicked() {
                    remove = Some(i);
                }
                ui.end_row();
            }
        });
        let mut resort = false;
        if let Some(i) = remove {
            self.state.breaks.remove(i);
            changed = true;
        }
        ui.horizontal(|ui| {
            if ui.button("Add break").clicked() {
                let start = self.state.breaks.iter().map(Break::end).max().unwrap_or(lo) + 30;
                self.state.breaks.push(Break {
                    start: start.min(hi.saturating_sub(5)),
                    dur: 5,
                    overridden: false,
                });
                changed = true;
                resort = true;
            }
            if ui.button("Reset to recommended").clicked() {
                // Overridden breaks stay red; their recommended slot is not added again.
                let overridden: Vec<Break> = self
                    .state
                    .breaks
                    .iter()
                    .filter(|b| b.overridden)
                    .cloned()
                    .collect();
                let fresh = model::recommended(&self.cfg)
                    .into_iter()
                    .filter(|r| overridden.iter().all(|o| o.start != r.start));
                self.state.breaks = overridden.iter().cloned().chain(fresh).collect();
                changed = true;
                resort = true;
            }
        });
        if resort {
            self.state.breaks.sort_by_key(|b| b.start);
        }
        if changed {
            self.save_state();
        }
    }

    fn office_hours(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        let c = &mut self.cfg;
        ui.heading("Office hours");
        ui.horizontal(|ui| {
            for (day, on) in DAYS.iter().zip(c.work_days.iter_mut()) {
                changed |= ui.checkbox(on, *day).changed();
            }
        });
        egui::Grid::new("hours").show(ui, |ui| {
            ui.label("Work");
            changed |= commit(&time_edit(
                ui,
                &mut c.office_start,
                0,
                c.office_end.saturating_sub(60),
            ));
            changed |= commit(&time_edit(
                ui,
                &mut c.office_end,
                c.office_start + 60,
                24 * 60,
            ));
            ui.end_row();
            ui.label("Lunch");
            changed |= commit(&time_edit(
                ui,
                &mut c.lunch_start,
                c.office_start,
                c.lunch_end,
            ));
            changed |= commit(&time_edit(
                ui,
                &mut c.lunch_end,
                c.lunch_start,
                c.office_end,
            ));
            ui.end_row();
            ui.label("Black hole size");
            let mut pct = c.max_size * 100.0;
            let r = ui.add(egui::Slider::new(&mut pct, 5.0..=50.0).suffix("% of screen width"));
            c.max_size = pct / 100.0;
            changed |= commit(&r);
            ui.end_row();
            ui.label("Theme");
            egui::ComboBox::from_id_salt("theme")
                .selected_text(c.theme.name())
                .show_ui(ui, |ui| {
                    for t in Theme::ALL {
                        changed |= ui.selectable_value(&mut c.theme, t, t.name()).changed();
                    }
                });
            ui.end_row();
        });
        ui.label("Hour changes apply to the recommended breaks from tomorrow, or now with Reset to recommended.");
        if changed {
            // Keep lunch inside the work hours when those move.
            c.sanitize();
            self.save_cfg();
        }
    }
}

/// Colors the timeline and counter draw with. Overrides stay red in every theme.
struct Palette {
    red: Color32,
    brk: Color32,
    brk_hot: Color32,
    track: Color32,
    lunch: Color32,
    lunch_text: Color32,
    tick: Color32,
    now: Color32,
    edge: Color32,
}

/// Anvilmar UI Design System tokens used by the Dwarven Forge theme.
mod forge {
    use eframe::egui::Color32;
    pub const BG_0: Color32 = Color32::from_rgb(0x08, 0x07, 0x0c);
    pub const BG_1: Color32 = Color32::from_rgb(0x0f, 0x0d, 0x16);
    pub const BG_2: Color32 = Color32::from_rgb(0x16, 0x13, 0x1f);
    pub const BG_3: Color32 = Color32::from_rgb(0x1d, 0x19, 0x29);
    pub const FG_1: Color32 = Color32::from_rgb(0xe8, 0xe4, 0xf0);
    pub const FG_2: Color32 = Color32::from_rgb(0xa8, 0xa2, 0xbc);
    pub const FG_3: Color32 = Color32::from_rgb(0x6b, 0x65, 0x80);
    pub const PURPLE_ARM: Color32 = Color32::from_rgb(0x3a, 0x2f, 0x55);
    pub const PURPLE_ARM_HI: Color32 = Color32::from_rgb(0x4d, 0x3f, 0x6e);
    pub const PURPLE_MID: Color32 = Color32::from_rgb(0x6b, 0x4f, 0xb0);
    pub const PURPLE_GLOW: Color32 = Color32::from_rgb(0x9d, 0x7d, 0xf7);
    pub const EMBER_DEEP: Color32 = Color32::from_rgb(0x5a, 0x2a, 0x0a);
    pub const EMBER: Color32 = Color32::from_rgb(0xff, 0x6a, 0x1f);
    pub const EMBER_HOT: Color32 = Color32::from_rgb(0xff, 0x8a, 0x3d);
    pub const EMBER_GLOW: Color32 = Color32::from_rgb(0xff, 0xb0, 0x70);
    pub const ERR_HI: Color32 = Color32::from_rgb(0xd6, 0x50, 0x50);
}

fn palette(theme: Theme) -> Palette {
    match theme {
        Theme::Light => Palette {
            red: Color32::from_rgb(200, 30, 30),
            brk: Color32::from_rgb(40, 100, 210),
            brk_hot: Color32::from_rgb(70, 135, 240),
            track: Color32::from_gray(225),
            lunch: Color32::from_gray(175),
            lunch_text: Color32::BLACK,
            tick: Color32::from_gray(100),
            now: Color32::from_rgb(210, 140, 0),
            edge: Color32::WHITE,
        },
        Theme::DwarvenForge => Palette {
            red: forge::ERR_HI,
            brk: forge::EMBER,
            brk_hot: forge::EMBER_HOT,
            track: forge::BG_2,
            lunch: forge::PURPLE_ARM,
            lunch_text: forge::FG_2,
            tick: forge::FG_3,
            now: forge::PURPLE_GLOW,
            edge: forge::EMBER_GLOW,
        },
        Theme::Dark | Theme::Unknown => Palette {
            red: Color32::from_rgb(220, 40, 40),
            brk: Color32::from_rgb(70, 120, 220),
            brk_hot: Color32::from_rgb(95, 150, 250),
            track: Color32::from_gray(35),
            lunch: Color32::from_gray(90),
            lunch_text: Color32::WHITE,
            tick: Color32::GRAY,
            now: Color32::YELLOW,
            edge: Color32::WHITE,
        },
    }
}

fn visuals(theme: Theme) -> egui::Visuals {
    match theme {
        Theme::Light => egui::Visuals::light(),
        Theme::Dark | Theme::Unknown => egui::Visuals::dark(),
        Theme::DwarvenForge => {
            use forge::*;
            let mut v = egui::Visuals::dark();
            v.panel_fill = BG_0;
            v.window_fill = BG_1;
            v.extreme_bg_color = BG_1;
            v.faint_bg_color = BG_1;
            v.hyperlink_color = PURPLE_GLOW;
            v.selection.bg_fill = PURPLE_MID;
            v.selection.stroke = Stroke::new(1.0, FG_1);
            let w = &mut v.widgets;
            w.noninteractive.bg_stroke = Stroke::new(1.0, PURPLE_ARM);
            w.noninteractive.fg_stroke = Stroke::new(1.0, FG_1);
            for (s, fill, edge, text) in [
                (&mut w.inactive, BG_2, PURPLE_ARM, FG_1),
                (&mut w.hovered, BG_3, PURPLE_ARM_HI, EMBER_GLOW),
                (&mut w.active, EMBER_DEEP, EMBER, EMBER_GLOW),
                (&mut w.open, BG_3, PURPLE_ARM_HI, FG_1),
            ] {
                s.bg_fill = fill;
                s.weak_bg_fill = fill;
                s.bg_stroke = Stroke::new(1.0, edge);
                s.fg_stroke = Stroke::new(1.0, text);
            }
            v
        }
    }
}

/// True when an edit is finished: a typed or clicked change, or the end of a
/// drag. Saving only then avoids a file write on every frame of a drag.
fn commit(r: &egui::Response) -> bool {
    (r.changed() && !r.dragged()) || r.drag_stopped()
}

fn time_edit(ui: &mut egui::Ui, v: &mut u32, lo: u32, hi: u32) -> egui::Response {
    ui.add(
        egui::DragValue::new(v)
            .range(lo..=hi.max(lo))
            .speed(0.5)
            .custom_formatter(|n, _| hhmm(n as u32))
            .custom_parser(|s| {
                let (h, m) = s.split_once(':')?;
                Some(h.trim().parse::<f64>().ok()? * 60.0 + m.trim().parse::<f64>().ok()?)
            }),
    )
}

fn research(ui: &mut egui::Ui) {
    egui::CollapsingHeader::new("Why these breaks").show(ui, |ui| {
        ui.label("• NIOSH field studies (Galinsky 2000, 2007): a 5 min break each hour, on top of the usual breaks, cut discomfort and eye strain with no loss of output.");
        ui.label("• Micro-break meta-analysis (Albulescu 2022): breaks of 10 min or less raise vigor and lower fatigue; longer breaks help performance more.");
        ui.label("• Hunter and Wu 2016: breaks earlier in the day restore more, so the longest break is mid-morning.");
        ui.label("• Lunch is fixed by your office hours, not by the research.");
    });
}

/// The tray icon pixels as straight RGBA for the window title bar.
fn icon() -> egui::IconData {
    let rgba = win::icon_argb(win::ICON_SIZE)
        .into_iter()
        .flat_map(|p| {
            let [b, g, r, a] = install::straight(p);
            [r, g, b, a]
        })
        .collect();
    let side = win::ICON_SIZE as u32;
    egui::IconData {
        rgba,
        width: side,
        height: side,
    }
}
