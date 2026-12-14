use serde::Serialize;
#[cfg(any(windows, test))]
mod assist;
#[cfg(any(windows, test))]
mod game;
#[cfg(any(windows, test))]
use g15ctl::policy;
use serde_json::{json, Value};
use std::{
    env,
    process::{Command, ExitCode},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

#[cfg(any(windows, test))]
mod dell;
#[cfg(any(windows, test))]
mod device;
#[cfg(any(target_os = "linux", test))]
mod linux;
#[cfg(windows)]
mod windows;

const HELP: &str =
    "g15ctl [status|detect|sensors|fans|profiles|diagnose|baseline] [--json] [--nvidia] [--save]
Linux only: g15ctl profile <name> requests a writable ACPI profile listed by profiles.\nbaseline collects 15 status samples about two seconds apart.
Default: read-only status. diagnose includes inventory and timings.
--save creates a timestamped JSON report in the working directory.
--nvidia queries nvidia-smi for sensors (may wake a sleeping GPU).
Exit 0 complete, 1 partial/unavailable, 2 invalid arguments.";

#[derive(Serialize, serde::Deserialize)]
struct Report {
    command: String,
    os: String,
    unix_ms: u128,
    readings: Vec<Reading>,
    issues: Vec<String>,
    elapsed_ms: u128,
}
#[derive(Serialize, serde::Deserialize)]
struct Reading {
    group: String,
    source: String,
    name: String,
    value: Value,
    unit: String,
}
impl Report {
    fn new(cmd: &str) -> Self {
        Self {
            command: cmd.into(),
            os: env::consts::OS.into(),
            unix_ms: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis(),
            readings: vec![],
            issues: vec![],
            elapsed_ms: 0,
        }
    }
    fn wants(&self, group: &str) -> bool {
        self.command == "diagnose"
            || self.command == group
            || (self.command == "status" && group != "detect")
    }
    fn add(&mut self, g: &str, s: &str, k: &str, v: impl Into<Value>, u: &str) {
        self.readings.push(Reading {
            group: g.into(),
            source: s.into(),
            name: k.into(),
            value: v.into(),
            unit: u.into(),
        })
    }
    fn validate(&mut self) {
        for g in ["detect", "fans", "sensors", "profiles"] {
            if self.wants(g) && !self.readings.iter().any(|r| r.group == g) {
                self.issues.push(format!("{g}: unavailable"));
            }
        }
    }
    fn print(&self) {
        println!(
            "g15ctl / {} / {} / {} ms",
            self.os, self.command, self.elapsed_ms
        );
        for r in &self.readings {
            println!(
                "{:<25} {} {}  [{}]",
                r.name,
                r.value
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| r.value.to_string()),
                r.unit,
                r.source
            );
        }
        for issue in &self.issues {
            println!("! {issue}")
        }
    }
}
fn temperature(r: &mut Report, source: &str, label: &str, value: f64) {
    if value > 0.0 && value < 125.0 {
        r.add("sensors", source, label, json!(value), "C")
    } else {
        r.issues
            .push(format!("{source} {label}: invalid temperature {value}"))
    }
}
fn nvidia(r: &mut Report) {
    #[cfg(windows)]
    let tool = std::path::PathBuf::from(env::var_os("SystemRoot").unwrap_or_default())
        .join("System32/nvidia-smi.exe");
    #[cfg(not(windows))]
    let tool = "nvidia-smi";
    match Command::new(tool)
        .args([
            "--query-gpu=index,temperature.gpu,power.draw",
            "--format=csv,noheader,nounits",
        ])
        .output()
    {
        Ok(out) if out.status.success() && !out.stdout.is_empty() => {
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                let parts: Vec<_> = line.split(',').map(str::trim).collect();
                if let [id, temp, power] = parts.as_slice() {
                    let s = format!("nvidia-smi GPU {id}");
                    if let Ok(t) = temp.parse() {
                        temperature(r, &s, "GPU", t)
                    } else {
                        r.issues.push(format!("{s}: temperature unavailable"))
                    }
                    match power.parse::<f64>() {
                        Ok(p) if p.is_finite() && p >= 0.0 => {
                            r.add("sensors", &s, "GPU power", p, "W")
                        }
                        _ => r.issues.push(format!("{s}: power unavailable")),
                    }
                } else {
                    r.issues.push("nvidia-smi: malformed response".into())
                }
            }
        }
        Ok(_) => r.issues.push("nvidia-smi: no usable response".into()),
        Err(e) => r.issues.push(format!("nvidia-smi: {e}")),
    }
}
fn main() -> ExitCode {
    if env::args().skip(1).eq(["--version"]) {
        println!("g15ctl {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    #[cfg(windows)]
    if env::args().skip(1).eq(["game", "--session"]) {
        return match game::run() {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
        };
    }
    #[cfg(target_os = "linux")]
    if matches!(env::args().len(), 3 | 4) && env::args().nth(1).as_deref() == Some("profile") {
        if env::args().len() == 4 {
            let mut line = String::new();
            if env::args().nth(3).as_deref() != Some("--session")
                || std::io::stdin().read_line(&mut line).is_err()
                || line.trim() != "sample"
            {
                return ExitCode::FAILURE;
            }
        }
        let requested = env::args().nth(2).unwrap();
        if let Err(e) = linux::select(std::path::Path::new("/sys"), &requested) {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
        let r = snapshot("status", false);
        if !r
            .readings
            .iter()
            .any(|v| v.name == "Active profile" && v.value == requested)
        {
            eprintln!("Active profile changed");
            return ExitCode::FAILURE;
        }
        println!("{}", serde_json::to_string(&r).unwrap());
        return ExitCode::SUCCESS;
    }
    if env::args().skip(1).eq(["status", "--stream"]) {
        use std::io::{self, BufRead, Write};
        for request in io::stdin().lock().lines() {
            if request.as_deref().ok() != Some("sample") {
                break;
            }
            let report = snapshot("status", false);
            if writeln!(
                io::stdout().lock(),
                "{}",
                serde_json::to_string(&report).unwrap()
            )
            .is_err()
            {
                break;
            }
        }
        return ExitCode::SUCCESS;
    }
    #[cfg(windows)]
    if env::args().len() == 3 && env::args().nth(1).as_deref() == Some("control") {
        let mode = if let Ok(m) = serde_json::from_str::<policy::Mode>(&env::args().nth(2).unwrap())
        {
            m
        } else {
            return ExitCode::from(2);
        };
        if let Err(e) = assist::serve(mode) {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
        return ExitCode::SUCCESS;
    }
    let mut cmd = None;
    let mut save = false;
    let (mut json_output, mut gpu) = (false, false);
    for arg in env::args().skip(1) {
        match arg.as_str() {
            "--help" | "-h" => {
                println!("{HELP}");
                return ExitCode::SUCCESS;
            }
            "--json" => json_output = true,
            "--save" => save = true,
            "--nvidia" => gpu = true,
            "detect" | "status" | "fans" | "sensors" | "profiles" | "diagnose" | "baseline"
                if cmd.is_none() =>
            {
                cmd = Some(arg)
            }
            _ => {
                eprintln!("Unexpected argument: {arg}\n{HELP}");
                return ExitCode::from(2);
            }
        }
    }
    let cmd = cmd.as_deref().unwrap_or("status");
    let baseline = cmd == "baseline";
    let group = if baseline { "status" } else { cmd };
    if gpu && !Report::new(group).wants("sensors") {
        eprintln!("--nvidia requires status, sensors or diagnose");
        return ExitCode::from(2);
    }
    let mut samples = Vec::new();
    for i in 0..if baseline { 15 } else { 1 } {
        let start = Instant::now();
        let r = snapshot(group, gpu);
        if !json_output {
            if baseline {
                println!("Sample {}/15", i + 1);
            }
            r.print();
        }
        samples.push(r);
        if baseline && i < 14 {
            std::thread::sleep(std::time::Duration::from_secs(2).saturating_sub(start.elapsed()));
        }
    }
    let data = if baseline {
        serde_json::to_string_pretty(&samples)
    } else {
        serde_json::to_string_pretty(&samples[0])
    }
    .unwrap();
    let mut partial = samples.iter().any(|r| !r.issues.is_empty());
    if save {
        use std::io::Write;
        let name = format!("g15-snapshot-{}.json", samples[0].unix_ms);
        match std::fs::File::create_new(&name).and_then(|mut f| f.write_all(data.as_bytes())) {
            Ok(()) => eprintln!("Saved {name}"),
            Err(e) => {
                eprintln!("Cannot save {name}: {e}");
                partial = true;
            }
        }
    }
    if json_output {
        println!("{data}")
    }
    ExitCode::from(u8::from(partial))
}

fn snapshot(group: &str, gpu: bool) -> Report {
    let mut r = Report::new(group);
    let start = Instant::now();
    #[cfg(windows)]
    windows::collect(&mut r);
    #[cfg(target_os = "linux")]
    linux::collect(&mut r, std::path::Path::new("/sys"));
    if gpu {
        nvidia(&mut r)
    }
    r.validate();
    r.elapsed_ms = start.elapsed().as_millis();
    r
}
