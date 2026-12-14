use crate::{dell, Report};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use wmi::WMIConnection;

#[derive(Deserialize)]
#[serde(rename = "AWCCWmiMethodFunction")]
struct Awcc {
    #[serde(rename = "__Path")]
    path: String,
}
#[derive(Serialize)]
struct Input {
    arg2: u32,
}
#[derive(Deserialize)]
struct Output {
    argr: u32,
}
fn game_method(con: &WMIConnection, path: &str, arg2: u32) -> Result<u32, String> {
    con.exec_instance_method::<Awcc, Output>(path, "GameShiftStatus", Input { arg2 })
        .map(|v| v.argr)
        .map_err(|e| e.to_string())
}
fn inventory(r: &mut Report, identity_only: bool) -> wmi::WMIResult<()> {
    let con = WMIConnection::new()?;
    for (class, fields) in [
        ("Win32_ComputerSystem", "Model,TotalPhysicalMemory"),
        ("Win32_BIOS", "SMBIOSBIOSVersion"),
        (
            "Win32_Processor",
            "Name,NumberOfCores,NumberOfLogicalProcessors",
        ),
        ("Win32_VideoController", "Name,DriverVersion"),
        ("Win32_OperatingSystem", "Caption,BuildNumber"),
    ] {
        if identity_only && !matches!(class, "Win32_ComputerSystem" | "Win32_BIOS") {
            continue;
        }
        let query = format!("SELECT {fields} FROM {class}");
        match con.raw_query::<BTreeMap<String, wmi::Variant>>(query) {
            Ok(rows) if !rows.is_empty() => {
                for row in rows {
                    for (key, value) in row {
                        if fields.split(',').any(|f| f == key) {
                            r.add(
                                "detect",
                                class,
                                &key,
                                serde_json::to_value(value).unwrap_or_default(),
                                if key == "TotalPhysicalMemory" {
                                    "bytes"
                                } else {
                                    ""
                                },
                            )
                        }
                    }
                }
            }
            Ok(_) => r.issues.push(format!("{class}: unavailable")),
            Err(e) => r.issues.push(format!("{class}: {e}")),
        }
    }
    Ok(())
}
fn thermal(r: &mut Report) -> wmi::WMIResult<()> {
    let con = WMIConnection::with_namespace_path(r"ROOT\WMI")?;
    let devices: Vec<Awcc> = con.query()?;
    let [device] = devices.as_slice() else {
        r.issues.push(format!(
            "Expected one Dell interface, found {}",
            devices.len()
        ));
        return Ok(());
    };
    let start = std::time::Instant::now();
    let mut calls = 0;
    dell::collect(r, |arg2| {
        calls += 1;
        con.exec_instance_method::<Awcc, Output>(
            &device.path,
            "Thermal_Information",
            Input { arg2 },
        )
        .map(|o| o.argr)
        .map_err(|e| e.to_string())
    });
    if r.wants("profiles") {
        if let Ok(v @ 0..=1) = game_method(&con, &device.path, 2) {
            r.add("profiles", "Dell WMI", "Game Shift", v == 1, "");
        }
    }
    if r.command == "diagnose" {
        r.add("diagnostics", "Dell WMI", "Read calls", calls, "");
        r.add(
            "diagnostics",
            "Dell WMI",
            "Total read time",
            start.elapsed().as_secs_f64() * 1000.0,
            "ms",
        );
    }
    Ok(())
}
pub fn collect(r: &mut Report) {
    if r.wants("detect") {
        if let Err(e) = inventory(r, false) {
            r.issues.push(format!("Windows inventory: {e}"))
        }
    }
    if let Err(e) = thermal(r) {
        r.issues.push(format!(
            "Dell WMI: {e}. If access is denied, use an Administrator terminal for Dell readings."
        ))
    }
}
struct FanDevice {
    con: WMIConnection,
    device: Awcc,
}
impl FanDevice {
    fn read(&self, op: u8, id: u8) -> Result<u32, String> {
        let arg2 = u32::from_le_bytes([op, id, 0, 0]);
        let value = self
            .con
            .exec_instance_method::<Awcc, Output>(
                &self.device.path,
                "Thermal_Information",
                Input { arg2 },
            )
            .map_err(|e| e.to_string())?
            .argr;
        if value >= 0xfffffffe {
            Err(format!("Read {arg2:#x} failed"))
        } else {
            Ok(value)
        }
    }
}
impl crate::device::Device for FanDevice {
    fn settle(
        &mut self,
        expected: crate::device::Expected,
    ) -> Result<crate::device::State, String> {
        // Read only the affected registers on early probes. Never retry a write here.
        for delay in [45, 155, 200, 600] {
            std::thread::sleep(std::time::Duration::from_millis(delay));
            if delay == 600 {
                break;
            }
            let matches = match expected {
                crate::device::Expected::Profile(code) => self.read(11, 0) == Ok(code),
                crate::device::Expected::Boost([a, b]) => {
                    self.read(12, 50) == Ok(a) && self.read(12, 51) == Ok(b)
                }
            };
            if matches {
                break;
            }
        }
        self.sample()
    }
    fn profile(&mut self, code: u32) -> Result<(), String> {
        if !matches!(code, 0xa0 | 0xa1 | 0xa3 | 0xa5 | 0xab) {
            return Err("Profile not advertised".into());
        }
        let arg2 = u32::from_le_bytes([1, code as u8, 0, 0]);
        let result = self
            .con
            .exec_instance_method::<Awcc, Output>(
                &self.device.path,
                "Thermal_Control",
                Input { arg2 },
            )
            .map_err(|e| e.to_string())?
            .argr;
        if result >= 0xfffffffe {
            Err(format!("Profile rejected ({result:#x})"))
        } else {
            Ok(())
        }
    }
    fn sample(&mut self) -> Result<crate::device::State, String> {
        Ok(crate::device::State {
            rpm: [self.read(5, 50)?, self.read(5, 51)?],
            boost: [self.read(12, 50)?, self.read(12, 51)?],
            temp: [self.read(4, 1)?, self.read(4, 6)?],
            profile: self.read(11, 0)?,
        })
    }
    fn boost(&mut self, id: u8, raw: u32) -> Result<(), String> {
        if !matches!(id, 50 | 51) || raw > 100 {
            return Err("Invalid fan request".into());
        }
        let arg2 = u32::from_le_bytes([2, id, raw as u8, 0]);
        let result = self
            .con
            .exec_instance_method::<Awcc, Output>(
                &self.device.path,
                "Thermal_Control",
                Input { arg2 },
            )
            .map_err(|e| e.to_string())?
            .argr;
        if result >= 0xfffffffe {
            Err(format!("Boost rejected: {result:#x}"))
        } else {
            Ok(())
        }
    }
}
pub fn checked_device(
    r: &mut Report,
) -> Result<impl crate::game::Hardware, Box<dyn std::error::Error>> {
    inventory(r, true)?;
    if !r.issues.is_empty()
        || !r
            .readings
            .iter()
            .any(|s| s.name == "Model" && s.value == "Dell G15 5520")
        || !r
            .readings
            .iter()
            .any(|s| s.name == "SMBIOSBIOSVersion" && s.value == "1.43.0")
    {
        return Err("Model or BIOS mismatch".into());
    }
    let sys = WMIConnection::new()?;
    let processes:Vec<BTreeMap<String,wmi::Variant>>=sys.raw_query("SELECT Name FROM Win32_Process WHERE Name='DellG15FanControl.exe' OR Name LIKE 'AWCC%' OR Name='g15ctl.exe'")?;
    if processes.len() != 1 {
        return Err("Close competing controllers and retry".into());
    }
    let con = WMIConnection::with_namespace_path(r"ROOT\WMI")?;
    let mut list: Vec<Awcc> = con.query()?;
    if list.len() != 1 {
        return Err("Expected one AWCC interface".into());
    }
    let d = FanDevice {
        con,
        device: list.remove(0),
    };
    if d.read(2, 0)? != 0x04000202 {
        return Err("Unexpected resource counts".into());
    }
    for (i, id) in [50, 51, 1, 6, 160, 161, 165, 163].into_iter().enumerate() {
        if d.read(3, i as u8)? & 255 != id {
            return Err("Resource ID mismatch".into());
        }
    }
    Ok(d)
}
impl crate::game::Hardware for FanDevice {
    fn game(&self) -> Result<bool, String> {
        match game_method(&self.con, &self.device.path, 2)? {
            0 => Ok(false),
            1 => Ok(true),
            v => Err(format!("Unknown Game Shift state {v:#x}")),
        }
    }
    fn toggle(&self) -> Result<(), String> {
        let v = game_method(&self.con, &self.device.path, 1)?;
        if v >= 0xfffffffe {
            Err(format!("Game Shift rejected {v:#x}"))
        } else {
            Ok(())
        }
    }
    fn on_ac(&self) -> bool {
        use windows_sys::Win32::System::Power::*;
        unsafe {
            let mut s: SYSTEM_POWER_STATUS = std::mem::zeroed();
            GetSystemPowerStatus(&mut s) != 0 && s.ACLineStatus == 1
        }
    }
}
