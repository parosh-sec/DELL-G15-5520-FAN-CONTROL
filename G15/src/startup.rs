use std::{
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};
fn folder() -> Result<PathBuf, String> {
    std::env::var_os("APPDATA")
        .map(|d| PathBuf::from(d).join(r"Microsoft\Windows\Start Menu\Programs\Startup"))
        .ok_or_else(|| "Startup folder unavailable".into())
}
fn shortcut(folder: &Path) -> PathBuf {
    folder.join("G15 Play - background.lnk")
}
pub fn enabled() -> bool {
    folder().is_ok_and(|p| shortcut(&p).is_file())
}
pub fn change(enable: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    set(
        &folder()?,
        exe.parent().ok_or("Application folder unavailable")?,
        enable,
    )
}
fn set(folder: &Path, dir: &Path, enable: bool) -> Result<(), String> {
    let path = shortcut(folder);
    if !enable && !path.exists() {
        return Ok(());
    }
    if enable && !dir.join("Start G15 Play.cmd").is_file() {
        return Err("Keep the G15 launcher beside the application".into());
    }
    let shell = PathBuf::from(std::env::var_os("SystemRoot").ok_or("Windows missing")?)
        .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let result=Command::new(shell).creation_flags(0x08000000)
 .env("G15_LINK",&path).env("G15_DIR",dir).env("G15_ENABLE",if enable{"yes"}else{"no"})
 .args(["-NoProfile","-NonInteractive","-Command",r#"
 $ErrorActionPreference='Stop'
 $shell=New-Object -ComObject WScript.Shell
 $link=$shell.CreateShortcut($env:G15_LINK)
 $description='G15 Play | Sign in to tray'
 if((Test-Path -LiteralPath $env:G15_LINK) -and $link.Description -ne $description){throw 'A different shortcut uses this name'}
 if($env:G15_ENABLE -eq 'yes'){
 $link.Description=$description
 $link.TargetPath=Join-Path $env:G15_DIR 'Start G15 Play.cmd'
 $link.Arguments='--minimized'
 $link.IconLocation=(Join-Path $env:G15_DIR 'g15-play.exe')+',0'
 $link.WorkingDirectory=$env:G15_DIR
 $link.WindowStyle=7
 $link.Save()
 $check=$shell.CreateShortcut($env:G15_LINK)
 if($check.Arguments -ne '--minimized' -or $check.TargetPath -ne $link.TargetPath){throw 'Shortcut check failed'}
 }else{Remove-Item -LiteralPath $env:G15_LINK}
 "#]).output().map_err(|e|e.to_string())?;
    if result.status.success() && path.is_file() == enable {
        Ok(())
    } else {
        Err(format!(
            "Could not update sign-in shortcut. {}",
            String::from_utf8_lossy(&result.stderr)
        ))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shortcut_roundtrip_in_scratch_folder() {
        let dir = std::env::temp_dir().join(format!("G15 startup test {}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let launcher = dir.join("Start G15 Play.cmd");
        std::fs::write(&launcher, "@echo off").unwrap();
        set(&dir, &dir, true).unwrap();
        assert!(shortcut(&dir).is_file());
        set(&dir, &dir, false).unwrap();
        assert!(!shortcut(&dir).exists());
        std::fs::remove_file(launcher).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}
