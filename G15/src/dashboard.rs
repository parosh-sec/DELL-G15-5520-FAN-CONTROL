#![cfg_attr(windows, windows_subsystem = "windows")]
use eframe::egui::{self, Align2, Color32 as C, FontId, Pos2, Stroke, Vec2};
use serde_json::Value;
mod gpu;
#[cfg(windows)]
mod hotkey;
mod metrics;
use g15ctl::policy;
#[cfg(windows)]
mod startup;
use egui::Ui;
use policy::{Curve, Mode, TEMPS};
use std::{
    collections::VecDeque,
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
    sync::mpsc,
    time::{Duration, Instant},
};

include!("session.rs");
use egui::{pos2, vec2, Rect, Sense, Shape, StrokeKind};
const BG: C = C::from_rgb(13, 15, 20);
const SURFACE: C = C::from_rgb(23, 26, 34);
const EDGE: C = C::from_rgb(47, 53, 66);
const LIGHT: C = C::from_rgb(240, 244, 253);
const DIM: C = C::from_rgb(163, 174, 195);
const FIRE: C = C::from_rgb(255, 140, 78);
const ICE: C = C::from_rgb(78, 196, 255);
const LIME: C = C::from_rgb(185, 245, 94);
const BAD: C = C::from_rgb(255, 119, 115);
const COLORS: [C; 2] = [FIRE, ICE];
fn val(v: Option<u32>) -> String {
    v.map_or_else(|| "—".into(), |v| v.to_string())
}
fn describe(m: Mode) -> String {
    match m {
        Mode::Profile(n) => profile(&format!("0x{n:x}")),
        Mode::Gaming => "G Mode".into(),
        Mode::Monitor => "Dell automatic".into(),
        Mode::Smart => "Smart".into(),
        Mode::Manual(_) => "Fixed boost".into(),
        Mode::Curve(_) => "Custom curve".into(),
    }
}
struct Canvas<'a> {
    ui: &'a Ui,
    o: Pos2,
    k: f32,
    scale: Vec2,
}
impl<'a> Canvas<'a> {
    fn window(ui: &'a Ui) -> Self {
        let bounds = ui.available_rect_before_wrap();
        let scale = vec2(bounds.width() / 1100., bounds.height() / 720.);
        Self {
            ui,
            o: bounds.min,
            k: scale.x.min(scale.y),
            scale,
        }
    }
    fn local(&self, x: f32, y: f32) -> Self {
        Self {
            ui: self.ui,
            o: self.p(x, y) - vec2(x, y) * self.k,
            k: self.k,
            scale: Vec2::splat(self.k),
        }
    }
    fn p(&self, x: f32, y: f32) -> Pos2 {
        self.o + vec2(x, y) * self.scale
    }
    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(self.p(x, y), vec2(w, h) * self.scale)
    }
    fn box_at(&self, r: Rect, rad: f32, fill: C, line: C) {
        self.ui.painter().rect(
            r,
            rad * self.k,
            fill,
            Stroke::new(1_f32, line),
            StrokeKind::Inside,
        );
    }
    fn line(&self, a: Pos2, b: Pos2, w: f32, color: C) {
        self.ui
            .painter()
            .line_segment([a, b], Stroke::new(w * self.k, color));
    }
    fn dot(&self, p: Pos2, r: f32, c: C) {
        self.ui.painter().circle_filled(p, r * self.k, c);
    }
    fn text(&self, x: f32, y: f32, a: Align2, t: impl ToString, size: f32, c: C) {
        self.ui.painter().text(
            self.p(x, y),
            a,
            t.to_string(),
            FontId::proportional(size * self.k),
            c,
        );
    }
    fn left(&self, x: f32, y: f32, t: impl ToString, size: f32, c: C) {
        self.text(x, y, Align2::LEFT_CENTER, t, size, c)
    }
    fn mid(&self, x: f32, y: f32, t: impl ToString, size: f32, c: C) {
        self.text(x, y, Align2::CENTER_CENTER, t, size, c)
    }
    fn right(&self, x: f32, y: f32, t: impl ToString, size: f32, c: C) {
        self.text(x, y, Align2::RIGHT_CENTER, t, size, c)
    }
    fn hit(&self, r: Rect, id: &str, on: bool) -> egui::Response {
        self.ui
            .interact(
                r,
                self.ui.id().with(id),
                if on { Sense::click() } else { Sense::hover() },
            )
            .on_hover_cursor(if on {
                egui::CursorIcon::PointingHand
            } else {
                egui::CursorIcon::Default
            })
    }
    fn btn(&self, r: Rect, name: &str, active: bool, enabled: bool, hint: &str) -> bool {
        let res = self.hit(r, name, enabled);
        let hover = res.hovered() && enabled;
        let bg = if active {
            LIME
        } else if hover {
            EDGE
        } else {
            C::from_rgb(32, 36, 46)
        };
        self.box_at(r, 8., bg, if res.has_focus() || hover { LIGHT } else { bg });
        self.ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            name,
            FontId::proportional(self.k * 15.),
            if active {
                BG
            } else if enabled {
                LIGHT
            } else {
                DIM
            },
        );
        let clicked = res.clicked() && enabled;
        if !hint.is_empty() {
            res.on_hover_text(hint);
        }
        clicked
    }
    fn dial(&self, x: f32, name: &str, value: Option<u32>, fan: bool, caption: &str, color: C) {
        let y = 261.;
        let point = |v: f32, r: f32| {
            self.p(x, y) + Vec2::angled((140. + 260. * v).to_radians()) * r * self.k
        };
        let pct = value.unwrap_or_default().min(100) as f32 / 100.;
        let arc = |n: f32, w: f32, c: C| {
            let points = (0..=100).map(|i| point(n * i as f32 / 100., 75.)).collect();
            self.ui
                .painter()
                .add(Shape::line(points, Stroke::new(w * self.k, c)));
        };
        arc(1., 8., EDGE);
        if !fan && pct > 0. {
            arc(pct, 14., color.gamma_multiply(0.12));
            arc(pct, 8., color);
            self.dot(point(pct, 75.), 4., LIGHT);
        }
        for i in 0..=60 {
            let v = i as f32 / 60.;
            if fan {
                self.line(
                    point(v, 68.),
                    point(v, 81.),
                    3.3,
                    if v < pct { color } else { EDGE },
                );
            } else {
                self.line(
                    point(v, if i % 6 == 0 { 59. } else { 63. }),
                    point(v, 66.),
                    1.3,
                    if v < pct { color } else { EDGE },
                );
            }
        }
        if name == "GPU" && value.is_none() {
            self.mid(x, y, "N/A", 27., DIM);
        } else {
            self.mid(x, y - 6., val(value), 43., LIGHT);
            self.mid(x, y + 27., if fan { "%" } else { "°C" }, 16., color);
        }
        self.mid(x, y + 66., name, 15., LIGHT);
        self.mid(x, y + 89., caption, 14., DIM);
    }
    fn game(&self, on: bool, enabled: bool, sub: &str) -> bool {
        let r = self.rect(840., 86., 232., 294.);
        let resp = self.hit(r, "game shift", enabled);
        let accent = if on || resp.hovered() && enabled {
            LIME
        } else {
            LIGHT
        };
        self.box_at(
            r,
            16.,
            if on { C::from_rgb(31, 43, 30) } else { SURFACE },
            if enabled {
                LIME.gamma_multiply(0.66)
            } else {
                EDGE
            },
        );
        self.mid(956., 116., "GAME SHIFT", 15., accent);
        for i in 0..3 {
            let rad = 78. - i as f32 * 6.;
            let poly = (0..6)
                .map(|n| {
                    self.p(956., 213.)
                        + Vec2::angled((30. + n as f32 * 60.).to_radians()) * rad * self.k
                })
                .collect();
            self.ui.painter().add(Shape::convex_polygon(
                poly,
                if i == 2 && on {
                    LIME
                } else {
                    C::from_rgb(30, 36, 37)
                },
                Stroke::new(
                    if i == 2 { 2. } else { 1. } * self.k,
                    LIME.gamma_multiply([0.16, 0.38, 0.95][i]),
                ),
            ));
        }
        let g = [
            (22., -13.),
            (22., -23.),
            (-11., -23.),
            (-24., -10.),
            (-24., 23.),
            (10., 23.),
            (23., 10.),
            (23., 0.),
            (1., 0.),
        ];
        self.ui.painter().add(Shape::line(
            g.map(|(x, y)| self.p(956., 213.) + vec2(x, y) * self.k)
                .to_vec(),
            Stroke::new(8. * self.k, if on { BG } else { LIME }),
        ));
        self.mid(
            956.,
            316.,
            if on { "End G Mode" } else { "Start G Mode" },
            21.,
            if enabled { accent } else { DIM },
        );
        self.mid(956., 349., sub, 14., DIM);
        resp.on_hover_text(
            "Dell Game Shift on AC power. Press G again to restore your previous controls.",
        )
        .clicked()
            && enabled
    }
}
fn percent(rpm: Option<u32>, max: Option<u32>) -> Option<u32> {
    let max = max.filter(|v| *v > 0)?;
    Some(((rpm? as f64 * 100.) / max as f64).round() as u32)
}
impl Dashboard {
    fn home(&mut self, c: &Canvas, f: &Frame, ready: bool, stale: bool) {
        for i in 0..3 {
            let x = 30. + i as f32 * 9.;
            c.line(c.p(x, 56.), c.p(x + 10., 30.), 5., LIME);
        }
        c.left(71., 42., "G15", 26., LIGHT);
        c.left(132., 44., "THERMAL CONTROL", 14., DIM);
        c.right(580., 44., &self.metrics.power, 14., DIM);
        c.dot(c.p(615., 44.), 4., if self.key { LIME } else { BAD });
        c.left(
            629.,
            44.,
            if self.key {
                "G key ready"
            } else {
                "G key offline"
            },
            14.,
            DIM,
        );
        if c.btn(
            c.rect(777., 25., 158., 38.),
            "Run in tray",
            false,
            self.tray,
            "Keep cooling and the G key running. Click the G15 tray icon to return.",
        ) {
            #[cfg(windows)]
            hotkey::hide_window();
        }
        if c.btn(
            c.rect(948., 25., 124., 38.),
            "Details",
            false,
            true,
            "Device and session information",
        ) {
            self.panel.page = details::Page::Overview;
            self.details = true;
        }
        c.box_at(c.rect(28., 86., 796., 294.), 16., SURFACE, EDGE);
        let profiles = [
            ("Battery", 0xa5, "Low power"),
            ("Quiet", 0xa3, "Lower fan noise"),
            ("Balanced", 0xa0, "Dell automatic cooling"),
            ("Performance", 0xa1, "Dell Balanced Performance"),
            ("Smart", 0, "Adaptive fan boost on Balanced"),
            ("Custom", 1, "Edit individual fan curves or fixed boost"),
        ];
        for (i, (name, id, hint)) in profiles.into_iter().enumerate() {
            let selected = match id {
                0 => self.mode == Mode::Smart,
                1 => matches!(self.mode, Mode::Manual(_) | Mode::Curve(_)),
                _ => self.mode == Mode::Monitor && f.code == format!("0x{id:x}"),
            };
            let rect = c.rect(46. + i as f32 * 128., 104., 120., 42.);
            let linux = cfg!(target_os = "linux") && !ready;
            let choice = linux_choice(f, id);
            let enabled = if linux {
                choice.is_some() && self.pending.is_none() && self.metrics.model == "Dell G15 5520"
                    || id == 1
            } else {
                ready || id == 1
            };
            let active = if linux {
                choice == Some(f.code.as_str())
            } else {
                selected
            };
            let hint = if linux && choice.is_some() {
                "Kernel platform profile, requires write permission"
            } else {
                hint
            };
            if c.btn(rect, name, active, enabled, hint) {
                self.editing = id == 1;
                if id != 1 {
                    self.request(if id == 0 {
                        Mode::Smart
                    } else {
                        Mode::Profile(id)
                    });
                }
            }
            let waiting = match self.pending {
                Some(Mode::Smart) => id == 0,
                Some(Mode::Manual(_) | Mode::Curve(_)) => id == 1,
                Some(Mode::Profile(n)) => id == n,
                _ => false,
            };
            if waiting {
                c.ui.painter().rect_stroke(
                    rect,
                    8. * c.k,
                    Stroke::new(2_f32, ICE),
                    StrokeKind::Inside,
                );
            }
        }
        c.line(c.p(426., 185.), c.p(426., 345.), 1., EDGE);
        for i in 0..2 {
            let x = 138. + i as f32 * 388.;
            let peak = self
                .samples
                .iter()
                .filter_map(|(_, s)| s.visible_temp()[i])
                .max();
            let (temp, sub) = self.temperature_caption(f, i, peak);
            c.dial(
                x,
                ["CPU", "GPU"][i],
                temp,
                false,
                &sub,
                if f.visible_temp()[i].is_none() {
                    DIM
                } else {
                    COLORS[i]
                },
            );
            c.dial(
                x + 186.,
                ["CPU FAN", "GPU FAN"][i],
                percent(f.rpm[i], self.latest.max[i]),
                true,
                &format!("{} RPM", val(f.rpm[i])),
                COLORS[i],
            );
        }
        let game = self.mode == Mode::Gaming;
        let ac = self.metrics.power.starts_with("AC connected");
        let game_sub = if game {
            let t = self.session.map_or(0, |s| s.elapsed().as_secs());
            format!("Active   •   {:02}:{:02}", t / 60, t % 60)
        } else if !cfg!(windows) {
            "Windows only".into()
        } else if !ac {
            "Connect AC power".into()
        } else {
            "Max cooling + performance".into()
        };
        if c.game(
            game,
            if game {
                self.pending.is_none()
            } else {
                ac && ready
            },
            &game_sub,
        ) {
            self.error.clear();
            if self.tx.send(Action::Toggle).is_ok() {
                self.requested_at = Instant::now();
                self.pending = Some(if game { Mode::Monitor } else { Mode::Gaming })
            }
        }
        c.box_at(c.rect(28., 396., 1044., 274.), 16., SURFACE, EDGE);
        for (i, label) in ["History", "Curve", "Fixed"].iter().enumerate() {
            let active = match i {
                0 => !self.editing,
                1 => self.editing && !self.fixed,
                _ => self.editing && self.fixed,
            };
            if c.btn(
                c.rect(48. + i as f32 * 106., 413., 98., 36.),
                label,
                active,
                true,
                [
                    "Live sensor chart",
                    "Tune each fan independently",
                    "Set constant boost",
                ][i],
            ) {
                self.editing = i != 0;
                if self.editing {
                    self.fixed = i == 2
                }
            }
        }
        if self.editing {
            self.editor(c, ready)
        } else {
            self.history(c)
        }
        let issue = if !self.error.is_empty() {
            &self.error
        } else {
            &self.notice
        };
        let (status, col) = if !issue.is_empty() {
            (
                format!(
                    "{}   •   See Details",
                    issue.chars().take(95).collect::<String>()
                ),
                BAD,
            )
        } else if let Some(mode) = self.pending {
            c.ui.ctx().request_repaint_after(Duration::from_millis(80));
            let secs = self.requested_at.elapsed().as_secs_f32();
            (
                format!(
                    "Applying {}    /    Waiting for Dell confirmation    {:.1} s",
                    describe(mode),
                    secs
                ),
                ICE,
            )
        } else if stale {
            ("Waiting for live sensors…".into(), DIM)
        } else if !cfg!(windows) {
            (
                format!(
                    "{}    /    Linux kernel profiles only    •    Fan controls are preview only",
                    f.profile
                ),
                DIM,
            )
        } else if game && game_heat_warning(f).is_some() {
            (game_heat_warning(f).unwrap(), FIRE)
        } else if game {
            (
                "G Mode active    /    Press G to restore your previous settings".into(),
                LIME,
            )
        } else if !ready {
            (
                "Controls paused    /    Check sensors and other controllers in Details".into(),
                BAD,
            )
        } else if self.mode == Mode::Monitor {
            (format!("{}    /    Dell automatic cooling", f.profile), DIM)
        } else {
            (
                format!(
                    "{}    /    Balanced + fan boost    •    CPU {}    GPU {}",
                    describe(self.mode),
                    val(f.boost[0]),
                    val(f.boost[1])
                ),
                DIM,
            )
        };
        c.dot(
            c.p(38., 694.),
            4.,
            if col == DIM && !stale { LIME } else { col },
        );
        c.left(52., 694., status, 14., col);
        c.right(
            1068.,
            694.,
            format!("System CPU   {}", self.metrics.load),
            14.,
            DIM,
        );
    }
    fn history(&mut self, c: &Canvas) {
        c.left(380., 432., "Last 2 min", 14., DIM);
        for i in 0..2 {
            let x = 537. + i as f32 * 97.;
            c.dot(c.p(x, 433.), 5., COLORS[i]);
            c.left(x + 14., 433., ["CPU", "GPU"][i], 15., LIGHT);
        }
        if c.btn(
            c.rect(780., 414., 149., 36.),
            "Temperature",
            !self.fans,
            true,
            "Degrees Celsius",
        ) {
            self.fans = false
        }
        if c.btn(
            c.rect(937., 414., 112., 36.),
            "Fan RPM",
            self.fans,
            true,
            "Measured speed",
        ) {
            self.fans = true
        }
        let r = c.rect(103., 476., 918., 152.);
        let data = |s: &Frame| if self.fans { s.rpm } else { s.visible_temp() };
        let hi = if self.fans {
            if self
                .samples
                .iter()
                .any(|(_, s)| s.rpm.iter().any(|v| *v > Some(5000)))
            {
                6000.
            } else {
                5000.
            }
        } else if self
            .samples
            .iter()
            .any(|(_, s)| s.temp.iter().any(|v| *v > Some(100)))
        {
            125.
        } else {
            100.
        };
        for n in 0..=5 {
            let y = 476. + 152. * n as f32 / 5.;
            c.right(
                88.,
                y,
                format!(
                    "{:.0}{}",
                    hi * (5 - n) as f32 / 5.,
                    if self.fans { "" } else { "°" }
                ),
                13.,
                DIM,
            );
            c.line(c.p(103., y), c.p(1021., y), 1., EDGE);
        }
        for n in 0..=6 {
            let x = 103. + 153. * n as f32;
            c.line(c.p(x, 476.), c.p(x, 628.), 1., EDGE.gamma_multiply(0.65));
            c.mid(
                x,
                648.,
                if n == 6 {
                    "Now".to_string()
                } else {
                    format!("-{}s", 120 - 20 * n)
                },
                13.,
                DIM,
            );
        }
        let now = Instant::now();
        let x = |t: Instant| {
            r.right() - r.width() * now.saturating_duration_since(t).as_secs_f32() / 120.
        };
        let y = |v: u32| r.bottom() - r.height() * (v as f32 / hi).min(1.);
        for (i, &color) in COLORS.iter().enumerate() {
            let mut prev: Option<(Instant, Pos2)> = None;
            for (t, s) in &self.samples {
                let Some(v) = data(s)[i] else {
                    prev = None;
                    continue;
                };
                let p = pos2(x(*t), y(v));
                if let Some((_, q)) =
                    prev.filter(|(u, _)| t.duration_since(*u) < Duration::from_secs(4))
                {
                    c.line(q, p, 6., color.gamma_multiply(0.1));
                    c.line(q, p, 2.4, color);
                } else {
                    c.dot(p, 2., color);
                }
                prev = Some((*t, p));
            }
            if let Some((_, p)) = prev {
                c.dot(p, 6., color.gamma_multiply(0.24));
                c.dot(p, 3.6, color);
            }
        }
        let resp = c.ui.interact(r, c.ui.id().with("inspect"), Sense::hover());
        if let Some(mouse) = resp.hover_pos() {
            if let Some((t, s)) = self
                .samples
                .iter()
                .min_by(|(a, _), (b, _)| {
                    (x(*a) - mouse.x).abs().total_cmp(&(x(*b) - mouse.x).abs())
                })
                .filter(|(t, _)| (x(*t) - mouse.x).abs() < 16. * c.k)
            {
                c.line(pos2(x(*t), r.top()), pos2(x(*t), r.bottom()), 1., DIM);
                resp.on_hover_text(format!(
                    "{} s ago\nCPU   {} °C    {} RPM\nGPU   {} °C    {} RPM",
                    t.elapsed().as_secs(),
                    val(s.temp[0]),
                    val(s.rpm[0]),
                    val(s.visible_temp()[1]),
                    val(s.rpm[1])
                ));
            }
        }
    }
    fn editor(&mut self, c: &Canvas, ready: bool) {
        if self.fixed {
            if c.btn(
                c.rect(381., 413., 157., 36.),
                if self.sync {
                    "Fans linked"
                } else {
                    "Link fans"
                },
                self.sync,
                true,
                "Link both sliders using the CPU value. Click again to adjust separately.",
            ) {
                self.sync = !self.sync;
                if self.sync {
                    self.manual[1] = self.manual[0];
                }
            }
            c.left(
                560.,
                431.,
                if self.sync {
                    "Either slider adjusts both fans"
                } else {
                    "Adjust fans independently"
                },
                14.,
                DIM,
            );
        }
        if !self.fixed {
            for i in 0..2 {
                if c.btn(
                    c.rect(381. + i as f32 * 78., 413., 70., 36.),
                    ["CPU", "GPU"][i],
                    self.channel == i,
                    true,
                    "Edit this fan",
                ) {
                    self.channel = i
                }
            }
            if c.btn(
                c.rect(542., 413., 183., 36.),
                if self.channel == 0 {
                    "Copy CPU to GPU"
                } else {
                    "Copy GPU to CPU"
                },
                false,
                true,
                "Copy this curve once to the other fan",
            ) {
                self.curve[1 - self.channel] = self.curve[self.channel];
                self.notice_save = false;
            }
            for n in 0..=4 {
                let y = 493. + n as f32 * 33.;
                c.right(83., y, 100 - n * 25, 13., DIM);
                c.line(c.p(100., y), c.p(710., y), 1., EDGE);
            }
            for i in [1 - self.channel, self.channel] {
                let p = |j: usize, v: u32| c.p(100. + j as f32 * 122., 625. - v as f32 * 1.32);
                let color = COLORS[i];
                for j in 0..6 {
                    let pt = p(j, self.curve[i][j]);
                    if j > 0 {
                        c.line(p(j - 1, self.curve[i][j - 1]), pt, 2.5, color);
                    }
                    if i == self.channel {
                        let res =
                            c.ui.interact(
                                Rect::from_center_size(pt, Vec2::splat(28. * c.k)),
                                c.ui.id().with(("handle", j)),
                                Sense::drag(),
                            )
                            .on_hover_cursor(egui::CursorIcon::ResizeVertical);
                        if res.dragged() {
                            if let Some(m) = res.interact_pointer_pos() {
                                let raw =
                                    ((c.p(0., 625.).y - m.y) / (1.32 * c.scale.y)).round() as u32;
                                edit(&mut self.curve, i, j, raw);
                                self.notice_save = false;
                            }
                        }
                        c.dot(pt, 7., color);
                        c.dot(pt, 3., BG);
                        c.mid(
                            100. + j as f32 * 122.,
                            625. - self.curve[i][j] as f32 * 1.32 - 18.,
                            self.curve[i][j],
                            14.,
                            LIGHT,
                        );
                        c.mid(
                            100. + j as f32 * 122.,
                            648.,
                            format!("{} °C", TEMPS[j]),
                            14.,
                            DIM,
                        );
                    }
                }
            }
        } else {
            for i in 0..2 {
                let y = 511. + 82. * i as f32;
                c.left(55., y, ["CPU", "GPU"][i], 17., COLORS[i]);
                let r = c.rect(127., y - 18., 525., 36.);
                let res =
                    c.ui.interact(r, c.ui.id().with(("slide", i)), Sense::click_and_drag())
                        .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
                if let Some(pos) = res.interact_pointer_pos() {
                    self.manual[i] =
                        (((pos.x - r.left()) / r.width()).clamp(0., 1.) * 100.).round() as u32;
                    if self.sync {
                        self.manual[1 - i] = self.manual[i]
                    }
                }
                let p = c.p(127. + 5.25 * self.manual[i] as f32, y);
                c.line(r.left_center(), r.right_center(), 6., EDGE);
                c.line(r.left_center(), p, 6., COLORS[i]);
                c.dot(p, 9., LIGHT);
                c.right(721., y, self.manual[i], 18., LIGHT);
            }
        }
        c.left(766., 480., "Extra boost   /   0 – 100", 17., LIGHT);
        if !self.fixed {
            if let Some(t) = self
                .samples
                .back()
                .and_then(|(_, f)| f.temp.into_iter().flatten().max())
            {
                let v = policy::interpolate(self.curve, t);
                c.right(
                    1046.,
                    431.,
                    format!("Preview at {t} °C    CPU {}   GPU {}", v[0], v[1]),
                    14.,
                    DIM,
                );
            }
        }
        c.left(
            766.,
            509.,
            if self.fixed {
                "Slide to add cooling above Balanced."
            } else {
                if self.channel == 0 {
                    "Drag orange points for the CPU fan."
                } else {
                    "Drag blue points for the GPU fan."
                }
            },
            14.,
            DIM,
        );
        c.left(
            766.,
            532.,
            if self.fixed {
                "Dell controls the base fan speed."
            } else {
                "Both curves follow the hotter chip."
            },
            14.,
            DIM,
        );
        if !self.fixed {
            if c.btn(
                c.rect(766., 551., 132., 38.),
                "Reset",
                false,
                true,
                "Reset only the selected fan curve",
            ) {
                self.curve[self.channel] = Mode::DEFAULT_CURVE[self.channel];
                self.notice_save = false;
            }
            if c.btn(
                c.rect(906., 551., 140., 38.),
                if self.notice_save {
                    "Saved"
                } else {
                    "Save curve"
                },
                false,
                true,
                "Keep for next launch",
            ) {
                match std::fs::write(curve_path(), serde_json::to_vec(&self.curve).unwrap()) {
                    Ok(()) => self.notice_save = true,
                    Err(e) => self.error = e.to_string(),
                }
            }
        }
        let draft = if self.fixed {
            Mode::Manual(self.manual)
        } else {
            Mode::Curve(self.curve)
        };
        let applied = self.mode == draft && self.pending.is_none();
        if c.btn(
            c.rect(766., 602., 280., 44.),
            if applied {
                "Cooling active"
            } else if self.pending == Some(draft) {
                "Applying…"
            } else {
                "Apply cooling"
            },
            ready || applied,
            ready && !applied,
            "Apply this draft on Balanced. Saving alone only stores it for later.",
        ) {
            self.request(draft);
        }
    }
}
fn edit(curve: &mut Curve, i: usize, j: usize, v: u32) {
    let lo = if j == 0 { 0 } else { curve[i][j - 1] };
    let hi = if j == 5 { 100 } else { curve[i][j + 1] };
    curve[i][j] = v.clamp(lo, hi);
}

