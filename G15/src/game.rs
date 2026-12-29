//! The Dell Game Shift switch and thermal profile are independent.
use crate::device::{Device, Expected, State};
pub trait Hardware: Device {
    fn game(&self) -> Result<bool, String>;
    fn toggle(&self) -> Result<(), String>;
    fn on_ac(&self) -> bool;
}
const GAME: u32 = 0xab;
struct Session<H: Hardware> {
    hw: H,
    previous: u32,
    owned: bool,
}
impl<H: Hardware> Session<H> {
    fn prepare(mut hw: H) -> Result<Self, String> {
        if !hw.on_ac() {
            return Err("Connect AC power for Game Shift".into());
        }
        let initial = hw.sample()?;
        if hw.game()?
            || !matches!(initial.profile, 0xa0 | 0xa1 | 0xa3 | 0xa5)
            || initial.boost != [0, 0]
        {
            return Err(
                "Game Shift or a controller is already active. Check firmware state.".into(),
            );
        }
        if initial.temp.iter().any(|t| !(1..125).contains(t)) {
            return Err("Invalid temperature".into());
        }
        Ok(Self {
            hw,
            previous: initial.profile,
            owned: false,
        })
    }
    fn engage(&mut self) -> Result<State, String> {
        if !self.hw.on_ac() || self.hw.game()? || self.hw.sample()?.profile != self.previous {
            return Err("Starting state changed".into());
        }
        self.owned = true;
        self.hw.toggle()?;
        self.hw.profile(GAME)?;
        let s = self.hw.settle(Expected::Boost([100; 2]))?;
        self.validate(s)
    }
    fn check(&mut self) -> Result<State, String> {
        let s = self.hw.sample()?;
        self.validate(s)
    }
    fn validate(&self, s: State) -> Result<State, String> {
        let switch = self.hw.game()?;
        if !self.hw.on_ac() {
            return Err("AC disconnected".into());
        }
        if !switch || s.profile != GAME {
            return Err(format!(
                "Game Shift verification failed. Switch {switch}, profile {:#x}",
                s.profile
            ));
        }
        if s.temp.iter().any(|t| !(1..125).contains(t)) {
            return Err("Temperature unavailable".into());
        }
        Ok(s)
    }
    fn restore(&mut self) -> Result<(), String> {
        if !self.owned {
            return Ok(());
        }
        // Always re-read before toggling. A failed method may have reached firmware.
        for _ in 0..3 {
            if let Ok(true) = self.hw.game() {
                let _ = self.hw.toggle();
            }
            if let Ok(s) = self.hw.sample() {
                if s.profile == GAME || s.profile == 0xa1 {
                    let _ = self.hw.profile(self.previous);
                }
                if self.hw.game() == Ok(false) {
                    if let Ok(now) = self.hw.sample() {
                        if now.profile == self.previous {
                            for (id, value) in [50, 51].into_iter().zip(now.boost) {
                                if value == 100 {
                                    let _ = self.hw.boost(id, 0);
                                }
                            }
                        }
                    }
                }
            }
            let settled = self.hw.settle(Expected::Boost([0; 2]));
            if let (Ok(false), Ok(s)) = (self.hw.game(), settled) {
                if s.profile == self.previous && s.boost == [0, 0] {
                    self.owned = false;
                    return Ok(());
                }
                if matches!(s.profile, 0xa0 | 0xa3 | 0xa5) && s.profile != self.previous {
                    self.owned = false;
                    return Err(format!(
                        "External profile {:#x} retained. Previous profile {:#x}.",
                        s.profile, self.previous
                    ));
                }
            }
        }
        Err(format!(
            "Could not confirm Game Shift off and profile {:#x}. Check Dell firmware.",
            self.previous
        ))
    }
}
impl<H: Hardware> Drop for Session<H> {
    fn drop(&mut self) {
        let _ = self.restore();
    }
}

