//! Phím bổ trợ tạm nhả ra để phát lại một phím, rồi bấm lại vì người dùng còn đang giữ.
//!
//! Người dùng thả tay đúng lúc ấy thì lần bấm lại làm phím kẹt: mọi chữ sau thành chữ hoa, hay thành phím tắt.
//! Hỏi Windows phím có đang được giữ không thì không biết được, vì chính ta vừa nhả rồi bấm nó. Nhưng lần thả
//! thật vẫn tới hàng đợi, không mang dấu của ta: thấy nó trước lần bấm lại thì phím phải được nhả.

use std::cell::RefCell;

use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_CONTROL, VK_MENU, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageExtraInfo, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

use crate::guard;
use crate::late;
use crate::queue::{MessageHook, taken};
use crate::service::release_keys;
use crate::trace::trace;

/// Dấu của phím bổ trợ do ta nhả và bấm lại.
pub(crate) const MARK: usize = 0x5068_4D70;

/// Theo thứ tự của [`held`](crate::service::held).
const KEYS: [u16; 3] = [VK_CONTROL.0, VK_SHIFT.0, VK_MENU.0];

/// Một phím bổ trợ đang đợi lần bấm lại tới nơi.
#[derive(Default, Clone)]
struct Lifted {
    /// Các phím thật đã nhả (trái, phải). Trống: không tạm nhả phím này.
    sides: Vec<u16>,
    let_go: bool,
}

impl Lifted {
    /// Một sự kiện của phím này. `Some`: lần bấm lại đã tới, kèm các phím phải nhả hẳn.
    fn saw(&mut self, down: bool, ours: bool) -> Option<Vec<u16>> {
        if !ours {
            self.let_go = !down;
            return None;
        }
        if !down || self.sides.is_empty() {
            return None;
        }
        let sides = std::mem::take(&mut self.sides);
        Some(if self.let_go { sides } else { Vec::new() })
    }
}

struct Watch {
    keys: [Lifted; 3],
    _hook: MessageHook,
}

thread_local! {
    static WATCH: RefCell<Option<Watch>> = const { RefCell::new(None) };
}

/// Sắp tạm nhả các phím `extra` (phân biệt trái, phải; theo thứ tự Ctrl, Shift, Alt).
pub(crate) fn watch(extra: &[Vec<u16>; 3]) {
    if extra.iter().all(Vec::is_empty) {
        return;
    }
    let Some(hook) = MessageHook::new(Some(on_message)) else {
        return;
    };
    let new = Watch {
        keys: extra.clone().map(|sides| Lifted {
            sides,
            let_go: false,
        }),
        _hook: hook,
    };
    let old = WATCH.with(|w| w.try_borrow_mut().ok().and_then(|mut w| w.replace(new)));
    drop(old);
}

unsafe extern "system" fn on_message(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: đúng tham số Windows đưa cho hàm này.
    if let Some(msg) = unsafe { taken(code, wparam, lparam) } {
        let _ = guard(|| {
            let down = matches!(msg.message, WM_KEYDOWN | WM_SYSKEYDOWN);
            if down || matches!(msg.message, WM_KEYUP | WM_SYSKEYUP) {
                let ours = unsafe { GetMessageExtraInfo() }.0 as usize == MARK;
                saw(msg.wParam.0, down, ours);
            }
            Ok(())
        });
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn saw(vk: usize, down: bool, ours: bool) {
    let Some(index) = KEYS.iter().position(|&k| usize::from(k) == vk) else {
        return;
    };
    let (stuck, done) = WATCH.with(|w| {
        let Ok(mut w) = w.try_borrow_mut() else {
            return (None, None);
        };
        let stuck = w
            .as_mut()
            .and_then(|w| w.keys.get_mut(index))
            .and_then(|key| key.saw(down, ours));
        let over = w
            .as_ref()
            .is_some_and(|w| w.keys.iter().all(|k| k.sides.is_empty()));
        (stuck, if over { w.take() } else { None })
    });
    // Bỏ móc và phát phím khi không còn mượn `WATCH`.
    drop(done);
    if stuck.is_some() {
        late::held_again(index);
    }
    if let Some(keys) = stuck.filter(|keys| !keys.is_empty()) {
        trace!("người dùng đã thả phím bổ trợ lúc đang phát lại: nhả hẳn");
        release_keys(&keys);
    }
}

#[cfg(test)]
mod tests {
    use super::Lifted;

    fn after(events: &[(bool, bool)]) -> Option<Vec<u16>> {
        let mut key = Lifted {
            sides: vec![0xA0],
            let_go: false,
        };
        events
            .iter()
            .filter_map(|&(down, ours)| key.saw(down, ours))
            .next()
    }

    #[test]
    fn a_key_let_go_in_the_middle_is_released_for_good() {
        // (bấm?, của ta?): thả thật trước, giữa, rồi mới tới lần bấm lại.
        assert_eq!(
            after(&[(false, false), (false, true), (true, true)]),
            Some(vec![0xA0])
        );
        assert_eq!(
            after(&[(false, true), (false, false), (true, true)]),
            Some(vec![0xA0])
        );
    }

    #[test]
    fn a_key_still_held_stays_down() {
        assert_eq!(after(&[(false, true), (true, true)]), Some(vec![]));
        // Thả rồi giữ lại ngay.
        assert_eq!(
            after(&[(false, false), (true, false), (false, true), (true, true)]),
            Some(vec![])
        );
        assert_eq!(after(&[(false, true)]), None);
    }
}
