use crate::{temperature, Report};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn read(path: &Path) -> Option<String> {
    fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}
fn entries(dir: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect();
    paths.sort();
    paths
}
pub fn collect(r: &mut Report, sys: &Path) {
    if r.wants("detect") {
        for field in ["product_name", "bios_version"] {
            if let Some(v) = read(&sys.join("class/dmi/id").join(field)) {
                r.add("detect", "DMI", field, v, "")
            }
        }
    }
    for dir in entries(&sys.join("class/hwmon")) {
        let Some(driver) = read(&dir.join("name")) else {
            continue;
        };
        let source = format!("{driver}/{}", dir.file_name().unwrap().to_string_lossy());
        if r.wants("detect") {
            r.add("detect", "hwmon", "Provider", source.as_str(), "")
        }
        for path in entries(&dir) {
            let name = path.file_name().unwrap().to_string_lossy();
            let Some((channel, prop)) = name.split_once('_') else {
                continue;
            };
            let group = match (channel, prop) {
                (c, "input") if c.starts_with("temp") => "sensors",
                (c, "input" | "max" | "boost") if c.starts_with("fan") => "fans",
                _ => continue,
            };
            if !r.wants(group) {
                continue;
            }
            let label =
                read(&dir.join(format!("{channel}_label"))).unwrap_or_else(|| channel.into());
            let Some(v) = read(&path).and_then(|s| s.parse::<i32>().ok()) else {
                r.issues.push(format!("{source} {name}: unreadable"));
                continue;
            };
            let src = format!("{source}/{name}");
            match (group, prop) {
                ("sensors", _) => temperature(r, &src, &label, v as f64 / 1000.0),
                (_, "boost") if (0..=255).contains(&v) => {
                    r.add(group, &src, &format!("{label} boost"), v, "raw")
                }
                (_, "max") if v > 0 => r.add(group, &src, &format!("{label} maximum"), v, "RPM"),
                (_, "input") if v >= 0 => r.add(group, &src, &label, v, "RPM"),
                _ => r.issues.push(format!("{src}: invalid {v}")),
            }
        }
    }
    if r.wants("profiles") {
        let acpi = sys.join("firmware/acpi");
        if read(&acpi.join("platform_profile")).is_some() {
            profile(
                r,
                "ACPI",
                &acpi.join("platform_profile"),
                &acpi.join("platform_profile_choices"),
            );
            return;
        }
        let mut found = false;
        for dir in entries(&sys.join("class/platform-profile")) {
            let Some(name) = read(&dir.join("name")) else {
                continue;
            };
            found = true;
            profile(r, &name, &dir.join("profile"), &dir.join("choices"))
        }
        if !found {
            let acpi = sys.join("firmware/acpi");
            profile(
                r,
                "ACPI",
                &acpi.join("platform_profile"),
                &acpi.join("platform_profile_choices"),
            )
        }
    }
}
fn profile(r: &mut Report, source: &str, current: &Path, options: &Path) {
    if let Some(v) = read(current) {
        r.add("profiles", source, "Active profile", v, "")
    } else {
        r.issues
            .push(format!("{source}: active profile unavailable"))
    }
    if let Some(v) = read(options) {
        r.add("profiles", source, "Available profiles", v, "")
    }
}
/// Use only the generic kernel profile interface. Never write hwmon fan registers.
pub fn select(sys: &Path, requested: &str) -> Result<(), String> {
    use std::io::Write;
    if read(&sys.join("class/dmi/id/product_name")).as_deref() != Some("Dell G15 5520") {
        return Err("Profile changes require a Dell G15 5520".into());
    }
    let acpi = sys.join("firmware/acpi");
    let choices =
        read(&acpi.join("platform_profile_choices")).ok_or("No kernel profile choices")?;
    if !matches!(
        requested,
        "low-power" | "quiet" | "balanced" | "balanced-performance" | "performance"
    ) || !choices.split_whitespace().any(|p| p == requested)
    {
        return Err("Profile not advertised by the kernel".into());
    }
    let path = acpi.join("platform_profile");
    let current = read(&path).ok_or("No active kernel profile")?;
    if current == requested {
        return Ok(());
    }
    let mut output = fs::OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(&path)
        .map_err(|_| "Profile is read-only. Use the system power settings.")?;
    writeln!(output, "{requested}").map_err(|e| e.to_string())?;
    drop(output);
    if read(&path).as_deref() != Some(requested) {
        return Err("Kernel did not confirm the profile".into());
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sysfs_snapshot() {
        let root = std::env::temp_dir().join(format!(
            "g15-test-{}-{}",
            std::process::id(),
            Report::new("test").unix_ms
        ));
        fs::create_dir(&root).unwrap();
        let hw = root.join("class/hwmon/hwmon7");
        fs::create_dir_all(&hw).unwrap();
        for (key, v) in [
            ("name", "alienware_wmi"),
            ("temp1_input", "48500"),
            ("temp1_label", "CPU"),
            ("temp2_input", "error"),
            ("fan1_input", "0"),
            ("fan1_boost", "255"),
        ] {
            fs::write(hw.join(key), v).unwrap()
        }
        let acpi = root.join("firmware/acpi");
        fs::create_dir_all(&acpi).unwrap();
        fs::write(acpi.join("platform_profile"), "quiet").unwrap();
        fs::write(acpi.join("platform_profile_choices"), "balanced quiet").unwrap();
        assert!(select(&root, "balanced").is_err());
        fs::create_dir_all(root.join("class/dmi/id")).unwrap();
        fs::write(root.join("class/dmi/id/product_name"), "Dell G15 5520").unwrap();
        assert!(select(&root, "performance").is_err());
        select(&root, "balanced").unwrap();
        select(&root, "quiet").unwrap();
        let mut r = Report::new("diagnose");
        collect(&mut r, &root);
        r.validate();
        fs::remove_dir_all(root).unwrap();
        assert_eq!(r.issues.len(), 1);
        for (key, v) in [
            ("CPU", serde_json::json!(48.5)),
            ("fan1", 0.into()),
            ("fan1 boost", 255.into()),
            ("Active profile", "quiet".into()),
        ] {
            assert!(r.readings.iter().any(|s| s.name == key && s.value == v));
        }
    }
    #[test]
    fn missing_interfaces_are_partial() {
        let mut r = Report::new("status");
        collect(&mut r, Path::new("nonexistent-g15-test"));
        r.validate();
        assert!(r.readings.is_empty());
        assert!(r.issues.iter().any(|e| e.contains("fans")))
    }
}