#[cfg(windows)]
pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    use std::{
        io::{self, BufRead, Write},
        sync::mpsc,
        time::{Duration, Instant},
    };
    let mut report = crate::Report::new("game");
    let hw = crate::windows::checked_device(&mut report)?;
    let mut g = Session::prepare(hw)?;
    let (tx, rx) = mpsc::sync_channel(1);
    {
        std::thread::spawn(move || {
            for line in io::stdin().lock().lines() {
                if line.as_deref().ok() != Some("sample") || tx.send(Instant::now()).is_err() {
                    break;
                }
            }
        });
    }
    let result = (|| -> Result<(), String> {
        let mut last = Instant::now();
        let mut stopped = [0; 2];
        for n in 0u64.. {
            {
                match rx.recv_timeout(Duration::from_secs(5)) {
                    Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
                    Ok(t) if t.elapsed().as_secs() < 4 && last.elapsed().as_secs() < 6 => {}
                    _ => return Err("Dashboard signal expired".into()),
                }
            }
            last = Instant::now();
            let s = if n == 0 { g.engage()? } else { g.check()? };
            // High valid temperatures are handled by firmware. Keep Game Shift
            // active so its cooling remains available; the dashboard warns.
            for (count, rpm) in stopped.iter_mut().zip(s.rpm) {
                *count = if rpm == 0 { *count + 1 } else { 0 };
                if *count >= 10 {
                    return Err("Fan reads zero RPM. Ending Game Shift.".into());
                }
            }
            {
                let mut v = serde_json::json!(s);
                v["game"] = true.into();
                v["previous"] = g.previous.into();
                writeln!(io::stdout().lock(), "{v}").map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    })();
    g.restore()?;
    result?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    struct Fake {
        boost: [u32; 2],
        flag: Cell<bool>,
        code: u32,
        ac: bool,
        reject: bool,
    }
    impl Device for Fake {
        fn sample(&mut self) -> Result<State, String> {
            Ok(State {
                temp: [50, 45],
                rpm: [2000; 2],
                boost: self.boost,
                profile: self.code,
            })
        }
        fn boost(&mut self, id: u8, v: u32) -> Result<(), String> {
            assert_eq!(v, 0);
            self.boost[(id - 50) as usize] = v;
            Ok(())
        }
        fn profile(&mut self, p: u32) -> Result<(), String> {
            if !self.reject {
                self.code = p
            }
            Ok(())
        }
    }
    impl Hardware for Fake {
        fn game(&self) -> Result<bool, String> {
            Ok(self.flag.get())
        }
        fn toggle(&self) -> Result<(), String> {
            self.flag.set(!self.flag.get());
            Ok(())
        }
        fn on_ac(&self) -> bool {
            self.ac
        }
    }
    fn fake() -> Fake {
        Fake {
            boost: [0; 2],
            flag: Cell::new(false),
            code: 0xa3,
            ac: true,
            reject: false,
        }
    }
    #[test]
    fn high_valid_temperatures_do_not_cancel_game_shift() {
        let mut session = Session::prepare(fake()).unwrap();
        session.engage().unwrap();
        for _ in 0..20 {
            let mut sample = session.hw.sample().unwrap();
            sample.temp = [99, 90];
            assert!(session.validate(sample).is_ok());
        }
        session.restore().unwrap();
    }
    #[test]
    fn restores_observed_5520_residual_state() {
        let mut g = Session::prepare(fake()).unwrap();
        g.engage().unwrap();
        g.hw.flag.set(false);
        g.hw.code = 0xa1;
        g.hw.boost = [100, 100];
        g.restore().unwrap();
        assert_eq!((g.hw.code, g.hw.boost), (0xa3, [0, 0]));
        assert!(!g.hw.flag.get());
    }
    #[test]
    fn restores_quiet() {
        let mut g = Session::prepare(fake()).unwrap();
        g.engage().unwrap();
        g.restore().unwrap();
        assert_eq!(g.hw.code, 0xa3);
        assert!(!g.hw.flag.get());
    }
    #[test]
    fn profile_failure_rolls_back() {
        let mut g = Session::prepare(fake()).unwrap();
        g.hw.reject = true;
        assert!(g.engage().is_err());
        g.restore().unwrap();
        assert!(!g.hw.flag.get());
    }
    #[test]
    fn power_loss_stops() {
        let mut g = Session::prepare(fake()).unwrap();
        g.engage().unwrap();
        g.hw.ac = false;
        assert!(g.check().is_err());
        g.restore().unwrap();
    }
    #[test]
    fn no_double_toggle() {
        let mut g = Session::prepare(fake()).unwrap();
        g.engage().unwrap();
        g.hw.flag.set(false);
        g.restore().unwrap();
        assert!(!g.hw.flag.get());
    }
    #[test]
    fn existing_session_untouched() {
        let h = fake();
        h.flag.set(true);
        assert!(Session::prepare(h).is_err());
    }
}
