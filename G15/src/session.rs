#[derive(Default, Clone, Debug)]
struct Frame {
    game: Option<bool>,
    previous: Option<u64>,
    temp: [Option<u32>; 2],
    rpm: [Option<u32>; 2],
    boost: [Option<u32>; 2],
    profile: String,
    code: String,
    max: [Option<u32>; 2],
    rows: Vec<Value>,
    ms: Option<u64>,
}
fn game_heat_warning(f: &Frame) -> Option<String> {
    let cpu = f.temp[0].filter(|t| *t >= 97);
    let gpu = f.visible_temp()[1].filter(|t| *t >= 87);
    if cpu.is_none() && gpu.is_none() {
        return None;
    }
    let mut sensors = Vec::new();
    if let Some(t) = cpu {
        sensors.push(format!("CPU {t} °C"));
    }
    if let Some(t) = gpu {
        sensors.push(format!("GPU {t} °C"));
    }
    Some(format!(
        "High temperature · {} · G Mode stays active",
        sensors.join(" / ")
    ))
}
impl Frame {
    // On this G15, 30 can be a sleeping-GPU placeholder. Keep the raw sample
    // for diagnostics and the unchanged controller; omit it from temperature plots.
    fn visible_temp(&self) -> [Option<u32>; 2] {
        [self.temp[0], self.temp[1].filter(|v| *v != 30)]
    }
}
fn peak_text(n: u32) -> String {
    if n == 0 {
        "—".into()
    } else {
        n.to_string()
    }
}
fn number(v: &Value) -> Option<u32> {
    v.as_f64()
        .filter(|n| n.is_finite() && *n >= 0.)
        .map(|n| n.round() as u32)
}
fn profile(s: &str) -> String {
    match s {
        "0xa0" => "Balanced",
        "0xab" => "G-Mode",
        "0xa1" => "Performance",
        "0xa5" => "Battery",
        "0xa3" => "Quiet",
        "low-power" => "Battery",
        "balanced" => "Balanced",
        "quiet" => "Quiet",
        "balanced-performance" => "Balanced performance",
        "performance" => "Performance",
        "cool" => "Cool",
        "custom" => "Custom",
        _ => "Unknown preset",
    }
    .into()
}
fn linux_choice(f: &Frame, id: u32) -> Option<&'static str> {
    let r = f
        .rows
        .iter()
        .find(|r| r["name"] == "Available profiles" && r["source"] == "ACPI")?;
    let names = r["value"].as_str()?;
    let has = |p: &str| names.split_whitespace().any(|v| v == p);
    let name = match id {
        165 => "low-power",
        163 => "quiet",
        160 => "balanced",
        161 if has("balanced-performance") => "balanced-performance",
        161 => "performance",
        _ => return None,
    };
    has(name).then_some(name)
}
fn parse(data: &Value) -> Frame {
    let mut f = Frame {
        game: data["game"].as_bool(),
        previous: data["previous"].as_u64(),
        ..Default::default()
    };
    if data.get("temp").is_some() {
        for i in 0..2 {
            f.temp[i] = number(&data["temp"][i]);
            f.rpm[i] = number(&data["rpm"][i]);
            f.boost[i] = number(&data["boost"][i]);
        }
        f.code = format!("0x{:x}", data["profile"].as_u64().unwrap_or(0));
        f.profile = profile(&f.code);
        return f;
    }
    f.ms = data["elapsed_ms"].as_u64();
    f.rows = data["readings"].as_array().cloned().unwrap_or_default();
    for r in data["readings"].as_array().into_iter().flatten() {
        let src = r["source"].as_str().unwrap_or("");
        let name = r["name"].as_str().unwrap_or("");
        let v = number(&r["value"]);
        if r["unit"] == "C" {
            let n = name.to_ascii_lowercase();
            if n == "cpu" || src.starts_with("coretemp/") {
                f.temp[0] = f.temp[0].max(v)
            }
            if n == "gpu" || (src.starts_with("nvidia/") && src.ends_with("/temp1_input")) {
                f.temp[1] = f.temp[1].max(v)
            }
        }
        if name == "Active profile" {
            f.code = r["value"].as_str().unwrap_or("").into();
            f.profile = profile(&f.code)
        }
        if name == "Game Shift" {
            f.game = r["value"].as_bool();
        }
        for (i, id) in ["Dell WMI 0x32", "Dell WMI 0x33"].iter().enumerate() {
            let dell = src.starts_with("dell_smm/")
                || src.starts_with("dell_smm_hwmon/")
                || src.starts_with("alienware")
                || src.starts_with("dell_ddv/");
            if (src == *id && name == "Fan speed")
                || dell && src.ends_with(&format!("/fan{}_input", i + 1))
            {
                f.rpm[i] = v
            }
            if src == *id && name == "Maximum"
                || dell && src.ends_with(&format!("/fan{}_max", i + 1))
            {
                f.max[i] = v;
            }
            if (src == *id && name == "Boost")
                || dell && src.ends_with(&format!("/fan{}_boost", i + 1))
            {
                f.boost[i] = v
            }
        }
    }
    f
}
fn command() -> Command {
    let c = Command::new(
        std::env::current_exe()
            .unwrap()
            .with_file_name(if cfg!(windows) {
                "g15ctl.exe"
            } else {
                "g15ctl"
            }),
    );
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut c = c;
        c.creation_flags(0x08000000);
        c
    }
    #[cfg(not(windows))]
    c
}