impl eframe::App for Dashboard {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.refresh();
        #[cfg(windows)]
        if hotkey::background() && !self.samples.is_empty() && !self.launch_minimized {
            return;
        }
        let fullscreen = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
        if ctx.input(|i| i.key_pressed(egui::Key::F11))
            || (fullscreen
                && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)))
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!fullscreen));
        }
        ctx.request_repaint_after(Duration::from_secs(2));
        let stale = self
            .samples
            .back()
            .is_none_or(|(t, _)| t.elapsed() > Duration::from_secs(6));
        let f = if stale {
            Frame::default()
        } else {
            self.samples.back().unwrap().1.clone()
        };
        let title = if stale {
            "G15 Play".to_owned()
        } else {
            format!(
                "G15 Play    |    {}    |    CPU {} °C    GPU {}",
                if self.mode == Mode::Monitor {
                    f.profile.clone()
                } else {
                    describe(self.mode)
                },
                val(f.temp[0]),
                f.visible_temp()[1].map_or_else(|| "unconfirmed".into(), |v| format!("{v} °C"))
            )
        };
        if ctx.input(|i| i.viewport().title.as_deref() != Some(&title)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
        }
        let ready = cfg!(windows)
            && !stale
            && self.mode != Mode::Gaming
            && self.pending.is_none()
            && self.notice.is_empty()
            && f.temp
                .iter()
                .chain(&f.rpm)
                .chain(&f.boost)
                .all(Option::is_some)
            && (self.mode != Mode::Monitor
                || (f.boost == [Some(0); 2]
                    && f.game != Some(true)
                    && matches!(f.code.as_str(), "0xa0" | "0xa1" | "0xa3" | "0xa5")));
        if self.launch_minimized && ready && launch_ready(&f, self.key, self.tray) {
            self.launch_minimized = false;
            #[cfg(windows)]
            hotkey::hide_window();
        }
        if self.start.elapsed().as_secs() > 10 {
            self.launch_minimized = false;
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(BG))
            .show(ctx, |ui| {
                if self.details {
                    self.device_page(ui, &f);
                    return;
                }
                let canvas = Canvas::window(ui);
                if canvas.k > 0. {
                    self.home(&canvas, &f, ready, stale);
                }
            });
    }
}
mod details;
fn main() -> eframe::Result {
    #[cfg(windows)]
    let Some(_instance) = startup::launch() else {
        return Ok(());
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(egui::IconData {
                rgba: include_bytes!(concat!(env!("OUT_DIR"), "/play.rgba")).to_vec(),
                width: 64,
                height: 64,
            })
            .with_resizable(true)
            .with_maximize_button(true)
            .with_inner_size([1100., 720.])
            .with_min_inner_size([800., 525.]),
        ..Default::default()
    };
    eframe::run_native(
        "G15 Play",
        options,
        Box::new(|cc| {
            #[cfg(windows)]
            hotkey::attach(cc);
            Ok(Box::new(Dashboard::new(cc.egui_ctx.clone())))
        }),
    )
}
#[cfg(test)]
mod view_tests {
    use super::*;
    #[test]
    fn percentages_require_a_tachometer_and_a_limit() {
        assert_eq!(percent(Some(2150), Some(4300)), Some(50));
        assert_eq!(percent(None, Some(4000)), None);
        assert_eq!(percent(Some(0), Some(0)), None);
    }
    #[test]
    fn editing_is_bounded() {
        let mut c = Mode::DEFAULT_CURVE;
        edit(&mut c, 0, 2, 95);
        assert_eq!(c[0][2], 35);
        assert_eq!(c[1][2], 15);
        edit(&mut c, 1, 5, 999);
        assert_ne!(c[0], c[1]);
        assert!(Mode::Curve(c).validate().is_ok());
    }
}

