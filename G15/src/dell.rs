use crate::{temperature, Report};
const SOURCE: &str = "Dell WMI";
pub fn collect(r: &mut Report, mut read: impl FnMut(u32) -> Result<u32, String>) {
    // Thermal_Information only. Firmware returns packed bytes in little-endian order.
    let mut query = |op: u8, id: u8| {
        let key = u32::from_le_bytes([op, id, 0, 0]);
        read(key).and_then(|v| {
            if v >= 0xffff_fffe {
                Err(format!("firmware error {v:#x}"))
            } else {
                Ok(v)
            }
        })
    };
    let [fans, temps, other, profiles] = match query(2, 0) {
        Ok(desc) => desc.to_le_bytes(),
        Err(e) => {
            r.issues.push(format!("Dell discovery: {e}"));
            return;
        }
    };
    if fans > 6 || temps > 16 || other > 16 || profiles > 16 || fans + temps == 0 {
        r.issues.push("Invalid Dell resource counts".into());
        return;
    }
    if r.wants("detect") {
        for (k, n) in [
            ("Fan count", fans),
            ("Sensor count", temps),
            ("Profile count", profiles),
        ] {
            r.add("detect", SOURCE, k, n, "")
        }
    }
    let mut ids = std::collections::HashSet::new();
    for (group, start, count) in [
        ("fans", 0, fans),
        ("sensors", fans, temps),
        ("profiles", fans + temps + other, profiles),
    ] {
        if !r.wants(group) && !r.wants("detect") {
            continue;
        }
        for i in start..start + count {
            let id = match query(3, i) {
                Ok(raw) => raw as u8,
                Err(e) => {
                    r.issues.push(format!("Resource {i}: {e}"));
                    continue;
                }
            };
            if !ids.insert((group, id)) {
                r.issues.push(format!("Duplicate {group} ID {id:#04x}"));
                continue;
            }
            let source = format!("Dell WMI {id:#04x}");
            if r.wants("detect") {
                r.add(
                    "detect",
                    SOURCE,
                    &format!("{group} ID {}", i - start + 1),
                    format!("{id:#04x}"),
                    "",
                )
            }
            if !r.wants(group) {
                continue;
            }
            match group {
                "fans" => {
                    for (op, name, unit, max) in [
                        (5, "Fan speed", "RPM", 15000),
                        (9, "Maximum", "RPM", 15000),
                        (12, "Boost", "raw", 255),
                    ] {
                        match query(op, id) {
                            Ok(v) if v <= max && (op != 9 || v > 0) => {
                                r.add(group, &source, name, v, unit)
                            }
                            Ok(v) => r.issues.push(format!("{source} {name}: invalid {v}")),
                            Err(e) => r.issues.push(format!("{source} {name}: {e}")),
                        }
                    }
                }
                "sensors" => match query(4, id) {
                    Ok(v) => temperature(
                        r,
                        &source,
                        match id {
                            1 => "CPU",
                            6 => "GPU",
                            _ => "Temperature",
                        },
                        v as f64,
                    ),
                    Err(e) => r.issues.push(format!("{source}: {e}")),
                },
                _ => r.add(group, SOURCE, "Available profile", format!("{id:#04x}"), ""),
            }
        }
    }
    if r.wants("profiles") {
        match query(11, 0) {
            Ok(v) => r.add(
                "profiles",
                SOURCE,
                "Active profile",
                format!("{v:#04x}"),
                "",
            ),
            Err(e) => r.issues.push(format!("Active profile: {e}")),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn g15_5520_bios_1_43_reports_only_advertised_profiles() {
        let mut r = Report::new("profiles");
        collect(&mut r, |key| {
            Ok(match key {
                2 => 0x04000202,
                0x403 | 11 => 0xa0,
                0x503 => 0xa1,
                0x603 => 0xa5,
                0x703 => 0xa3,
                _ => panic!("unexpected request {key:x}"),
            })
        });
        let codes: Vec<_> = r
            .readings
            .iter()
            .map(|v| v.value.as_str().unwrap())
            .collect();
        assert_eq!(codes, ["0xa0", "0xa1", "0xa5", "0xa3", "0xa0"]);
    }
    #[test]
    fn profile_ids_skip_unknown_resources_and_preserve_active_code() {
        let mut r = Report::new("profiles");
        collect(&mut r, |key| {
            Ok(match key {
                2 => 0x02010202,
                0x503 => 0xa0,
                0x603 => 0xa3,
                11 => 0xa3,
                _ => panic!("unexpected request {key:x}"),
            })
        });
        r.validate();
        assert!(r.issues.is_empty());
        assert_eq!(r.readings.len(), 3);
        assert_eq!(r.readings[2].value, "0xa3");
    }
    #[test]
    fn invalid_description_stops_queries() {
        for d in [0, 0xffffffff, 0xfffffffe, 0xff010202] {
            let mut r = Report::new("status");
            collect(&mut r, |key| {
                assert_eq!(key, 2);
                Ok(d)
            });
            assert!(r.readings.is_empty() && !r.issues.is_empty());
        }
    }
    #[test]
    fn no_guessed_ids_or_temperatures() {
        let mut r = Report::new("sensors");
        collect(&mut r, |k| match k {
            2 => Ok(0x302),
            0x203 => Ok(6),
            0x303 => Ok(1),
            0x403 => Err("denied".into()),
            0x604 => Ok(47),
            0x104 => Ok(0),
            _ => panic!("unexpected {k:x}"),
        });
        assert_eq!(r.readings.len(), 1);
        assert_eq!(r.readings[0].name, "GPU");
        assert_eq!(r.issues.len(), 2)
    }
    #[test]
    fn independent_fans_and_raw_boost() {
        let mut r = Report::new("fans");
        collect(&mut r, |k| {
            Ok(match k {
                2 => 2,
                3 => 0x32,
                0x103 => 0x33,
                0x3205 => 0,
                0x3305 => 0xffffffff,
                0x3209 | 0x3309 => 4100,
                0x320c | 0x330c => 255,
                _ => panic!(),
            })
        });
        assert_eq!(r.issues.len(), 1);
        assert_eq!(r.readings.len(), 5);
        assert_eq!(r.readings[0].value, 0);
        assert_eq!(r.readings[2].value, 255);
    }
}
