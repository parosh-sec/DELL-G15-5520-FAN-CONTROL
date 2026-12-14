//! Dedicated F17 and native Explorer menu. Receive both sent and posted shell events.
use super::{Action, Event};
use eframe::egui::{Context, ViewportCommand};
use std::{
    ptr::null_mut,
    sync::{
        atomic::{AtomicPtr, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use windows_sys::w;
use windows_sys::Win32::{
    Foundation::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};
static MAIN: AtomicPtr<std::ffi::c_void> = AtomicPtr::new(null_mut());
const CALLBACK: u32 = WM_APP + 42;
const ACT: u32 = WM_APP + 43;
const OPEN: usize = 1;
const GAME: usize = 2;
const EXIT: usize = 3;
const MENU: usize = 4;
pub fn attach(cc: &eframe::CreationContext<'_>) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    if let Ok(handle) = cc.window_handle() {
        if let RawWindowHandle::Win32(w) = handle.as_raw() {
            MAIN.store(w.hwnd.get() as HWND, Ordering::Release);
        }
    }
}
// Windows can suppress normal redraws for a hidden HWND. eframe 0.31
// otherwise polls waiting for a paint that never arrives. Deliver a single
// paint on each sample so update drains events and the loop returns to Wait.
pub fn background() -> bool {
    let h = MAIN.load(Ordering::Acquire);
    !h.is_null() && unsafe { IsWindowVisible(h) == 0 || IsIconic(h) != 0 }
}
pub fn wake(ctx: &Context) {
    if background() {
        let h = MAIN.load(Ordering::Acquire);
        if unsafe { PostMessageW(h, WM_PAINT, 0, 0) } != 0 {
            return;
        }
    }
    ctx.request_repaint();
}
pub fn hide_window() {
    let h = MAIN.load(Ordering::Acquire);
    if !h.is_null() {
        unsafe {
            ShowWindowAsync(h, SW_HIDE);
            PostMessageW(h, WM_PAINT, 0, 0);
        }
    }
}
fn restore(ctx: &Context) {
    let h = MAIN.load(Ordering::Acquire);
    if !h.is_null() {
        unsafe {
            ShowWindowAsync(
                h,
                if IsIconic(h) != 0 {
                    SW_RESTORE
                } else {
                    SW_SHOW
                },
            );
            SetForegroundWindow(h);
        }
    }
    for cmd in [
        ViewportCommand::Visible(true),
        ViewportCommand::Minimized(false),
        ViewportCommand::Focus,
    ] {
        ctx.send_viewport_cmd(cmd);
    }
    ctx.request_repaint();
}
fn event_action(code: u32) -> usize {
    match code & 0xffff {
        WM_LBUTTONUP | WM_LBUTTONDBLCLK | NIN_SELECT | 1025 => OPEN,
        WM_RBUTTONUP | WM_CONTEXTMENU => MENU,
        _ => 0,
    }
}
unsafe extern "system" fn proc(h: HWND, msg: u32, w: usize, l: isize) -> isize {
    if msg == CALLBACK {
        let action = event_action(l as u32);
        if action != 0 {
            PostMessageW(h, ACT, action, 0);
        }
        return 0;
    }
    DefWindowProcW(h, msg, w, l)
}
unsafe fn popup(h: HWND) -> usize {
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return OPEN;
    }
    AppendMenuW(menu, MF_STRING, OPEN, w!("Open G15 Play"));
    AppendMenuW(menu, MF_STRING, GAME, w!("Toggle Game Shift"));
    AppendMenuW(menu, MF_SEPARATOR, 0, null_mut());
    AppendMenuW(menu, MF_STRING, EXIT, w!("Exit G15 Play"));
    let mut point = POINT { x: 0, y: 0 };
    GetCursorPos(&mut point);
    SetForegroundWindow(h);
    let choice = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
        point.x,
        point.y,
        0,
        h,
        null_mut(),
    );
    PostMessageW(h, WM_NULL, 0, 0);
    DestroyMenu(menu);
    choice as usize
}
fn wide(buf: &mut [u16], text: &str) {
    buf.fill(0);
    let n = buf.len() - 1;
    for (dest, src) in buf.iter_mut().take(n).zip(text.encode_utf16()) {
        *dest = src
    }
}
unsafe fn install(ni: &mut NOTIFYICONDATAW) -> bool {
    ni.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
    wide(
        &mut ni.szTip,
        "G15 Play • Click to open • Right-click for controls",
    );
    if ni.hWnd.is_null() || ni.hIcon.is_null() || Shell_NotifyIconW(NIM_ADD, ni) == 0 {
        return false;
    }
    ni.Anonymous.uVersion = NOTIFYICON_VERSION_4;
    Shell_NotifyIconW(NIM_SETVERSION, ni);
    true
}
pub fn listen(
    tx: mpsc::Sender<Action>,
    events: mpsc::Sender<Event>,
    notices: mpsc::Receiver<String>,
    ctx: Context,
) {
    unsafe {
        let instance = GetModuleHandleW(null_mut());
        let class = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance,
            lpszClassName: w!("G15Play.Tray.5520"),
            ..std::mem::zeroed()
        };
        RegisterClassW(&class);
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class.lpszClassName,
            w!("G15 Play tray"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            null_mut(),
        );
        let restart = RegisterWindowMessageW(w!("TaskbarCreated"));
        let mut ni: NOTIFYICONDATAW = std::mem::zeroed();
        ni.cbSize = std::mem::size_of_val(&ni) as u32;
        ni.hWnd = h;
        ni.uID = 5520;
        ni.uCallbackMessage = CALLBACK;
        ni.hIcon = LoadImageW(
            instance,
            std::ptr::without_provenance::<u16>(1),
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            LR_SHARED,
        );
        let mut tray = install(&mut ni);
        let bound = RegisterHotKey(null_mut(), 1, MOD_NOREPEAT, VK_F17 as u32) != 0;
        let status = |tray: bool| {
            let _ = events.send(Event::Key(
                bound,
                tray && !MAIN.load(Ordering::Acquire).is_null(),
            ));
            wake(&ctx);
        };
        status(tray);
        let mut last = None::<Instant>;
        let mut menu_closed = None::<Instant>;
        let mut checked = Instant::now();
        loop {
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == restart && restart != 0 {
                    tray = false;
                    checked = Instant::now() - Duration::from_secs(6);
                } else if msg.message == ACT && msg.hwnd == h
                    || msg.message == WM_HOTKEY && msg.wParam == 1
                {
                    let mut action = if msg.message == WM_HOTKEY {
                        GAME
                    } else {
                        msg.wParam
                    };
                    if action == MENU {
                        if menu_closed.is_some_and(|t| t.elapsed() < Duration::from_millis(200)) {
                            continue;
                        }
                        action = popup(h);
                        menu_closed = Some(Instant::now());
                    }
                    match action {
                        OPEN => restore(&ctx),
                        EXIT => {
                            restore(&ctx);
                            ctx.send_viewport_cmd(ViewportCommand::Close);
                            wake(&ctx);
                        }
                        GAME if last.is_none_or(|t| t.elapsed() > Duration::from_millis(1400)) => {
                            last = Some(Instant::now());
                            let _ = tx.send(Action::Toggle);
                            wake(&ctx);
                        }
                        _ => {}
                    }
                } else {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            if checked.elapsed() > Duration::from_secs(5) {
                checked = Instant::now();
                ni.uFlags = NIF_TIP | NIF_SHOWTIP;
                if !tray || Shell_NotifyIconW(NIM_MODIFY, &ni) == 0 {
                    tray = install(&mut ni);
                    status(tray);
                    if !tray
                        && !MAIN.load(Ordering::Acquire).is_null()
                        && IsWindowVisible(MAIN.load(Ordering::Acquire)) == 0
                    {
                        restore(&ctx);
                    }
                }
            }
            match notices.recv_timeout(Duration::from_millis(25)) {
                Ok(s) => {
                    ni.uFlags = NIF_INFO | NIF_TIP | NIF_SHOWTIP;
                    wide(&mut ni.szInfoTitle, "G15 Play");
                    wide(&mut ni.szTip, &format!("G15 Play • {s}"));
                    wide(&mut ni.szInfo, &s);
                    ni.dwInfoFlags = NIIF_INFO;
                    if tray {
                        Shell_NotifyIconW(NIM_MODIFY, &ni);
                    }
                    wake(&ctx);
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                _ => {}
            }
        }
        if bound {
            UnregisterHotKey(null_mut(), 1);
        }
        if tray {
            Shell_NotifyIconW(NIM_DELETE, &ni);
        }
        if !h.is_null() {
            DestroyWindow(h);
        }
        UnregisterClassW(class.lpszClassName, instance);
    }
}
fn existing_tray() -> HWND {
    unsafe { FindWindowW(w!("G15Play.Tray.5520"), w!("G15 Play tray")) }
}
pub fn running() -> bool {
    !existing_tray().is_null()
}
pub fn open_existing() {
    let h = existing_tray();
    if !h.is_null() {
        unsafe {
            PostMessageW(h, ACT, OPEN, 0);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explorer_events() {
        for code in [WM_LBUTTONUP, NIN_SELECT, 1025] {
            assert_eq!(event_action((5520 << 16) | code), OPEN);
        }
        for code in [WM_RBUTTONUP, WM_CONTEXTMENU] {
            assert_eq!(event_action(code), MENU);
        }
        assert_eq!(event_action(WM_MOUSEMOVE), 0);
    }
}