#[cfg(test)]
mod interactions {
    use super::*;
    #[test]
    fn selecting_the_active_mode_does_not_restart_control() {
        let (tx, actions) = mpsc::channel();
        let mut app = Dashboard::connected(tx, mpsc::channel().1, None, mpsc::channel().1);
        app.samples.push_back((
            Instant::now(),
            Frame {
                code: "0xa0".into(),
                ..Default::default()
            },
        ));
        app.request(Mode::Profile(160));
        app.mode = Mode::Smart;
        app.request(Mode::Smart);
        assert!(actions.try_recv().is_err());
        assert!(app.pending.is_none());
    }
    #[test]
    fn pending_is_only_cleared_by_confirmation_or_failure() {
        let (tx, _actions) = mpsc::channel();
        let (events, rx) = mpsc::channel();
        let mut app = Dashboard::connected(tx, rx, None, mpsc::channel().1);
        app.request(Mode::Smart);
        events
            .send(Event::Sample(
                Box::default(),
                Mode::Monitor,
                String::new(),
                Instant::now(),
            ))
            .unwrap();
        app.refresh();
        assert_eq!(app.pending, Some(Mode::Smart));
        assert_eq!(app.mode, Mode::Monitor);
        events
            .send(Event::Sample(
                Box::default(),
                Mode::Smart,
                String::new(),
                Instant::now(),
            ))
            .unwrap();
        app.refresh();
        assert!(app.pending.is_none() && app.latency.is_some());
        assert_eq!(app.mode, Mode::Smart);
        app.request(Mode::Profile(163));
        events.send(Event::Error("Rejected".into())).unwrap();
        app.refresh();
        assert!(app.pending.is_none());
        assert_eq!(app.error, "Rejected");
    }
    #[test]
    fn on_screen_controls_route_to_distinct_requests() {
        let (tx, actions) = mpsc::channel();
        let mut app = Dashboard::connected(tx, mpsc::channel().1, None, mpsc::channel().1);
        app.metrics.power = "AC connected".into();
        let f = Frame {
            profile: "Balanced".into(),
            code: "0xa0".into(),
            temp: [Some(75), Some(60)],
            rpm: [Some(2050), Some(2000)],
            boost: [Some(0); 2],
            game: Some(false),
            ..Default::default()
        };
        app.latest.max = [Some(4000), Some(4300)];
        app.samples.push_back((Instant::now(), f.clone()));
        let ctx = egui::Context::default();
        let click = |app: &mut Dashboard, x, y| {
            let pos = pos2(x, y);
            for pressed in [None, Some(true), Some(false)] {
                let mut input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1100., 720.))),
                    ..Default::default()
                };
                input.events.push(egui::Event::PointerMoved(pos));
                if let Some(pressed) = pressed {
                    input.events.push(egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    });
                }
                let out = ctx.run(input, |ctx| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(ctx, |ui| {
                            app.home(
                                &Canvas {
                                    ui,
                                    o: Pos2::ZERO,
                                    k: 1.,
                                    scale: Vec2::splat(1.),
                                },
                                &f,
                                true,
                                false,
                            )
                        });
                });
                assert!(out.shapes.len() > 100);
            }
        };
        click(&mut app, 990., 432.);
        assert!(app.fans);
        click(&mut app, 490., 125.);
        assert!(matches!(
            actions.try_recv(),
            Ok(Action::Set(Mode::Profile(0xa1)))
        ));
        app.pending = None;
        click(&mut app, 614., 125.);
        assert!(matches!(actions.try_recv(), Ok(Action::Set(Mode::Smart))));
        app.pending = None;
        click(&mut app, 740., 125.);
        assert!(app.editing);
        assert!(actions.try_recv().is_err());
        app.curve = [[0, 5, 10, 20, 40, 80], [0, 10, 20, 40, 60, 100]];
        let draft = app.curve;
        click(&mut app, 300., 431.);
        assert!(app.fixed && app.sync);
        click(&mut app, 390., 511.);
        assert_eq!(app.manual, [50, 50]);
        click(&mut app, 428., 431.);
        click(&mut app, 232., 593.);
        assert_eq!(app.manual, [50, 20]);
        click(&mut app, 428., 431.);
        assert_eq!(app.manual, [50, 50]);
        assert_eq!(app.curve, draft);
        click(&mut app, 83., 431.);
        assert!(!app.editing);
        click(&mut app, 190., 431.);
        assert!(app.editing && !app.fixed);
        assert_eq!(app.curve, draft);
        click(&mut app, 620., 431.);
        assert_eq!(app.curve[0], app.curve[1]);
        assert!(actions.try_recv().is_err());
        click(&mut app, 900., 623.);
        assert!(matches!(
            actions.try_recv(),
            Ok(Action::Set(Mode::Curve(_)))
        ));
        app.pending = None;
        assert!(app.editing);
        click(&mut app, 1010., 43.);
        assert!(app.details && app.editing);
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.device_page(ui, &f));
        });
        app.details = false;
        click(&mut app, 955., 201.);
        assert!(matches!(actions.try_recv(), Ok(Action::Toggle)));
    }
}
