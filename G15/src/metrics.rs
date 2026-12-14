use std::sync::mpsc;
#[derive(Default, Clone)]
pub struct Metrics {
    pub cpu: String,
    pub gpu: String,
    pub model: String,
    pub bios: String,
    pub ram: String,
    pub load: String,
    pub power: String,
    pub cores: Vec<(String, u32, u32)>,
    pub sensors: Vec<(String, String, String)>,
    pub error: String,
}
#[cfg(any(windows, test))]
#[derive(Clone, Copy)]
struct Ticks {
    time: u64,
    user: u64,
    kernel: u64,
}
#[cfg(any(windows, test))]
impl Ticks {
    fn load_since(self, prev: Self) -> Option<f64> {
        let span = self.time.checked_sub(prev.time)?;
        if span == 0 {
            return None;
        }
        let busy = self
            .user
            .checked_sub(prev.user)?
            .checked_add(self.kernel.checked_sub(prev.kernel)?)?;
        Some((100.0 * busy as f64 / span as f64).min(100.))
    }
}
#[cfg(windows)]
pub fn watch(tx: mpsc::Sender<Metrics>) {
    use std::collections::BTreeMap;
    let con = match wmi::WMIConnection::new() {
        Ok(c) => c,
        Err(e) => {
            let _ = tx.send(Metrics {
                error: e.to_string(),
                ..Default::default()
            });
            return;
        }
    };
    let rows = |query: &str| -> Vec<serde_json::Value> {
        con.raw_query::<BTreeMap<String, wmi::Variant>>(query)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|v| serde_json::to_value(v).ok())
            .collect()
    };
    let mut previous = BTreeMap::new();
    let mut m = Metrics::default();
    for v in rows("SELECT Model,TotalPhysicalMemory FROM Win32_ComputerSystem") {
        m.model = v["Model"].as_str().unwrap_or_default().into();
        if let Some(n) = v["TotalPhysicalMemory"].as_u64() {
            m.ram = format!("{:.1} GiB usable", n as f64 / 1073741824.)
        }
    }
    for v in rows("SELECT SMBIOSBIOSVersion FROM Win32_BIOS") {
        m.bios = v["SMBIOSBIOSVersion"].as_str().unwrap_or_default().into()
    }
    for v in rows("SELECT Name,NumberOfCores,NumberOfLogicalProcessors FROM Win32_Processor") {
        m.cpu = format!(
            "{}   /   {} cores, {} threads",
            v["Name"].as_str().unwrap_or_default(),
            v["NumberOfCores"],
            v["NumberOfLogicalProcessors"]
        )
    }
    m.gpu = rows("SELECT Name FROM Win32_VideoController")
        .iter()
        .filter_map(|v| v["Name"].as_str())
        .collect::<Vec<_>>()
        .join("   /   ");
    let lhm = wmi::WMIConnection::with_namespace_path(r"ROOT\LibreHardwareMonitor").ok();
    #[link(name = "kernel32")]
    extern "system" {
        fn GetSystemPowerStatus(status: *mut u8) -> i32;
    }
    loop {
        m.power.clear();
        let mut status = [0u32; 3];
        // SYSTEM_POWER_STATUS is 12 bytes, starting with ACLineStatus, BatteryFlag and BatteryLifePercent.
        if unsafe { GetSystemPowerStatus(status.as_mut_ptr().cast()) } != 0 {
            let bytes = status[0].to_le_bytes();
            m.power = match bytes[0] {
                1 => "AC connected",
                0 => "On battery",
                _ => "AC unknown",
            }
            .into();
            if bytes[2] <= 100 {
                m.power += &format!("   /   {}% battery", bytes[2])
            }
        }
        m.cores.clear();
        m.load.clear();
        m.sensors.clear();
        // Use one interval for both the thread cards and the overall percentage.
        let mut current = BTreeMap::new();
        let mut total = 0.0;
        for v in rows("SELECT Name,PercentUserTime,PercentPrivilegedTime,Timestamp_Sys100NS,ProcessorFrequency FROM Win32_PerfRawData_Counters_ProcessorInformation"){
            let Some(name)=v["Name"].as_str() else{continue};
            if name.contains("_Total"){continue}
            let counter=|key:&str|v[key].as_u64().or_else(||v[key].as_str()?.parse().ok());
            let (Some(time),Some(user),Some(kernel))=(counter("Timestamp_Sys100NS"),counter("PercentUserTime"),counter("PercentPrivilegedTime")) else{continue};
            let now=Ticks{time,user,kernel};
            current.insert(name.to_owned(),now);
            let Some(load)=previous.get(name).and_then(|old|now.load_since(*old)) else{continue};
            total+=load;
            m.cores.push((name.into(),load.round() as u32,counter("ProcessorFrequency").unwrap_or_default() as u32));
        }
        if !current.is_empty() && current.len() == m.cores.len() {
            m.load = format!("{:.0}%", total / m.cores.len() as f64);
        }
        previous = current;
        m.cores.sort_by_key(|(n, _, _)| {
            n.split(',')
                .next_back()
                .unwrap_or("")
                .parse::<u32>()
                .unwrap_or_default()
        });
        if let Some(c) = &lhm {
            for row in c.raw_query::<BTreeMap<String,wmi::Variant>>("SELECT Name,Identifier,Value,SensorType FROM Sensor WHERE SensorType='Temperature' OR SensorType='Power'").unwrap_or_default(){
 if let Ok(v)=serde_json::to_value(row){
 if let Some(n)=v["Value"].as_f64(){m.sensors.push((v["Name"].as_str().unwrap_or("").to_string(),v["Identifier"].as_str().unwrap_or("").to_string(),format!("{n:.1} {}",if v["SensorType"]=="Temperature"{"°C"}else{"W"})))}
 }
 }
        }
        if tx.send(m.clone()).is_err() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(3));
    }
}
#[cfg(any(not(windows), test))]
fn cpu_times(line: &str) -> Option<(u64, u64)> {
    let fields = line
        .split_whitespace()
        .skip(1)
        .take(8)
        .map(str::parse::<u64>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    if fields.len() < 5 {
        return None;
    }
    Some((fields.iter().sum(), fields[3] + fields[4]))
}
#[cfg(not(windows))]
pub fn watch(tx: mpsc::Sender<Metrics>) {
    use std::{collections::BTreeMap, fs};
    let read = |p: &str| fs::read_to_string(p).unwrap_or_default().trim().to_owned();
    let cpuinfo = read("/proc/cpuinfo");
    let mut m = Metrics {
        model: read("/sys/class/dmi/id/product_name"),
        bios: read("/sys/class/dmi/id/bios_version"),
        cpu: cpuinfo
            .lines()
            .find(|s| s.starts_with("model name"))
            .and_then(|s| s.split_once(':'))
            .map(|(_, v)| v.trim().to_owned())
            .unwrap_or_default(),
        ram: read("/proc/meminfo")
            .lines()
            .find(|s| s.starts_with("MemTotal:"))
            .and_then(|s| s.split_whitespace().nth(1)?.parse::<f64>().ok())
            .map(|kb| format!("{:.1} GiB usable", kb / 1048576.))
            .unwrap_or_default(),
        ..Default::default()
    };
    let mut prev = BTreeMap::<String, (u64, u64)>::new();
    loop {
        m.cores.clear();
        m.load.clear();
        let mut current = BTreeMap::new();
        for line in read("/proc/stat")
            .lines()
            .take_while(|l| l.starts_with("cpu"))
        {
            let Some((total, idle)) = cpu_times(line) else {
                continue;
            };
            let id = line.split_whitespace().next().unwrap();
            current.insert(id.to_owned(), (total, idle));
            let Some(&(t, i)) = prev.get(id) else {
                continue;
            };
            if total <= t || idle < i {
                continue;
            }
            let span = total - t;
            let load = (100. * span.saturating_sub(idle - i) as f64 / span as f64).round() as u32;
            if id == "cpu" {
                m.load = format!("{load}%")
            } else {
                let khz = read(&format!(
                    "/sys/devices/system/cpu/{id}/cpufreq/scaling_cur_freq"
                ))
                .parse::<u32>()
                .unwrap_or_default();
                m.cores.push((id.into(), load, khz / 1000));
            }
        }
        prev = current;
        if tx.send(m.clone()).is_err() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(3));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn proc_stat_excludes_guest_time() {
        assert_eq!(
            cpu_times("cpu0 10 20 30 40 50 60 70 80 90 100"),
            Some((360, 90))
        );
    }
    #[test]
    fn load_uses_matching_intervals_and_rejects_resets() {
        let a = Ticks {
            user: 21,
            kernel: 5,
            time: 100,
        };
        let b = Ticks {
            user: 51,
            kernel: 15,
            time: 300,
        };
        assert_eq!(b.load_since(a), Some(20.));
        assert_eq!(a.load_since(b), None);
        assert_eq!(a.load_since(a), None);
    }
}
