use super::*;

#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub(super) enum Page {
    #[default]
    Overview,
    Processors,
    Sensors,
    Activity,
    Settings,
}
#[derive(Default)]
pub(super) struct View {
    pub page: Page,
    offset: usize,
    sensor: usize,
    copied: Option<Instant>,
    startup_error: String,
    #[cfg(windows)]
    saving: Option<mpsc::Receiver<Result<(), String>>>,
}
const NAV: [(Page, &str); 5] = [
    (Page::Overview, "Overview"),
    (Page::Processors, "Processors"),
    (Page::Sensors, "Sensors"),
    (Page::Activity, "Activity"),
    (Page::Settings, "Settings"),
];
fn shown(s: &str) -> &str {
    if s.trim().is_empty() {
        "—"
    } else {
        s.trim()
    }
}
fn clock(d: Duration) -> String {
    let s = d.as_secs();
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}
fn clean(s: &str) -> String {
    s.replace("(R)", "")
        .replace("(TM)", "")
        .replace("12th Gen ", "")
        .replace(" Laptop GPU", "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
fn profile_label(f: &Frame, m: Mode) -> String {
    if m == Mode::Monitor {
        shown(&f.profile).into()
    } else {
        describe(m)
    }
}

impl Canvas<'_> {
    fn card(&self, x: f32, y: f32, w: f32, h: f32) {
        self.box_at(self.rect(x, y, w, h), 16., SURFACE, EDGE)
    }
    fn rule(&self, x: f32, y: f32, w: f32) {
        self.line(self.p(x, y), self.p(x + w, y), 1., EDGE)
    }
    fn fit(&self, x: f32, y: f32, w: f32, s: &str, size: f32, color: C) {
        let full = shown(s);
        let mut t = full.to_owned();
        let font = FontId::proportional(size * self.k);
        while self
            .ui
            .painter()
            .layout_no_wrap(t.clone(), font.clone(), color)
            .size()
            .x
            > w * self.scale.x
            && t.chars().count() > 2
        {
            if t.ends_with('…') {
                t.pop();
            }
            t.pop();
            t.push('…');
        }
        if t != full {
            self.ui
                .interact(
                    self.rect(x, y - size * 0.6, w, size * 1.2),
                    self.ui.id().with(("overflow", x as i32, y as i32)),
                    Sense::hover(),
                )
                .on_hover_text(full);
        }
        self.left(x, y, t, size, color);
    }
    fn meter(&self, x: f32, y: f32, w: f32, value: Option<u32>, color: C) {
        let bar = |len, ink| {
            self.ui
                .painter()
                .rect_filled(self.rect(x, y, len, 6.), 3. * self.k, ink)
        };
        bar(w, EDGE);
        if let Some(v) = value.filter(|v| *v > 0) {
            bar(w * v.min(100) as f32 / 100., color);
        }
    }
    fn laptop(&self) {
        let p = |x, y| self.p(x, y);
        let poly = |v: &[(f32, f32)], color| {
            self.ui.painter().add(Shape::convex_polygon(
                v.iter().map(|&(x, y)| p(x, y)).collect(),
                color,
                Stroke::NONE,
            ));
        };
        // The keyboard and display share a hinge. Project each key onto the sloping base.
        for i in 0..8 {
            let r = 114. - i as f32 * 9.;
            self.dot(p(174., 259.), r, C::from_rgba_unmultiplied(144, 213, 84, 3));
        }
        for i in 0..8 {
            for j in 0..12 {
                self.dot(
                    p(61. + j as f32 * 20., 180. + i as f32 * 23.),
                    0.9,
                    C::from_gray(64),
                );
            }
        }
        let bevel = C::from_rgb(78, 89, 101);
        let deck = C::from_rgb(38, 44, 55);
        self.box_at(self.rect(78., 198., 192., 119.), 7., BG, bevel);
        self.box_at(
            self.rect(84., 205., 180., 102.),
            2.,
            C::from_rgb(27, 37, 37),
            EDGE,
        );
        for i in 0..7 {
            let x = 85. + i as f32 * 11.;
            poly(
                &[(x, 306.), (x + 42., 206.), (x + 49., 206.), (x + 7., 306.)],
                C::from_rgb(34, 47, 43),
            );
        }
        for i in 0..4 {
            let x = 191. + i as f32 * 11.;
            poly(
                &[(x, 306.), (x + 44., 206.), (x + 47., 206.), (x + 3., 306.)],
                C::from_rgb(48, 67, 48),
            );
        }
        self.dot(p(174., 202.), 1., DIM);
        let g = [
            (193., 246.),
            (193., 236.),
            (165., 236.),
            (155., 246.),
            (155., 275.),
            (183., 275.),
            (193., 265.),
            (193., 256.),
            (174., 256.),
        ];
        self.ui.painter().add(Shape::line(
            g.map(|(x, y)| p(x + (256. - y) * 0.12, y)).to_vec(),
            Stroke::new(7. * self.k, LIME),
        ));
        poly(
            &[(54., 353.), (294., 353.), (286., 360.), (62., 360.)],
            bevel,
        );
        poly(
            &[(78., 317.), (270., 317.), (294., 353.), (54., 353.)],
            deck,
        );
        let key = |col: f32, row: f32| (174. + (col - 7.) * (12. + row * 0.5), 320. + row * 4.);
        for row in 0..5 {
            for col in 0..14 {
                let a = col as f32;
                let b = row as f32;
                poly(
                    &[
                        key(a, b),
                        key(a + 0.87, b),
                        key(a + 0.87, b + 0.72),
                        key(a, b + 0.72),
                    ],
                    if col == 0 && row == 0 { LIME } else { BG },
                );
            }
        }
        poly(
            &[(150., 341.), (197., 341.), (199., 351.), (148., 351.)],
            BG,
        );
        self.line(p(65., 355.), p(283., 355.), 1.6, LIME);
    }
}

impl Dashboard {
    pub(super) fn device_page(&mut self, ui: &mut Ui, f: &Frame) {
        let c = &Canvas::window(ui);
        if c.k <= 0. {
            return;
        }
        for i in 0..3 {
            let x = 30. + i as f32 * 9.;
            c.line(c.p(x, 55.), c.p(x + 10., 29.), 5., LIME);
        }
        c.left(71., 42., "G15", 26., LIGHT);
        c.left(132., 43., "DEVICE DETAILS", 14., DIM);
        c.right(869., 43., shown(&self.metrics.power), 14., DIM);
        if c.btn(
            c.rect(895., 23., 177., 40.),
            "     Back to controls",
            true,
            true,
            "Escape",
        ) || ui.input(|i| {
            !i.viewport().fullscreen.unwrap_or(false) && i.key_pressed(egui::Key::Escape)
        }) {
            self.details = false;
        }
        let arrow = c.p(983.5, 43.) - vec2(60., 0.) * c.k;
        for end in [vec2(12., 0.), vec2(5., -5.), vec2(5., 5.)] {
            c.line(arrow, arrow + end * c.k, 1.8, BG);
        }
        c.rule(28., 125., 1044.);
        for (i, (page, label)) in NAV.into_iter().enumerate() {
            let x = 28. + i as f32 * 134.;
            let r = c.hit(c.rect(x, 78., 130., 47.), label, true);
            if r.clicked() {
                self.panel.page = page;
                self.panel.offset = 0;
                self.panel.copied = None;
            }
            let active = self.panel.page == page;
            c.mid(
                x + 65.,
                101.,
                label,
                17.,
                if active {
                    LIME
                } else if r.hovered() || r.has_focus() {
                    LIGHT
                } else {
                    DIM
                },
            );
            if active {
                c.line(c.p(x + 9., 124.), c.p(x + 121., 124.), 3., LIME);
            }
        }
        let live = self
            .samples
            .back()
            .is_some_and(|(t, _)| t.elapsed().as_secs() < 6)
            && f.temp.iter().any(Option::is_some);
        let led = if live { LIME } else { BAD };
        c.dot(c.p(920., 101.), 8., led.gamma_multiply(0.13));
        c.dot(c.p(920., 101.), 4., led);
        c.left(
            936.,
            101.,
            if live {
                "Live readings"
            } else {
                "Waiting for data"
            },
            14.,
            led,
        );
        match self.panel.page {
            Page::Overview => self.overview(c, f),
            Page::Processors => self.processors(c),
            Page::Sensors => self.readings(c),
            Page::Activity => self.events(c),
            Page::Settings => self.settings(c),
        }
        let issue = [
            &self.panel.startup_error,
            &self.error,
            &self.notice,
            &self.metrics.error,
        ]
        .into_iter()
        .find(|s| !s.is_empty());
        if let Some(err) = issue {
            c.fit(30., 690., 820., err, 14., BAD);
        } else if let Some(m) = self.pending {
            c.left(30., 690., format!("Applying {}…", describe(m)), 14., ICE);
        } else {
            c.left(
                30.,
                690.,
                format!(
                    "Session    {}     /     Last switch    {}",
                    clock(self.start.elapsed()),
                    self.latency
                        .map_or_else(|| "—".into(), |d| format!("{} ms", d.as_millis()))
                ),
                14.,
                DIM,
            );
        }
        c.right(
            1068.,
            690.,
            format!("BIOS    {}", shown(&self.metrics.bios)),
            14.,
            DIM,
        );
        if matches!(self.panel.page, Page::Sensors | Page::Activity) {
            let start = if self.panel.page == Page::Sensors {
                290.
            } else {
                250.
            };
            let area = c.rect(38., start, 1022., 650. - start);
            let scale = c.scale;
            self.scroll_list(ui, area, scale, f);
        }
    }
    fn overview(&self, c: &Canvas, f: &Frame) {
        let m = &self.metrics;
        c.card(28., 148., 656., 242.);
        c.local(174., 269.).laptop();
        c.fit(319., 189., 345., &m.model, 28., LIGHT);
        let cpu = clean(&m.cpu);
        let (chip, cores) = cpu.split_once(" / ").unwrap_or((&cpu, ""));
        c.fit(319., 234., 340., chip, 18., LIGHT);
        c.fit(
            319.,
            259.,
            340.,
            &format!("{}    •    {}", shown(cores), shown(&m.ram)),
            14.,
            DIM,
        );
        c.rule(319., 283., 338.);
        let graphics = clean(&m.gpu);
        let mut gpus = graphics.split(" / ").collect::<Vec<_>>();
        gpus.sort_by_key(|g| !g.contains("NVIDIA"));
        c.fit(319., 315., 340., gpus[0], 17., LIGHT);
        if gpus.len() > 1 {
            c.fit(319., 341., 340., &gpus[1..].join(" / "), 14., DIM);
        }
        c.card(700., 148., 372., 242.);
        c.left(724., 181., "ACTIVE COOLING", 13., DIM);
        c.fit(724., 219., 260., &profile_label(f, self.mode), 28., LIME);

        c.rule(724., 249., 324.);
        let game = match f.game {
            Some(true) => "On",
            Some(false) => "Off",
            None => "Not reported",
        };
        for (i, (name, v, col)) in [
            (
                "Game Shift",
                game,
                if f.game == Some(true) { LIME } else { LIGHT },
            ),
            (
                "Physical G key",
                if self.key { "Ready" } else { "Unavailable" },
                if self.key { LIME } else { DIM },
            ),
            ("CPU load", shown(&m.load), LIGHT),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 278. + 36. * i as f32;
            c.left(724., y, name, 16., DIM);
            c.right(1047., y, v, 16., col);
        }
        for i in 0..2 {
            self.thermal_card(c, f, i)
        }
    }
    fn thermal_card(&self, c: &Canvas, f: &Frame, i: usize) {
        let x = 28. + 530. * i as f32;
        let color = COLORS[i];
        c.card(x, 407., 514., 250.);
        c.dot(c.p(x + 28., 439.), 4., color);
        c.left(x + 42., 439., ["CPU", "GPU"][i], 17., color);
        c.right(x + 488., 439., "Last 2 min", 14., DIM);
        let peak = self
            .samples
            .iter()
            .filter_map(|(_, s)| s.visible_temp()[i])
            .max();
        let (temp, caption) = self.temperature_caption(f, i, peak);
        c.left(
            x + 24.,
            487.,
            temp.map_or_else(|| "N/A".into(), |v| format!("{v} °C")),
            36.,
            if f.visible_temp()[i].is_none() {
                DIM
            } else {
                LIGHT
            },
        );
        c.left(x + 25., 526., caption, 14., DIM);
        let rect = c.rect(x + 165., 465., 323., 68.);
        for n in 0..=2 {
            c.rule(x + 165., 465. + n as f32 * 34., 323.);
        }
        let now = Instant::now();
        let mut prev: Option<(Instant, Pos2)> = None;
        let mut hover = None;
        let response =
            c.ui.interact(rect, c.ui.id().with(("trend", i)), Sense::hover());
        let mut mesh = egui::Mesh::default();
        let mut lines = Vec::new();
        for &(t, ref s) in &self.samples {
            let Some(temp) = s.visible_temp()[i] else {
                prev = None;
                continue;
            };
            let age = now.saturating_duration_since(t).as_secs_f32();
            if age > 120. {
                continue;
            }
            let p = pos2(
                rect.right() - rect.width() * age / 120.,
                rect.bottom() - rect.height() * temp.min(110) as f32 / 110.,
            );
            if let Some((_, a)) =
                prev.filter(|(last, _)| t.saturating_duration_since(*last) < Duration::from_secs(4))
            {
                let j = mesh.vertices.len() as u32;
                for pt in [a, p] {
                    mesh.colored_vertex(pt, color.gamma_multiply(0.26));
                    mesh.colored_vertex(pos2(pt.x, rect.bottom()), C::TRANSPARENT);
                }
                mesh.add_triangle(j, j + 1, j + 2);
                mesh.add_triangle(j + 1, j + 3, j + 2);
                lines.push((a, p));
            }
            if let Some(m) = response.hover_pos() {
                let d = (p.x - m.x).abs();
                if d < 9. * c.k && hover.is_none_or(|(dist, _, _, _)| d < dist) {
                    hover = Some((d, p, age, temp));
                }
            }
            prev = Some((t, p));
        }
        c.ui.painter().add(Shape::mesh(mesh));
        for (a, b) in lines {
            c.line(a, b, 2., color);
        }
        if let Some((_, p)) = prev {
            c.dot(p, 5.5, color.gamma_multiply(0.24));
            c.dot(p, 3., color);
        }
        if let Some((_, p, age, temp)) = hover {
            c.dot(p, 4., LIGHT);
            response.on_hover_text(format!("{temp} °C    •    {age:.0} s ago"));
        }
        c.rule(x + 24., 553., 464.);
        let pct = percent(f.rpm[i], self.latest.max[i]);
        c.left(x + 24., 579., format!("{} RPM", val(f.rpm[i])), 19., LIGHT);
        c.right(x + 488., 579., format!("{}%", val(pct)), 18., color);
        c.meter(x + 24., 598., 464., pct, color);
        c.left(
            x + 24.,
            629.,
            format!("Maximum   {} RPM", val(self.latest.max[i])),
            14.,
            DIM,
        );
        c.right(
            x + 488.,
            629.,
            format!("Extra boost   {}", val(f.boost[i])),
            14.,
            DIM,
        );
    }
    fn pager(&mut self, c: &Canvas, count: usize, size: usize) -> usize {
        let pages = count.div_ceil(size).max(1);
        self.panel.offset = self.panel.offset.min(pages - 1);
        let p = self.panel.offset;
        if pages > 1 {
            let delta = c.ui.input(|i| i.raw_scroll_delta.y);
            if c.btn(
                c.rect(774., 164., 78., 35.),
                "Prev",
                false,
                p > 0,
                "Previous page",
            ) || delta > 0.
            {
                self.panel.offset = p.saturating_sub(1);
            }
            c.mid(906., 181., format!("{} / {}", p + 1, pages), 15., DIM);
            if c.btn(
                c.rect(965., 164., 82., 35.),
                "Next",
                false,
                p + 1 < pages,
                "Next page",
            ) || delta < 0.
            {
                self.panel.offset = (p + 1).min(pages - 1);
            }
        }
        self.panel.offset * size
    }
    fn processors(&mut self, c: &Canvas) {
        let n = self.metrics.cores.len();
        let start = self.pager(c, n, 16);
        c.left(
            30.,
            178.,
            format!("CPU load    {}", shown(&self.metrics.load)),
            25.,
            LIGHT,
        );
        c.fit(30., 211., 985., &clean(&self.metrics.cpu), 16., DIM);
        if n == 0 {
            c.mid(
                550.,
                428.,
                "Logical processor readings unavailable",
                18.,
                DIM,
            );
        }
        for (j, (id, load, mhz)) in self.metrics.cores.iter().skip(start).take(16).enumerate() {
            let x = 28. + 264. * (j % 4) as f32;
            let y = 241. + 106. * (j / 4) as f32;
            c.card(x, y, 252., 94.);
            c.left(
                x + 17.,
                y + 23.,
                format!("Thread {:02}", start + j + 1),
                16.,
                LIGHT,
            );
            c.right(x + 235., y + 23., format!("{load}%"), 18., FIRE);
            c.meter(x + 17., y + 45., 218., Some(*load), FIRE);
            c.left(x + 17., y + 71., format!("ID  {id}"), 13., DIM);
            c.right(
                x + 235.,
                y + 71.,
                if *mhz > 0 {
                    format!("{mhz} MHz")
                } else {
                    "—".into()
                },
                13.,
                DIM,
            );
        }
    }
    fn readings(&mut self, c: &Canvas) {
        c.left(30., 180., "Sensor readings", 24., LIGHT);
        for (i, (name, tip)) in [
            ("Thermals", "Live temperature and fan readings"),
            ("Profiles", "Dell cooling presets and their purpose"),
            (
                "Raw data",
                "Last full scan with firmware codes and sensor IDs",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            if c.btn(
                c.rect(647. + i as f32 * 144., 159., 136., 40.),
                name,
                self.panel.sensor == i,
                true,
                tip,
            ) {
                self.panel.sensor = i;
            }
        }
        #[cfg(windows)]
        if self.panel.sensor == 0 {
            self.gpu
                .button(c, self.metrics.power.starts_with("AC connected"));
        }
        let caption=match self.panel.sensor{
            0 if self.gpu.failed=>"NVIDIA temperature unavailable. Check AC power and the NVIDIA driver.".into(),
            0 if self.gpu.reading.is_some_and(|(at,_)|at.elapsed().as_secs()<120)=>{
                let (t,v)=self.gpu.reading.unwrap();
                format!("NVIDIA snapshot    {v} °C    •    {} s ago    /    One-time reading, no background polling",t.elapsed().as_secs())
            },
            0 if cfg!(windows) =>"Check NVIDIA reads once on AC power and may briefly wake the GPU. No automatic polling.".into(),
            0=>"Fan speed is measured. Extra boost is a request from 0 to 100, separate from speed.".into(),
            1=>"Performance is Dell’s Balanced Performance preset. G Mode is controlled separately.".into(),
            _=>match self.scan_at{
                None=>"Waiting for a full sensor scan".into(),
                Some(at)=>format!("Last Dell scan    {} s ago   •   {} ms{}",at.elapsed().as_secs(),self.latest.ms.unwrap_or_default(),if self.mode==Mode::Monitor{""}else{"   •   Full scans pause during active control"}),
            },
        };
        c.left(30., 216., caption, 14., DIM);
        c.card(28., 242., 1044., 415.);
        let headings = match self.panel.sensor {
            0 => ["SENSOR", "WHAT IT SHOWS", "READING"],
            1 => ["PROFILE", "PURPOSE", "STATUS"],
            _ => ["SENSOR", "SOURCE", "READING"],
        };
        c.left(53., 267., headings[0], 13., DIM);
        c.left(375., 267., headings[1], 13., DIM);
        c.right(1025., 267., headings[2], 13., DIM);
        c.rule(52., 289., 975.);
    }
    fn sensor_rows(&self, f: &Frame) -> Vec<(String, String, String, C)> {
        let mut rows = Vec::new();
        if self.panel.sensor == 0 {
            for (i, name) in ["CPU", "GPU"].into_iter().enumerate() {
                let color = COLORS[i];
                let uncertain = i == 1 && f.temp[1] == Some(30);
                let number = |v: Option<u32>, unit: &str| {
                    v.map_or_else(|| "—".into(), |n| format!("{n}{unit}"))
                };
                rows.push((
                    format!("{name} temperature"),
                    if uncertain {
                        self.last_gpu().map_or_else(
                            || "Dell may report 30 °C while the GPU sleeps".into(),
                            |(_, caption)| format!("Dell uncertain   /   {caption}"),
                        )
                    } else {
                        "Dell temperature sensor".into()
                    },
                    if uncertain {
                        self.last_gpu()
                            .map_or_else(|| "Uncertain".into(), |(v, _)| format!("{v} °C"))
                    } else {
                        number(f.temp[i], " °C")
                    },
                    color,
                ));
                rows.push((
                    format!("{name} fan"),
                    format!(
                        "{} of reported maximum",
                        number(percent(f.rpm[i], self.latest.max[i]), "%")
                    ),
                    number(f.rpm[i], " RPM"),
                    color,
                ));
                rows.push((
                    format!("{name} fan maximum"),
                    "Rated speed reported by Dell".into(),
                    number(self.latest.max[i], " RPM"),
                    color,
                ));
                rows.push((
                    format!("{name} extra boost"),
                    "Cooling added to the automatic fan curve".into(),
                    number(f.boost[i], " / 100"),
                    color,
                ));
            }
            for (n, _, v) in &self.metrics.sensors {
                rows.push((n.clone(), "Libre Hardware Monitor".into(), v.clone(), LIGHT));
            }
        } else if self.panel.sensor == 1 {
            if cfg!(target_os = "linux") && f.rows.iter().any(|r| r["name"] == "Available profiles")
            {
                for r in &f.rows {
                    if r["name"] == "Available profiles" {
                        for p in r["value"].as_str().unwrap_or("").split_whitespace() {
                            rows.push((
                                profile(p),
                                r["source"].as_str().unwrap_or("Kernel").into(),
                                if p == f.code {
                                    "Active".into()
                                } else {
                                    "Available".into()
                                },
                                LIGHT,
                            ));
                        }
                    }
                }
                return rows;
            }
            for (code, purpose) in [
                ("0xa5", "Prioritizes lower power use"),
                ("0xa3", "Reduces fan noise"),
                ("0xa0", "Balances cooling and noise"),
                ("0xa1", "Prioritizes sustained performance"),
                ("0xab", "Game Shift on AC power"),
            ] {
                let active = f.code == code;
                let available = self
                    .latest
                    .rows
                    .iter()
                    .any(|r| r["name"] == "Available profile" && r["value"] == code);
                let status = if active {
                    "Active"
                } else if code == "0xab" {
                    match f.game {
                        Some(false) => "Off",
                        Some(true) => "Switch on",
                        None => "Not reported",
                    }
                } else if available {
                    "Available"
                } else {
                    "Not reported"
                };
                rows.push((
                    profile(code),
                    purpose.into(),
                    status.into(),
                    if active { LIME } else { LIGHT },
                ));
            }
        } else {
            for r in &self.latest.rows {
                let source = r["source"].as_str().unwrap_or("");
                let name = r["name"].as_str().unwrap_or("");
                let unit = r["unit"].as_str().unwrap_or("");
                let value = match &r["value"] {
                    Value::String(code) if name.contains("profile") => {
                        format!("{}   ·   {code}", profile(code))
                    }
                    Value::String(s) => s.clone(),
                    Value::Bool(b) => {
                        if *b {
                            "On".into()
                        } else {
                            "Off".into()
                        }
                    }
                    v => format!("{v} {}", if unit == "C" { "°C" } else { unit }),
                };
                rows.push((name.into(), source.into(), value, LIGHT));
            }
            rows.extend(
                self.metrics
                    .sensors
                    .iter()
                    .map(|(n, s, v)| (n.clone(), s.clone(), v.clone(), LIGHT)),
            );
        }
        rows
    }
    fn scroll_list(&self, ui: &mut Ui, area: Rect, scale: Vec2, f: &Frame) {
        let activity = self.panel.page == Page::Activity;
        let rows = if activity {
            Vec::new()
        } else {
            self.sensor_rows(f)
        };
        let count = if activity { self.log.len() } else { rows.len() };
        let k = scale.x.min(scale.y);
        let height = 44. * scale.y;
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
        child.spacing_mut().item_spacing.y = 0.;
        child.visuals_mut().widgets.hovered.bg_fill = LIME;
        egui::ScrollArea::vertical()
            .id_salt(("detail-list", activity, self.panel.sensor))
            .auto_shrink([false, false])
            .show_rows(&mut child, height, count, |ui, range| {
                for i in range {
                    let (r, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    let c = Canvas {
                        ui,
                        o: r.left_top(),
                        k,
                        scale,
                    };
                    if activity {
                        let msg = &self.log[i];
                        let (time, event) = msg.trim().split_once(' ').unwrap_or(("", msg));
                        let event = event.trim();
                        let color = if event.starts_with("Confirmed") {
                            LIME
                        } else if event.starts_with("Requested") || event.starts_with("Game Shift")
                        {
                            ICE
                        } else if event.contains("stopped") {
                            BAD
                        } else {
                            DIM
                        };
                        c.right(80., 22., time, 14., DIM);
                        c.dot(c.p(112., 22.), 4.5, color);
                        c.fit(
                            139.,
                            22.,
                            846.,
                            event,
                            16.,
                            if color == DIM { LIGHT } else { color },
                        );
                    } else {
                        let (name, desc, value, color) = &rows[i];
                        c.fit(15., 22., 305., name, 16., *color);
                        c.fit(337., 22., 425., desc, 15., DIM);
                        if value.chars().count() > 23 {
                            c.fit(770., 22., 217., value, 15., LIGHT)
                        } else {
                            c.right(987., 22., value, 16., LIGHT);
                        }
                    }
                    if i + 1 < count {
                        c.rule(15., 43., 972.);
                    }
                }
            });
    }
    fn events(&mut self, c: &Canvas) {
        c.left(30., 181., "Control history", 24., LIGHT);
        let copied = self
            .panel
            .copied
            .is_some_and(|t| t.elapsed() < Duration::from_secs(2));
        if c.btn(
            c.rect(882., 164., 184., 35.),
            if copied { "Copied" } else { "Copy session log" },
            copied,
            !self.log.is_empty(),
            "Copy the last 60 control events to your clipboard",
        ) {
            c.ui.ctx()
                .copy_text(self.log.iter().cloned().collect::<Vec<_>>().join("\n"));
            self.panel.copied = Some(Instant::now());
        }
        let sub = if let Some(t) = self.session {
            format!(
                "Game Shift    {}    /    Peak CPU {} °C    GPU {} °C",
                clock(t.elapsed()),
                peak_text(self.peaks[0]),
                peak_text(self.peaks[1])
            )
        } else if self.summary.is_empty() {
            "Newest first    /    Time since app launch".into()
        } else {
            self.summary.clone()
        };
        c.left(30., 213., sub, 14., DIM);
        c.card(28., 242., 1044., 415.);
        if self.log.is_empty() {
            c.mid(550., 438., "No control changes this session", 18., DIM);
        }
    }
    fn settings(&mut self, c: &Canvas) {
        c.card(28., 148., 1044., 151.);
        c.left(54., 182., "Background startup", 22., LIGHT);
        #[cfg(windows)]
        {
            if let Some(rx) = &self.panel.saving {
                if let Ok(result) = rx.try_recv() {
                    self.panel.startup_error = result.err().unwrap_or_default();
                    self.panel.saving = None;
                }
            }
            let enabled = startup::enabled();
            let busy = self.panel.saving.is_some();
            c.left(
                54.,
                220.,
                "Start G15 Play in the tray at Windows sign-in",
                17.,
                LIGHT,
            );
            c.left(54.,257.,"Windows will ask for administrator access. The app hides once sensors, the G key and tray are ready.",15.,DIM);
            let r = c.hit(c.rect(893., 192., 148., 50.), "start-at-login", !busy);
            c.right(
                966.,
                216.,
                if busy {
                    "Saving…"
                } else if enabled {
                    "On"
                } else {
                    "Off"
                },
                17.,
                if enabled { LIME } else { LIGHT },
            );
            c.box_at(
                c.rect(982., 201., 58., 30.),
                15.,
                if enabled { LIME } else { EDGE },
                if r.hovered() || r.has_focus() {
                    LIGHT
                } else {
                    EDGE
                },
            );
            c.dot(
                c.p(if enabled { 1025. } else { 997. }, 216.),
                10.,
                if enabled { BG } else { LIGHT },
            );
            if r.clicked() && !busy {
                let (tx, rx) = mpsc::channel();
                self.panel.saving = Some(rx);
                std::thread::spawn(move || {
                    let _ = tx.send(startup::change(!enabled));
                });
            }
        }
        #[cfg(not(windows))]
        c.left(
            54.,
            230.,
            "Automatic tray startup is available on Windows.",
            16.,
            DIM,
        );
        c.card(28., 316., 1044., 341.);
        c.left(54., 350., "How cooling works", 22., LIGHT);
        let rows=[
            ("Performance","Uses Dell Balanced Performance. The firmware sets the base fan speeds.",LIME),
            ("G Mode","On AC power, press G to enable Game Shift. Press again to restore the previous controls.",LIME),
            ("Smart","Uses the higher of CPU or GPU + 5 °C. Boost drops after 10 seconds of lower demand.",FIRE),
            ("Curve","Each fan follows the hotter chip. Boost drops after a decrease of at least 3 °C for 8 seconds.",ICE),
            ("Fixed","Adds a constant boost to Balanced. Zero returns fan speed control to Dell.",ICE)
        ];
        for (i, (label, info, color)) in rows.into_iter().enumerate() {
            let y = 403. + 55. * i as f32;
            c.rule(54., y - 27., 992.);
            c.left(54., y, label, 17., color);
            c.fit(235., y, 798., info, 16., LIGHT);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_only_appear_in_raw_readings() {
        let (tx, _) = mpsc::channel();
        let (events, rx) = mpsc::channel();
        let mut app = Dashboard::connected(tx, rx, None, mpsc::channel().1);
        let f = parse(&serde_json::json!({"readings":[
            {"name":"GPU","unit":"C","value":30,"source":"Dell WMI 0x06"},
            {"name":"Active profile","value":"0xa1","source":"Dell WMI"}
        ]}));
        assert_eq!(f.temp[1], Some(30));
        assert_eq!(f.visible_temp()[1], None);
        events
            .send(Event::Sample(
                Box::new(f.clone()),
                Mode::Monitor,
                String::new(),
                Instant::now(),
            ))
            .unwrap();
        app.refresh();
        assert!(app.log[0].contains("Performance") && !app.log[0].contains("0x"));
        for i in 0..=2 {
            app.panel.sensor = i;
            let rows = app.sensor_rows(&f);
            assert_eq!(format!("{rows:?}").contains("0x"), i == 2);
            if i == 0 {
                assert!(rows.iter().any(|r| r.2 == "Uncertain"));
            }
        }
    }
    #[test]
    fn detail_tabs_paginate_and_return_without_changing_control() {
        let (tx, actions) = mpsc::channel();
        let mut app = Dashboard::connected(tx, mpsc::channel().1, None, mpsc::channel().1);
        app.details = true;
        app.fixed = true;
        app.editing = true;
        app.metrics.cores = (0..20).map(|i| (format!("0,{i}"), i * 5, 3100)).collect();
        app.metrics.cpu = "12th Gen Intel(R) Core(TM) i5-12500H   /   12 cores, 16 threads".into();
        app.metrics.gpu = "Intel(R) UHD Graphics   /   NVIDIA GeForce RTX 3050 Laptop GPU".into();
        app.latest.rows = vec![
            serde_json::json!({"source":"Dell WMI 0x32","name":"Fan speed","value":2200,"unit":"RPM"});
            14
        ];
        for i in 0..15 {
            app.note(format!("Entry {i}"));
        }
        let f = Frame {
            temp: [Some(52), Some(30)],
            rpm: [Some(2000), Some(2100)],
            ..Default::default()
        };
        for i in (0..8).rev() {
            app.samples
                .push_back((Instant::now() - Duration::from_secs(i), f.clone()));
        }
        for (width, height) in [
            (800., 525.),
            (1100., 720.),
            (1536., 793.),
            (1920., 1080.),
            (900., 950.),
        ] {
            app.details = true;
            let ctx = egui::Context::default();
            let k = width / 1100.;
            let screen = vec2(width, height);
            let click = |app: &mut Dashboard, x, y| {
                let pos = pos2(x * k, y * height / 720.);
                for pressed in [None, Some(true), Some(false)] {
                    let mut input = egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, screen)),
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
                    let result = ctx.run(input, |ctx| {
                        egui::CentralPanel::default()
                            .frame(egui::Frame::NONE)
                            .show(ctx, |ui| app.device_page(ui, &f));
                    });
                    for clipped in result.shapes {
                        if let Shape::Text(t) = clipped.shape {
                            let rect = t.visual_bounding_rect();
                            assert!(
                                rect.min.x >= -1.
                                    && rect.min.y >= -1.
                                    && rect.max.x <= screen.x + 1.
                                    && rect.max.y <= screen.y + 1.,
                                "{:?} outside {:?}",
                                rect,
                                screen
                            );
                        }
                    }
                }
            };
            for (i, (page, _)) in NAV.into_iter().enumerate() {
                click(&mut app, 93. + 134. * i as f32, 101.);
                assert_eq!(app.panel.page, page);
                if page == Page::Sensors {
                    for n in [1, 2, 0] {
                        click(&mut app, 710. + 144. * n as f32, 176.);
                        assert_eq!(app.panel.sensor, n);
                    }
                }
                if matches!(page, Page::Processors) {
                    click(&mut app, 1005., 180.);
                    assert_eq!(app.panel.offset, 1);
                    click(&mut app, 810., 180.);
                    assert_eq!(app.panel.offset, 0);
                }
            }
            click(&mut app, 982., 43.);
            assert!(!app.details && app.fixed && app.editing);
            assert!(actions.try_recv().is_err());
        }
    }
}
