//! Display-only GPU snapshots. Never feed cached temperatures into the fan policy.
use super::*;
const MAX_AGE: Duration = Duration::from_secs(120);
#[derive(Default)]
pub(super) struct Snapshot {
    pub reading: Option<(Instant, u32)>,
    pub failed: bool,
    #[cfg(windows)]
    started: Option<Instant>,
    #[cfg(windows)]
    pending: Option<mpsc::Receiver<Option<(Instant, u32)>>>,
}
impl Snapshot {
    #[cfg(windows)]
    pub fn refresh(&mut self) {
        if let Some(rx) = &self.pending {
            let value = match rx.try_recv() {
                Ok(v) => v,
                Err(mpsc::TryRecvError::Disconnected) => None,
                Err(mpsc::TryRecvError::Empty) => return,
            };
            self.failed = value.is_none();
            self.reading = value;
            self.pending = None;
        }
    }
    #[cfg(windows)]
    pub fn button(&mut self, c: &Canvas, ac: bool) {
        let remaining = self
            .started
            .map_or(0, |t| 30u64.saturating_sub(t.elapsed().as_secs()));
        let label = if self.pending.is_some() {
            "Checking…".into()
        } else if !ac {
            "NVIDIA • AC only".into()
        } else if remaining > 0 {
            format!("Retry in {remaining} s")
        } else {
            "Check NVIDIA".into()
        };
        let hint="One temperature check on AC power. This may briefly wake the GPU. No automatic polling.";
        if c.btn(
            c.rect(393., 159., 208., 40.),
            &label,
            false,
            ac && self.pending.is_none() && remaining == 0,
            hint,
        ) {
            let (tx, rx) = mpsc::channel();
            self.started = Some(Instant::now());
            self.failed = false;
            self.pending = Some(rx);
            std::thread::spawn(move || {
                let _ = tx.send(probe().map(|t| (Instant::now(), t)));
            });
        }
    }
}
#[cfg(any(windows, test))]
fn parse_temperature(s: &str) -> Option<u32> {
    s.trim()
        .parse::<u32>()
        .ok()
        .filter(|v| (1..125).contains(v))
}
#[cfg(windows)]
fn probe() -> Option<u32> {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::System::Power::*;
    let mut power: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
    if unsafe { GetSystemPowerStatus(&mut power) } == 0 || power.ACLineStatus != 1 {
        return None;
    }
    let tool =
        std::path::PathBuf::from(std::env::var_os("SystemRoot")?).join("System32/nvidia-smi.exe");
    let mut child = Command::new(tool)
        .args([
            "--query-gpu=temperature.gpu",
            "--format=csv,noheader,nounits",
        ])
        .creation_flags(0x08000000)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(None) if start.elapsed() < Duration::from_secs(5) => {
                std::thread::sleep(Duration::from_millis(50))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let out = child.wait_with_output().ok()?;
    parse_temperature(std::str::from_utf8(&out.stdout).ok()?)
}

impl Dashboard {
    pub(super) fn temperature_caption(
        &self,
        f: &Frame,
        i: usize,
        peak: Option<u32>,
    ) -> (Option<u32>, String) {
        if i == 1 && f.temp[1] == Some(30) {
            return self
                .last_gpu()
                .map(|(v, caption)| (Some(v), caption))
                .unwrap_or((None, "Possibly idle".into()));
        }
        (f.visible_temp()[i], format!("Peak  {} °C", val(peak)))
    }
    pub(super) fn last_gpu(&self) -> Option<(u32, String)> {
        let dell = self
            .samples
            .iter()
            .rev()
            .find_map(|(t, s)| s.visible_temp()[1].map(|v| (*t, v)));
        let (t, v) = dell
            .into_iter()
            .chain(self.gpu.reading)
            .max_by_key(|(t, _)| *t)?;
        let age = t.elapsed();
        (age < MAX_AGE).then(|| (v, format!("Last • {} s ago", age.as_secs())))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(windows)]
    #[test]
    #[ignore = "Queries the real GPU once on AC and may briefly wake it"]
    fn one_shot_on_ac() {
        let t = probe().expect("NVIDIA reading unavailable");
        println!("NVIDIA snapshot {t} °C");
    }
    #[test]
    fn direct_reading_must_be_one_valid_temperature() {
        assert_eq!(parse_temperature("30\r\n"), Some(30));
        for invalid in ["N/A", "0", "125", "41\n42", ""] {
            assert_eq!(parse_temperature(invalid), None);
        }
    }
    #[test]
    fn previous_readings_expire_and_do_not_replace_live_samples() {
        let mut app = Dashboard::connected(
            mpsc::channel().0,
            mpsc::channel().1,
            None,
            mpsc::channel().1,
        );
        let now = Instant::now();
        app.gpu.reading = Some((now - Duration::from_secs(121), 54));
        assert!(app.last_gpu().is_none());
        app.samples.push_back((
            now - Duration::from_secs(10),
            Frame {
                temp: [Some(62), Some(47)],
                ..Default::default()
            },
        ));
        app.samples.push_back((
            now,
            Frame {
                temp: [Some(61), Some(30)],
                ..Default::default()
            },
        ));
        assert_eq!(app.last_gpu().unwrap().0, 47);
        app.gpu.reading = Some((now, 48));
        assert_eq!(app.last_gpu().unwrap().0, 48);
        assert_eq!(app.samples.back().unwrap().1.visible_temp()[1], None);
    }
}
