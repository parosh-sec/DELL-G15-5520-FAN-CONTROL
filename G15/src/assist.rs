//! The helper exclusively owns its boost requests. Firmware retains the base curve.
use crate::device::{Device, Expected, State, IDS};
use crate::policy::{interpolate, Mode};

struct Session<D: Device> {
    dev: D,
    owned: [bool; 2],
    target: [u32; 2],
    mode: Mode,
    curve_temp: Option<u32>,
    fan_start: [Option<u64>; 2],
    warm: u8,
    cool_since: Option<u64>,
    base: Option<u32>,
    initialized: bool,
}
impl<D: Device> Session<D> {
    fn new(dev: D) -> Self {
        Self {
            dev,
            owned: [false; 2],
            target: [0; 2],
            mode: Mode::Smart,
            curve_temp: None,
            fan_start: [None; 2],
            warm: 0,
            cool_since: None,
            base: None,
            initialized: false,
        }
    }
    fn release(&mut self) -> Result<(), String> {
        if !self.owned.contains(&true) {
            return Ok(());
        }
        for _ in 0..3 {
            for (i, id) in IDS.iter().enumerate() {
                if self.owned[i] {
                    let _ = self.dev.boost(*id, 0);
                }
            }
            if let Ok(s) = self.dev.settle(Expected::Boost([0, 0])) {
                for (i, v) in s.boost.iter().enumerate() {
                    if *v == 0 {
                        self.owned[i] = false
                    }
                }
                if !self.owned.contains(&true) {
                    self.target = [0; 2];
                    self.cool_since = None;
                    return Ok(());
                }
            }
        }
        Err("Cannot confirm release. Check both raw boosts with g15ctl status.".into())
    }
    fn finish(&mut self) -> Result<(), String> {
        self.release()?;
        if let Some(base) = self.base {
            let s = self.dev.sample()?;
            if s.profile == 0xa0 && s.boost == [0, 0] {
                self.dev.profile(base)?;
                if self.dev.settle(Expected::Profile(base))?.profile != base {
                    return Err("Previous thermal preset was not restored".into());
                }
            }
            self.base = None;
        }
        Ok(())
    }
    fn smart(&mut self, cpu: u32, gpu: u32, sec: u64) -> [u32; 2] {
        // GPU reaches the next cooling step earlier. Ignore isolated moderate spikes.
        let heat = cpu.max(gpu + 5);
        let demand = match heat {
            0..=64 => 0,
            65..=74 => 20,
            75..=84 => 40,
            85..=91 => 70,
            _ => 100,
        };
        let old = self.target[0];
        if demand > old {
            self.cool_since = None;
            self.warm = self.warm.saturating_add(1);
            if demand >= 70 || self.warm >= 3 {
                self.warm = 0;
                return [demand; 2];
            }
        } else {
            self.warm = 0;
            if demand < old && sec.saturating_sub(*self.cool_since.get_or_insert(sec)) >= 10 {
                self.cool_since = None;
                return [demand; 2];
            }
            if demand == old {
                self.cool_since = None;
            }
        }
        self.target
    }
    fn tick(&mut self, sec: u64) -> Result<State, String> {
        let began = std::time::Instant::now();
        let s = self.dev.sample()?;
        self.process(sec, s, began)
    }
    fn update_policy(&mut self, next: Mode) -> Result<(), String> {
        if !self.mode.can_update_to(next) {
            return Err("Unsupported control transition".into());
        }
        self.mode = next;
        self.cool_since = None;
        self.curve_temp = None;
        self.warm = 0;
        // Keep ownership, original preset, and running fan watchdog timers intact.
        Ok(())
    }
    fn process(&mut self, sec: u64, s: State, began: std::time::Instant) -> Result<State, String> {
        if began.elapsed() > std::time::Duration::from_secs(4) {
            return Err("Hardware response expired".into());
        }
        let mut changed = false;
        for (i, v) in s.boost.iter().enumerate() {
            if *v != self.target[i] {
                self.owned[i] = false;
                changed = true;
            }
        }
        if changed {
            return Err("Unexpected boost. Check for another controller.".into());
        }
        if !matches!(s.profile, 0xa0 | 0xa1 | 0xa3 | 0xa5)
            || s.rpm.iter().any(|v| *v > 5500)
            || s.temp.iter().any(|v| !(1..125).contains(v))
        {
            return Err("Invalid sensors or profile changed".into());
        }
        let [cpu, gpu] = s.temp;
        if let Mode::Profile(code) = self.mode {
            if s.profile != code {
                self.dev.profile(code)?;
                let verified = self.dev.settle(Expected::Profile(code))?;
                if verified.profile != code {
                    return Err(format!(
                        "Requested {code:#x}, firmware reports {:#x}",
                        verified.profile
                    ));
                }
                return Ok(verified);
            }
            return Ok(s);
        }
        if !self.initialized {
            self.initialized = true;
            if s.profile != 0xa0 {
                self.base = Some(s.profile);
                self.dev.profile(0xa0)?;
                let began = std::time::Instant::now();
                let verified = self.dev.settle(Expected::Profile(0xa0))?;
                return self.process(sec, verified, began);
            }
        }
        if s.profile != 0xa0 {
            return Err("Select Balanced (0xA0) before applying fan boost".into());
        }
        if matches!(self.mode, Mode::Manual(_) | Mode::Curve(_) | Mode::Smart) {
            let next = match self.mode {
                Mode::Smart => self.smart(cpu, gpu, sec),
                Mode::Manual(v) => v,
                Mode::Curve(c) => {
                    let hot = cpu.max(gpu);
                    let t = match self.curve_temp {
                        Some(old) if hot < old && hot + 3 > old => {
                            self.cool_since = None;
                            old
                        }
                        Some(old)
                            if hot < old
                                && sec.saturating_sub(*self.cool_since.get_or_insert(sec)) < 8 =>
                        {
                            old
                        }
                        _ => {
                            self.cool_since = None;
                            hot
                        }
                    };
                    self.curve_temp = Some(t);
                    interpolate(c, t)
                }
                _ => unreachable!(),
            };
            for i in 0..2 {
                if self.fan_start[i].is_some_and(|t| sec.saturating_sub(t) >= 10) && s.rpm[i] == 0 {
                    return Err(format!("Fan {} reports 0 RPM after 10 seconds", i + 1));
                }
            }
            if next == self.target {
                return Ok(s);
            }
            for (i, id) in IDS.iter().enumerate() {
                if self.target[i] == next[i] {
                    continue;
                }
                self.owned[i] = true;
                self.dev.boost(*id, next[i])?;
                if next[i] == 0 {
                    self.fan_start[i] = None
                } else {
                    self.fan_start[i].get_or_insert(sec);
                }
            }
            let after = self.dev.settle(Expected::Boost(next))?;
            if after.boost != next || after.profile != 0xa0 {
                return Err(format!(
                    "Requested {next:?}, Dell returned {:?} on profile {:#x}",
                    after.boost, after.profile
                ));
            }
            self.target = next;
            self.owned = next.map(|v| v > 0);
            return Ok(after);
        }
        Err("Unsupported session mode".into())
    }
}
impl<D: Device> Drop for Session<D> {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}

