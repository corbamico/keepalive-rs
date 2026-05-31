use std::mem::size_of;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::System::Console::{CTRL_C_EVENT, SetConsoleCtrlHandler};
use windows::Win32::UI::Input::KeyboardAndMouse::SendInput;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP,
    MOUSEEVENTF_MOVE, MOUSEINPUT, VIRTUAL_KEY, VK_SHIFT,
};
use windows::core::BOOL;

const INTERVAL: Duration = Duration::from_secs(180);

static RUNNING: AtomicBool = AtomicBool::new(true);

unsafe extern "system" fn ctrl_handler(ctrl_type: u32) -> BOOL {
    if ctrl_type == CTRL_C_EVENT {
        RUNNING.store(false, Ordering::Release);
        BOOL(1)
    } else {
        BOOL(0)
    }
}

fn make_key_input(vk: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn make_mouse_input(dx: i32, dy: i32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: 0,
                dwFlags: MOUSEEVENTF_MOVE,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn send_keepalive() {
    let inputs = [
        make_key_input(VK_SHIFT, KEYBD_EVENT_FLAGS::default()),
        make_key_input(VK_SHIFT, KEYEVENTF_KEYUP),
        make_mouse_input(1, 0),
        make_mouse_input(-1, 0),
    ];
    let sent = unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
    if sent == 0 {
        eprintln!("keepalive: SendInput blocked (UIPI or secure desktop)");
    } else if (sent as usize) < inputs.len() {
        // Partial send — ensure Shift is not left held down
        let fix = [make_key_input(VK_SHIFT, KEYEVENTF_KEYUP)];
        unsafe { SendInput(&fix, size_of::<INPUT>() as i32) };
        eprintln!(
            "keepalive: partial send ({}/{} events), corrective KEYUP sent",
            sent,
            inputs.len()
        );
    }
}

fn main() {
    unsafe {
        SetConsoleCtrlHandler(Some(ctrl_handler), true).ok();
    }
    eprintln!("keepalive: running");
    send_keepalive();
    let mut next = Instant::now() + INTERVAL;

    while RUNNING.load(Ordering::Acquire) {
        let now = Instant::now();
        if now >= next {
            send_keepalive();
            next += INTERVAL;
        } else {
            // Sleep in short chunks so Ctrl-C is handled promptly
            std::thread::sleep((next - now).min(Duration::from_millis(1000)));
        }
    }

    eprintln!("keepalive: stopped");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keydown_input_is_keyboard_type() {
        let input = make_key_input(VK_SHIFT, KEYBD_EVENT_FLAGS::default());
        assert_eq!(input.r#type, INPUT_KEYBOARD);
    }

    #[test]
    fn keydown_input_has_correct_fields() {
        let input = make_key_input(VK_SHIFT, KEYBD_EVENT_FLAGS::default());
        unsafe {
            let ki = input.Anonymous.ki;
            assert_eq!(ki.wVk, VK_SHIFT);
            assert_eq!(ki.wScan, 0);
            assert_eq!(ki.dwFlags, KEYBD_EVENT_FLAGS::default());
            assert_eq!(ki.time, 0);
            assert_eq!(ki.dwExtraInfo, 0);
        }
    }

    #[test]
    fn keyup_input_has_keyup_flag() {
        let input = make_key_input(VK_SHIFT, KEYEVENTF_KEYUP);
        unsafe {
            assert_eq!(input.Anonymous.ki.dwFlags, KEYEVENTF_KEYUP);
        }
    }

    #[test]
    fn mouse_input_is_mouse_type() {
        let input = make_mouse_input(1, 0);
        assert_eq!(input.r#type, INPUT_MOUSE);
    }

    #[test]
    fn mouse_input_forward_delta() {
        let input = make_mouse_input(1, 0);
        unsafe {
            let mi = input.Anonymous.mi;
            assert_eq!(mi.dx, 1);
            assert_eq!(mi.dy, 0);
            assert_eq!(mi.dwFlags, MOUSEEVENTF_MOVE);
            assert_eq!(mi.time, 0);
            assert_eq!(mi.dwExtraInfo, 0);
        }
    }

    #[test]
    fn mouse_input_back_delta() {
        let input = make_mouse_input(-1, 0);
        unsafe {
            let mi = input.Anonymous.mi;
            assert_eq!(mi.dx, -1);
            assert_eq!(mi.dy, 0);
        }
    }

    #[test]
    fn keepalive_batch_ordering() {
        // Verify the 4-event batch: keydown, keyup, mouse +1, mouse -1
        let inputs = [
            make_key_input(VK_SHIFT, KEYBD_EVENT_FLAGS::default()),
            make_key_input(VK_SHIFT, KEYEVENTF_KEYUP),
            make_mouse_input(1, 0),
            make_mouse_input(-1, 0),
        ];
        assert_eq!(inputs[0].r#type, INPUT_KEYBOARD);
        assert_eq!(inputs[1].r#type, INPUT_KEYBOARD);
        assert_eq!(inputs[2].r#type, INPUT_MOUSE);
        assert_eq!(inputs[3].r#type, INPUT_MOUSE);
        unsafe {
            assert_ne!(inputs[0].Anonymous.ki.dwFlags, KEYEVENTF_KEYUP);
            assert_eq!(inputs[1].Anonymous.ki.dwFlags, KEYEVENTF_KEYUP);
            assert_eq!(inputs[2].Anonymous.mi.dx, 1);
            assert_eq!(inputs[3].Anonymous.mi.dx, -1);
        }
    }

    #[test]
    fn interval_is_below_teams_idle_threshold() {
        assert!(
            INTERVAL.as_secs() < 300,
            "INTERVAL ({} s) must stay under the 5-minute idle threshold",
            INTERVAL.as_secs()
        );
    }
}
