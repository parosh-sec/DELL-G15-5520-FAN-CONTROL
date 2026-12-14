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
    if enable && !dir.join("g15-play.exe").is_file() {
        return Err("G15 Play executable is missing".into());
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
 $link.TargetPath=Join-Path $env:G15_DIR 'g15-play.exe'
 $link.Arguments='--minimized'
 $link.IconLocation=(Join-Path $env:G15_DIR 'g15-play.exe')+',0'
 $link.WorkingDirectory=$env:G15_DIR
 $link.WindowStyle=1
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
use std::{
    os::windows::ffi::OsStrExt,
    ptr::{null, null_mut},
};
use windows_sys::{
    w,
    Win32::{
        Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE},
        System::Threading::CreateMutexW,
        UI::{
            Shell::{IsUserAnAdmin, ShellExecuteW},
            WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK, SW_SHOWNORMAL},
        },
    },
};

pub struct Instance(HANDLE);
impl Drop for Instance {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

fn alert(message: &str) {
    let text: Vec<u16> = message.encode_utf16().chain([0]).collect();
    unsafe {
        MessageBoxW(
            null_mut(),
            text.as_ptr(),
            w!("G15 Play"),
            MB_OK | MB_ICONERROR,
        );
    }
}

pub fn launch() -> Option<Instance> {
    let tray = std::env::args_os().any(|arg| arg == "--minimized");
    if unsafe { IsUserAnAdmin() } == 0 {
        if std::env::args_os().any(|a| a == "--elevated") {
            alert("Windows did not grant access to Dell sensors.");
            return None;
        }
        let Ok(path) = std::env::current_exe() else {
            alert("Windows could not locate G15 Play.");
            return None;
        };
        let exe: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        // Forward only supported flags. Never elevate a path supplied by a caller.
        let args = if tray {
            w!("--elevated --minimized")
        } else {
            w!("--elevated")
        };
        let result = unsafe {
            ShellExecuteW(
                null_mut(),
                w!("runas"),
                exe.as_ptr(),
                args,
                null(),
                SW_SHOWNORMAL,
            )
        };
        if result as isize <= 32 && unsafe { GetLastError() } != 1223 {
            alert("Cannot open G15 Play. Dell sensor access requires administrator approval.");
        }
        return None;
    }
    let handle = unsafe { CreateMutexW(null(), 0, w!("Local\\G15Play.5520.Controller")) };
    let error = unsafe { GetLastError() };
    if handle.is_null() {
        alert("Cannot reserve the G15 controller. Check for another running copy.");
        return None;
    }
    let instance = Instance(handle);
    if error == ERROR_ALREADY_EXISTS || super::hotkey::running() {
        if !tray {
            super::hotkey::open_existing();
        }
        return None;
    }
    Some(instance)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shortcut_roundtrip_in_scratch_folder() {
        let dir = std::env::temp_dir().join(format!("G15 startup test {}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let launcher = dir.join("g15-play.exe");
        std::fs::write(&launcher, []).unwrap();
        set(&dir, &dir, true).unwrap();
        assert!(shortcut(&dir).is_file());
        set(&dir, &dir, false).unwrap();
        assert!(!shortcut(&dir).exists());
        std::fs::remove_file(launcher).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}
