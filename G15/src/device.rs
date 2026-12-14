//! Shared state and hardware contract for supervised cooling.
pub const IDS: [u8; 2] = [0x32, 0x33];

#[derive(Clone, Copy)]
pub enum Expected {
    Profile(u32),
    Boost([u32; 2]),
}
pub trait Device {
    #[cfg(not(test))]
    fn settle(&mut self, expected: Expected) -> Result<State, String>;

    // The firmware adapter uses the target to stop waiting early. It always
    // returns the actual sample, including external overrides and partial writes.
    #[cfg(test)]
    fn settle(&mut self, expected: Expected) -> Result<State, String> {
        match expected {
            Expected::Profile(p) => assert!(matches!(p, 0xa0 | 0xa1 | 0xa3 | 0xa5 | 0xab)),
            Expected::Boost(b) => assert!(b.into_iter().all(|value| value <= 100)),
        }
        self.sample()
    }
    fn profile(&mut self, _code: u32) -> Result<(), String> {
        Err("Profile switching unavailable".into())
    }
    fn boost(&mut self, id: u8, raw: u32) -> Result<(), String>;
    fn sample(&mut self) -> Result<State, String>;
}

#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct State {
    pub rpm: [u32; 2],
    pub boost: [u32; 2],
    pub temp: [u32; 2],
    pub profile: u32,
}
