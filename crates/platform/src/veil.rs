//! The Start menu of Windows, made transparent while ours takes its place. Where the keyboard hook hears nothing, Windows opens
//! its own whatever we do, and it was seen for a quarter of a second before it could be closed. Its window is always there, only
//! put away, so it can be made transparent before it is needed. The search of Windows has another window and stays as it is.
use crate::util::process_path;
use crate::wins::pid;
use std::sync::mpsc::channel;
use std::sync::Mutex;
use std::time::Duration;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// What is wanted. Held while it is being done, so that the last wish wins.
static WANTED: Mutex<bool> = Mutex::new(false);

fn is_start(exe: &str) -> bool {
    exe.to_lowercase().ends_with("\\startmenuexperiencehost.exe")
}
pub(crate) fn is_theirs(h: HWND) -> bool {
    crate::wins::class(h) == "Windows.UI.Core.CoreWindow" && process_path(pid(h)).is_some_and(|p| is_start(&p))
}
fn windows() -> Vec<HWND> {
    let (mut out, mut last) = (vec![], None);
    while let Ok(h) = unsafe { FindWindowExW(None, last, w!("Windows.UI.Core.CoreWindow"), None) } {
        if is_theirs(h) {
            out.push(h);
        }
        last = Some(h);
    }
    out
}
fn apply(on: bool) {
    for h in windows() {
        unsafe {
            let ex = GetWindowLongW(h, GWL_EXSTYLE);
            let layered = ex & WS_EX_LAYERED.0 as i32 != 0;
            if on {
                if !layered {
                    SetWindowLongW(h, GWL_EXSTYLE, ex | WS_EX_LAYERED.0 as i32);
                }
                let _ = SetLayeredWindowAttributes(h, COLORREF(0), 0, LWA_ALPHA);
            } else if layered {
                let _ = SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA);
                SetWindowLongW(h, GWL_EXSTYLE, ex & !(WS_EX_LAYERED.0 as i32));
            }
        }
    }
}

/// Make it transparent, or as Windows made it. Its process may be asleep and not answer, so nobody waits here.
pub fn start(on: bool) {
    // Before the thread: two of them may not begin in the order they were asked for.
    *WANTED.lock().unwrap() = on;
    crate::util::thread("veil", || {
        let on = WANTED.lock().unwrap();
        apply(*on);
    });
}
/// As Windows made it. Safe to call at any time, from any process, and waits only for a moment.
pub fn restore() {
    let (tx, rx) = channel();
    crate::util::thread("veil", move || {
        apply(false);
        let _ = tx.send(());
    });
    let _ = rx.recv_timeout(Duration::from_secs(2));
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_start_itself_is_made_transparent() {
        assert!(super::is_start(r"C:\Windows\SystemApps\Microsoft.Windows.StartMenuExperienceHost_cw5n1h2txyewy\StartMenuExperienceHost.exe"));
        assert!(!super::is_start(r"C:\Windows\SystemApps\MicrosoftWindows.Client.CBS_cw5n1h2txyewy\SearchHost.exe"));
        assert!(!super::is_start(r"C:\Windows\explorer.exe"));
    }
}