enum Action {
    Toggle,
    Set(Mode),
    Quit,
}
enum Event {
    Key(bool, bool),
    Switching(Mode),
    Sample(Box<Frame>, Mode, String, Instant),
    Error(String),
}
fn after_toggle(current: Mode, resume: &mut Mode) -> Mode {
    if current == Mode::Gaming {
        return *resume;
    }
    *resume = current;
    Mode::Gaming
}

fn launch_ready(f: &Frame, key: bool, tray: bool) -> bool {
    key && tray
        && f.game == Some(false)
        && matches!(f.code.as_str(), "0xa0" | "0xa1" | "0xa3" | "0xa5")
        && f.boost == [Some(0); 2]
        && f.temp.iter().chain(&f.rpm).all(Option::is_some)
}

fn return_status(f: &Frame, mode: Mode, previous: Option<u64>) -> String {
    let profile_ok = if mode == Mode::Monitor {
        previous.is_some_and(|v| format!("0x{v:x}") == f.code)
    } else {
        f.code == "0xa0" && previous.is_some()
    };
    let confirmed = if mode == Mode::Monitor {
        f.game == Some(false) && f.boost == [Some(0); 2]
    } else {
        matches!(mode, Mode::Manual(_) | Mode::Curve(_) | Mode::Smart)
    };
    if profile_ok && confirmed {
        format!("OFF  •  Restored {} / {}", f.profile, describe(mode))
    } else {
        "Session ended. Check the current profile and fan readings in Details.".into()
    }
}
fn wake_dashboard(ctx: &egui::Context) {
    #[cfg(windows)]
    hotkey::wake(ctx);
    #[cfg(not(windows))]
    ctx.request_repaint();
}
fn worker(
    tx: mpsc::Sender<Event>,
    rx: mpsc::Receiver<Action>,
    notify: mpsc::Sender<String>,
    ctx: egui::Context,
) {
    let mut mode = Mode::Monitor;
    let mut resume = Mode::Monitor;
    let mut returning = false;
    let mut previous = None;
    let mut monitor = Frame::default();
    loop {
        let mut first = true;
        let mut cmd = command();
        if mode == Mode::Gaming {
            cmd.args(["game", "--session"]);
        } else if mode == Mode::Monitor {
            cmd.args(["status", "--stream"]);
        } else if let (true, Mode::Profile(id)) = (cfg!(target_os = "linux"), mode) {
            if let Some(name) = linux_choice(&monitor, id) {
                cmd.args(["profile", name, "--session"]);
            } else {
                let _ = tx.send(Event::Error("Unavailable kernel profile".into()));
                mode = Mode::Monitor;
                continue;
            }
        } else {
            cmd.arg("control")
                .arg(serde_json::to_string(&mode).unwrap());
        }
        let mut child = match cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
        {
            Ok(c) => c,
            Err(e) => {
                let _ = tx.send(Event::Error(format!("Cannot start g15ctl: {e}")));
                return;
            }
        };
        let mut out = BufReader::new(child.stdout.take().unwrap());
        let mut failed = false;
        let mut update = None;
        let action = loop {
            let mut line = String::new();
            let message = update.take().unwrap_or_else(|| String::from("sample\n"));
            if child
                .stdin
                .as_mut()
                .unwrap()
                .write_all(message.as_bytes())
                .is_err()
                || !matches!(out.read_line(&mut line),Ok(n) if n>0)
            {
                failed = true;
                break Action::Set(Mode::Monitor);
            }
            let Ok(v) = serde_json::from_str::<Value>(&line) else {
                failed = true;
                break Action::Set(Mode::Monitor);
            };
            let warning = v["issues"][0].as_str().unwrap_or("");
            let notice = if warning.contains("0x80041003") {
                "Dell sensor access denied. Check the Dell WMI interface and permissions.".into()
            } else {
                warning.into()
            };
            let frame = parse(&v);
            if cfg!(target_os = "linux") && mode == Mode::Monitor {
                monitor = frame.clone();
            }
            if first && mode == Mode::Gaming && frame.game == Some(true) && frame.code == "0xab" {
                previous = frame.previous;
                let _ = notify.send(
                    "ON  •  Game Shift and G-Mode confirmed. Press G again to return.".into(),
                );
            }
            if first && returning {
                let _ = notify.send(return_status(&frame, mode, previous.take()));
                returning = false;
            }
            first = false;
            if tx
                .send(Event::Sample(Box::new(frame), mode, notice, Instant::now()))
                .is_err()
            {
                break Action::Quit;
            }
            wake_dashboard(&ctx);
            if matches!(mode, Mode::Profile(_)) {
                break Action::Set(Mode::Monitor);
            }
            match rx.recv_timeout(Duration::from_secs(1)) {
                Err(mpsc::RecvTimeoutError::Disconnected) => break Action::Quit,
                Ok(Action::Set(next)) if mode.can_update_to(next) => {
                    update = Some(format!("{}\n", serde_json::to_string(&next).unwrap()));
                    mode = next;
                }
                Ok(a) => break a,
                _ => {}
            }
        };
        drop(child.stdin.take());
        let error = match child.wait_with_output() {
            Ok(o) if o.status.success() && !failed => None,
            Ok(o) => Some(format!(
                "Helper stopped. {}",
                String::from_utf8_lossy(&o.stderr).trim()
            )),
            Err(e) => Some(e.to_string()),
        };
        let next = match action {
            Action::Quit => return,
            Action::Set(m) => m,
            Action::Toggle => after_toggle(mode, &mut resume),
        };
        if let Some(e) = error {
            if mode == Mode::Gaming || returning || next == Mode::Gaming {
                let _ = notify.send(e.clone());
                returning = false;
            }
            if tx.send(Event::Error(e)).is_err() {
                return;
            }
            wake_dashboard(&ctx);
            if mode == Mode::Monitor {
                return;
            }
            mode = Mode::Monitor;
        } else {
            returning = mode == Mode::Gaming;
            if returning || next == Mode::Gaming {
                let _ = tx.send(Event::Switching(next));
                wake_dashboard(&ctx);
            }
            mode = next;
        }
    }
}
fn curve_path() -> std::path::PathBuf {
    std::env::var_os(if cfg!(windows) {
        "LOCALAPPDATA"
    } else {
        "HOME"
    })
    .map(std::path::PathBuf::from)
    .unwrap_or_default()
    .join(".g15-play-curve.json")
}
struct Dashboard {
    launch_minimized: bool,
    key: bool,
    tray: bool,
    session: Option<Instant>,
    peaks: [u32; 2],
    summary: String,
    tx: mpsc::Sender<Action>,
    rx: mpsc::Receiver<Event>,
    thread: Option<std::thread::JoinHandle<()>>,
    metrics_rx: mpsc::Receiver<metrics::Metrics>,
    metrics: metrics::Metrics,
    samples: VecDeque<(Instant, Frame)>,
    mode: Mode,
    pending: Option<Mode>,
    requested_at: Instant,
    latency: Option<Duration>,
    notice: String,
    error: String,
    notice_save: bool,
    editing: bool,
    manual: [u32; 2],
    sync: bool,
    curve: Curve,
    log: VecDeque<String>,
    start: Instant,
    latest: Frame,
    details: bool,
    panel: details::View,
    gpu: gpu::Snapshot,
    scan_at: Option<Instant>,
    fans: bool,
    channel: usize,
    fixed: bool,
}
impl Dashboard {
    fn new(ctx: egui::Context) -> Self {
        let (tx, actions) = mpsc::channel();
        let (events, rx) = mpsc::channel();
        let (notify, notices) = mpsc::channel();
        let repaint = ctx.clone();
        #[cfg(windows)]
        {
            let keys = tx.clone();
            let status = events.clone();
            std::thread::spawn(move || hotkey::listen(keys, status, notices, ctx));
        }
        #[cfg(not(windows))]
        let _ = (ctx, notices, events.send(Event::Key(false, false)));
        let thread = std::thread::spawn(move || worker(events, actions, notify, repaint));
        let (data, metrics_rx) = mpsc::channel();
        std::thread::spawn(move || metrics::watch(data));
        Self::connected(tx, rx, Some(thread), metrics_rx)
    }
    fn connected(
        tx: mpsc::Sender<Action>,
        rx: mpsc::Receiver<Event>,
        thread: Option<std::thread::JoinHandle<()>>,
        metrics_rx: mpsc::Receiver<metrics::Metrics>,
    ) -> Self {
        let curve = std::fs::read(curve_path())
            .ok()
            .and_then(|b| serde_json::from_slice::<Curve>(&b).ok())
            .filter(|c| Mode::Curve(*c).validate().is_ok())
            .unwrap_or(Mode::DEFAULT_CURVE);
        Self {
            launch_minimized: cfg!(windows) && std::env::args_os().any(|arg| arg == "--minimized"),
            key: false,
            tray: false,
            session: None,
            peaks: [0, 0],
            summary: String::new(),
            tx,
            rx,
            thread,
            metrics_rx,
            metrics: Default::default(),
            samples: VecDeque::new(),
            mode: Mode::Monitor,
            pending: None,
            requested_at: Instant::now(),
            latency: None,
            notice: String::new(),
            error: String::new(),
            notice_save: false,
            editing: false,
            manual: [35; 2],
            sync: true,
            curve,
            log: VecDeque::new(),
            start: Instant::now(),
            latest: Frame::default(),
            details: std::env::args_os().any(|arg| arg == "--details"),
            panel: Default::default(),
            gpu: Default::default(),
            scan_at: None,
            fans: false,
            channel: 0,
            fixed: false,
        }
    }
    fn note(&mut self, msg: String) {
        self.log
            .push_front(format!("{:>4}s   {}", self.start.elapsed().as_secs(), msg));
        self.log.truncate(60);
    }
    fn request(&mut self, mode: Mode) {
        if self.pending.is_some() {
            return;
        }
        if mode == self.mode
            || matches!(mode,Mode::Profile(n) if self.mode==Mode::Monitor &&
            self.samples.back().is_some_and(|(_,f)| f.code==format!("0x{n:x}")))
        {
            self.error.clear();
            return;
        }
        if let Err(e) = mode.validate() {
            self.error = e;
            return;
        }
        self.note(format!("Requested {}", describe(mode)));
        self.requested_at = Instant::now();
        self.error.clear();
        if self.tx.send(Action::Set(mode)).is_ok() {
            self.pending = Some(mode)
        } else {
            self.error = "Restart the dashboard to reconnect.".into()
        }
    }
    fn refresh(&mut self) {
        #[cfg(windows)]
        self.gpu.refresh();
        while let Ok(data) = self.metrics_rx.try_recv() {
            self.metrics = data
        }
        while let Ok(event) = self.rx.try_recv() {
            match event {
                Event::Key(key, tray) => {
                    self.key = key;
                    self.tray = tray;
                }
                Event::Switching(next) => {
                    self.error.clear();
                    if self.pending.is_none() {
                        self.requested_at = Instant::now();
                    }
                    self.pending = Some(next);
                    self.note(format!("Game Shift transition   /   {}", describe(next)));
                }
                Event::Sample(f, m, warning, at) => {
                    let f = *f;
                    if m == Mode::Gaming {
                        if self.session.is_none() {
                            self.session = Some(at);
                            self.peaks = [0; 2]
                        }
                        for (peak, t) in self.peaks.iter_mut().zip(f.visible_temp()) {
                            *peak = (*peak).max(t.unwrap_or(0));
                        }
                    } else if let Some(t) = self.session.take() {
                        self.summary = format!(
                            "Last session   {} min {:02} s    /    Peak CPU {} °C    GPU {} °C",
                            at.saturating_duration_since(t).as_secs() / 60,
                            at.saturating_duration_since(t).as_secs() % 60,
                            peak_text(self.peaks[0]),
                            peak_text(self.peaks[1])
                        );
                    }
                    let mode = if matches!(m, Mode::Profile(_)) {
                        Mode::Monitor
                    } else {
                        m
                    };
                    if self.pending == Some(m) {
                        self.pending = None;
                        let elapsed = at.saturating_duration_since(self.requested_at);
                        self.latency = Some(elapsed);
                        self.note(format!(
                            "Confirmed {} in {} ms",
                            if mode == Mode::Monitor {
                                f.profile.clone()
                            } else {
                                describe(mode)
                            },
                            elapsed.as_millis()
                        ));
                    }
                    if self
                        .samples
                        .back()
                        .is_none_or(|(_, s)| s.boost != f.boost || s.code != f.code)
                    {
                        self.note(format!(
                            "{}    •    CPU fan {} RPM, boost {}    •    GPU fan {} RPM, boost {}",
                            if !warning.is_empty() && f.profile.is_empty() {
                                "Readings unavailable".to_owned()
                            } else if mode == Mode::Monitor {
                                f.profile.clone()
                            } else {
                                describe(mode)
                            },
                            val(f.rpm[0]),
                            val(f.boost[0]),
                            val(f.rpm[1]),
                            val(f.boost[1])
                        ));
                    }
                    self.mode = mode;
                    self.notice = warning;
                    if m == Mode::Monitor && !f.rows.is_empty() {
                        self.latest = f.clone();
                        self.scan_at = Some(at);
                    }
                    self.samples.push_back((at, f));
                }
                Event::Error(e) => {
                    self.note(if e.to_ascii_lowercase().contains("0x") {
                        "Control stopped. Check the connection and sensor status.".into()
                    } else {
                        e.clone()
                    });
                    self.pending = None;
                    self.mode = Mode::Monitor;
                    self.error = e;
                }
            }
        }
        while self
            .samples
            .front()
            .is_some_and(|(t, _)| t.elapsed().as_secs() > 120)
        {
            self.samples.pop_front();
        }
    }
}
impl Drop for Dashboard {
    fn drop(&mut self) {
        let _ = self.tx.send(Action::Quit);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn game_warning_reports_only_hot_sensors() {
        let mut frame = Frame {
            temp: [Some(96), Some(86)],
            ..Default::default()
        };
        assert!(game_heat_warning(&frame).is_none());
        frame.temp = [Some(98), Some(88)];
        let warning = game_heat_warning(&frame).unwrap();
        assert!(warning.contains("CPU 98") && warning.contains("GPU 88"));
        frame.temp = [None, Some(30)];
        assert!(game_heat_warning(&frame).is_none());
    }
    #[test]
    fn key_round_trip_resumes_prior_control() {
        for initial in [
            Mode::Monitor,
            Mode::Manual([20, 35]),
            Mode::Smart,
            Mode::Curve(Mode::DEFAULT_CURVE),
        ] {
            let mut saved = Mode::Monitor;
            let game = after_toggle(initial, &mut saved);
            assert_eq!(game, Mode::Gaming);
            assert_eq!(after_toggle(game, &mut saved), initial);
        }
    }
    #[test]
    fn keep_visible_until_key_and_telemetry_are_ready() {
        let mut f = Frame {
            game: Some(false),
            code: "0xa0".into(),
            boost: [Some(0); 2],
            temp: [Some(40); 2],
            rpm: [Some(0); 2],
            ..Frame::default()
        };
        assert!(launch_ready(&f, true, true));
        assert!(!launch_ready(&f, false, true));
        assert!(!launch_ready(&f, true, false));
        f.game = None;
        assert!(!launch_ready(&f, true, true));
    }
    #[test]
    fn notification_does_not_confirm_residual_boost() {
        let mut f = Frame {
            game: Some(false),
            code: "0xa0".into(),
            boost: [Some(100); 2],
            ..Frame::default()
        };
        assert!(!return_status(&f, Mode::Monitor, Some(160)).contains("Restored"));
        f.boost = [Some(0); 2];
        assert!(return_status(&f, Mode::Monitor, Some(160)).contains("Restored"));
        assert!(!return_status(&f, Mode::Monitor, Some(161)).contains("Restored"));
    }
    #[test]
    fn linux_names_choices_and_fan_sources() {
        let f = parse(&serde_json::json!({"readings":[
        {"source":"ACPI","name":"Available profiles","value":"balanced quiet balanced-performance"},
        {"source":"ACPI","name":"Active profile","value":"quiet"},
        {"source":"dell_smm/hwmon2/fan1_max","value":4000},
        {"source":"dell_smm/hwmon2/fan1_input","value":2000},
        {"source":"other/hwmon1/fan1_input","value":9999}]}));
        assert_eq!(linux_choice(&f, 161), Some("balanced-performance"));
        assert_eq!(linux_choice(&f, 165), None);
        assert_eq!(f.profile, "Quiet");
        assert_eq!(f.rpm[0], Some(2000));
        assert_eq!(f.max[0], Some(4000));
    }
    #[test]
    fn windows_monitor_maps_by_id() {
        let f = parse(&serde_json::json!({"readings":[
 {"name":"Fan speed","source":"Dell WMI 0x33","value":2400},
 {"name":"Fan speed","source":"Dell WMI 0x32","value":0},
 {"name":"CPU","unit":"C","value":67.0},
 {"name":"Active profile","value":"0xa0"}]}));
        assert_eq!(f.profile, "Balanced");
        assert_eq!(f.temp, [Some(67), None]);
        assert_eq!(f.rpm, [Some(0), Some(2400)]);
    }
    #[test]
    fn assist_sample() {
        let f = parse(
            &serde_json::json!({"temp":[65,47],"rpm":[2134,2450],"boost":[35,35],"profile":160}),
        );
        assert_eq!(f.temp, [Some(65), Some(47)]);
        assert_eq!(f.boost, [Some(35); 2]);
        assert_eq!(f.profile, "Balanced");
    }
}