#[cfg(windows)]
pub fn serve(mode: Mode) -> Result<(), Box<dyn std::error::Error>> {
    use std::{
        io::{self, BufRead, Write},
        sync::mpsc,
        time::{Duration, Instant},
    };
    mode.validate()?;
    if matches!(mode, Mode::Monitor | Mode::Gaming) {
        return Err("Use status for monitoring".into());
    }
    let mut r = crate::Report::new("detect");
    let dev = crate::windows::checked_device(&mut r)?;
    let mut session = Session::new(dev);
    session.mode = mode;
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            let next = if line == "sample" {
                None
            } else if let Ok(m) = serde_json::from_str::<Mode>(&line) {
                Some(m)
            } else {
                break;
            };
            if tx.send((Instant::now(), next)).is_err() {
                break;
            }
        }
    });
    let start = Instant::now();
    let mut last = Instant::now();
    let result = (|| -> Result<(), String> {
        loop {
            match rx.recv_timeout(Duration::from_secs(5)) {
                Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
                Err(_) => return Err("Dashboard heartbeat lost".into()),
                Ok((t, _))
                    if t.elapsed() > Duration::from_secs(4)
                        || last.elapsed() > Duration::from_secs(6) =>
                {
                    return Err("Sample expired".into())
                }
                Ok((_, Some(next))) => session.update_policy(next)?,
                Ok((_, None)) => {}
            }
            last = Instant::now();
            let s = session.tick(start.elapsed().as_secs())?;
            let mut out = io::stdout().lock();
            writeln!(out, "{}", serde_json::to_string(&s).unwrap()).map_err(|e| e.to_string())?;
            if matches!(mode, Mode::Profile(_)) {
                return Ok(());
            }
        }
    })();
    session.finish()?;
    result?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Mock {
        state: State,
        fail: bool,
        log: Vec<(u8, u32)>,
    }
    impl Device for Mock {
        fn profile(&mut self, code: u32) -> Result<(), String> {
            if !self.fail {
                self.state.profile = code
            }
            Ok(())
        }
        fn sample(&mut self) -> Result<State, String> {
            Ok(self.state)
        }
        fn boost(&mut self, id: u8, v: u32) -> Result<(), String> {
            self.log.push((id, v));
            self.state.boost[(id - 50) as usize] = v;
            if self.fail && id == 51 && v > 0 {
                Err("failed".into())
            } else {
                Ok(())
            }
        }
    }
    fn setup() -> Session<Mock> {
        Session::new(Mock {
            state: State {
                rpm: [2000; 2],
                temp: [74, 45],
                profile: 160,
                boost: [0; 2],
            },
            fail: false,
            log: vec![],
        })
    }
    #[test]
    fn changing_curve_and_fixed_keeps_base_and_watchdog() {
        let mut s = setup();
        s.dev.state.profile = 161;
        s.mode = Mode::Smart;
        s.tick(0).unwrap();
        s.update_policy(Mode::Curve(Mode::DEFAULT_CURVE)).unwrap();
        s.tick(1).unwrap();
        s.update_policy(Mode::Manual([35, 35])).unwrap();
        assert_eq!(s.tick(4).unwrap().boost, [35; 2]);
        assert!(s.update_policy(Mode::Gaming).is_err());
        assert!(s.update_policy(Mode::Manual([110, 0])).is_err());
        s.dev.state.rpm = [0; 2];
        assert!(s.tick(11).is_err());
        s.finish().unwrap();
        assert_eq!(s.dev.state.profile, 161);
        assert_eq!(s.dev.state.boost, [0; 2]);
    }
    #[test]
    fn independent_sliders_release_only_the_requested_fan() {
        let mut s = setup();
        s.mode = Mode::Manual([0, 35]);
        assert_eq!(s.tick(0).unwrap().boost, [0, 35]);
        s.tick(1).unwrap();
        s.release().unwrap();
        assert_eq!(s.dev.log, [(51, 35), (51, 0)]);
    }
    #[test]
    fn manual_partial_error_restores_both() {
        let mut s = setup();
        s.dev.fail = true;
        s.mode = Mode::Manual([50, 75]);
        assert!(s.tick(0).is_err());
        s.release().unwrap();
        assert_eq!(s.dev.state.boost, [0, 0]);
    }
    #[test]
    fn profile_needs_confirmation() {
        let mut s = setup();
        s.mode = Mode::Profile(163);
        s.dev.fail = true;
        assert!(s.tick(0).is_err());
        s.dev.fail = false;
        assert_eq!(s.tick(1).unwrap().profile, 163);
        assert!(s.dev.log.is_empty());
    }
    #[test]
    fn curve_uses_hotter_chip_and_holds_decreases() {
        let mut s = setup();
        s.mode = Mode::Curve([[0, 10, 20, 30, 40, 50], [0, 20, 40, 60, 80, 100]]);
        s.dev.state.temp = [51, 75];
        assert_eq!(s.tick(0).unwrap().boost, [35, 70]);
        s.dev.state.temp = [55, 40];
        assert_eq!(s.tick(1).unwrap().boost, [35, 70]);
        assert_eq!(s.tick(9).unwrap().boost, [15, 30]);
        s.dev.state.temp = [90, 40];
        assert_eq!(s.tick(10).unwrap().boost, [50, 100]);
    }
    #[test]
    fn smart_tracks_heat_and_restores_quiet() {
        let mut s = setup();
        s.dev.state.profile = 163;
        s.mode = Mode::Smart;
        for sec in 0..2 {
            assert_eq!(s.tick(sec).unwrap().boost, [0; 2]);
        }
        assert_eq!(s.tick(2).unwrap().boost, [20; 2]);
        s.dev.state.temp = [60, 87];
        assert_eq!(s.tick(3).unwrap().boost, [100; 2]);
        s.dev.state.temp = [55, 40];
        assert_eq!(s.tick(4).unwrap().boost, [100; 2]);
        assert_eq!(s.tick(14).unwrap().boost, [0; 2]);
        s.finish().unwrap();
        assert_eq!(s.dev.state.profile, 163);
    }
    #[test]
    fn custom_does_not_reassert_after_external_change() {
        let mut s = setup();
        s.dev.state.profile = 161;
        s.mode = Mode::Manual([35; 2]);
        assert_eq!(s.tick(0).unwrap().profile, 160);
        s.dev.state.profile = 163;
        assert!(s.tick(1).is_err());
        s.finish().unwrap();
        assert_eq!(s.dev.state.profile, 163);
        assert_eq!(s.dev.state.boost, [0; 2]);
    }
    #[test]
    fn sustained_and_cooldown() {
        let mut s = setup();
        for i in 0..3 {
            s.tick(i).unwrap();
        }
        assert_eq!(s.dev.log.len(), 2);
        s.dev.state.temp = [50, 40];
        s.tick(3).unwrap();
        s.tick(12).unwrap();
        assert_eq!(s.dev.log.len(), 2);
        assert_eq!(s.tick(13).unwrap().boost, [0; 2]);
    }
    #[test]
    fn partial_failure_releases_both() {
        let mut s = setup();
        s.dev.fail = true;
        s.dev.state.temp = [90, 44];
        assert!(s.tick(0).is_err());
        s.release().unwrap();
        assert_eq!(s.dev.state.boost, [0; 2]);
    }
    #[test]
    fn invalid_or_foreign_state_never_activates() {
        let mut s = setup();
        s.dev.state.temp = [95, 0];
        assert!(s.tick(0).is_err());
        s.dev.state.temp = [90, 44];
        s.dev.state.boost = [10, 0];
        assert!(s.tick(1).is_err());
        assert!(s.dev.log.is_empty());
    }
    #[test]
    fn stalled_fan_stops_session() {
        let mut s = setup();
        s.dev.state.temp = [86, 50];
        s.tick(0).unwrap();
        s.dev.state.rpm[1] = 0;
        assert!(s.tick(10).is_err());
        s.release().unwrap();
        assert_eq!(s.dev.state.boost, [0, 0]);
    }
    #[test]
    fn external_override_is_not_cleared() {
        let mut s = setup();
        s.dev.state.temp = [90, 50];
        s.tick(0).unwrap();
        s.dev.state.boost = [55, 70];
        assert!(s.tick(1).is_err());
        s.release().unwrap();
        assert_eq!(s.dev.state.boost, [55, 0]);
    }
    #[test]
    fn uncertain_gpu_cannot_override_hot_cpu() {
        let mut s = setup();
        s.dev.state.temp = [90, 50];
        s.tick(0).unwrap();
        s.dev.state.temp = [90, 30];
        assert_eq!(s.tick(12).unwrap().boost, [70; 2]);
    }
    #[test]
    fn short_spike_does_not_activate() {
        let mut s = setup();
        s.tick(0).unwrap();
        s.dev.state.temp = [55, 30];
        s.tick(1).unwrap();
        assert!(s.dev.log.is_empty());
    }
}
