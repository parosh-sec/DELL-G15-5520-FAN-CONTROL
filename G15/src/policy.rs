use serde::{Deserialize, Serialize};
pub const TEMPS: [u32; 6] = [40, 50, 60, 70, 80, 90];
pub type Curve = [[u32; 6]; 2];

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Mode {
    Gaming,
    Monitor,
    Smart,
    Manual([u32; 2]),
    Curve(Curve),
    Profile(u32),
}
impl Mode {
    pub fn can_update_to(self, next: Self) -> bool {
        matches!(self, Self::Smart | Self::Manual(_) | Self::Curve(_))
            && matches!(next, Self::Manual(_) | Self::Curve(_))
            && next.validate().is_ok()
    }
    pub const DEFAULT_CURVE: Curve = [[0, 0, 15, 35, 65, 100]; 2];
    pub fn validate(self) -> Result<(), String> {
        let ok = match self {
            Self::Monitor | Self::Smart | Self::Gaming => true,
            Self::Manual(v) => v.iter().all(|x| *x <= 100),
            Self::Curve(c) => c
                .iter()
                .all(|row| row[5] <= 100 && row.windows(2).all(|w| w[0] <= w[1])),
            Self::Profile(p) => matches!(p, 0xa0 | 0xa1 | 0xa3 | 0xa5),
        };
        if ok {
            Ok(())
        } else {
            Err("Choose an advertised profile or nondecreasing boost values from 0 to 100.".into())
        }
    }
}
pub fn interpolate(c: Curve, t: u32) -> [u32; 2] {
    let d = t.clamp(TEMPS[0], TEMPS[5]) - TEMPS[0];
    let i = (d / 10).min(4) as usize;
    let w = d % 10 + if d == 50 { 10 } else { 0 };
    c.map(|row| (row[i] * (10 - w) + row[i + 1] * w + 5) / 10)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounds() {
        assert_eq!(interpolate(Mode::DEFAULT_CURVE, 25), [0; 2]);
        assert_eq!(interpolate(Mode::DEFAULT_CURVE, 65), [25; 2]);
        assert_eq!(interpolate(Mode::DEFAULT_CURVE, 99), [100; 2]);
    }
    #[test]
    fn rejects_unsupported() {
        assert!(Mode::Profile(0xa4).validate().is_err());
        assert!(Mode::Manual([101, 0]).validate().is_err());
        assert!(Mode::Curve([[0, 40, 20, 30, 40, 50]; 2])
            .validate()
            .is_err());
    }
}
