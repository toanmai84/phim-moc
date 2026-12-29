//! Phím tắt đổi V/E có Alt kèm một phím thường (Alt+Z, Ctrl+Alt+F5…).
//!
//! Alt+phím tới ứng dụng dưới dạng phím hệ thống (`WM_SYSKEYDOWN`), và TSF không đưa phím hệ thống qua
//! `OnKeyDown` (trừ F10: đã thử, vẫn tới): phải đăng ký giữ trước (`PreserveKey`) thì mới được báo, qua `OnPreservedKey`.

use phimmoc_config::ToggleKey;
use windows::Win32::UI::TextServices::{
    ITfKeystrokeMgr, ITfThreadMgr, TF_MOD_ALT, TF_MOD_CONTROL, TF_MOD_SHIFT, TF_PRESERVEDKEY,
};
use windows::core::{GUID, Interface, w};

use crate::service::Shared;
use crate::trace::trace;

/// Tên của phím đã đăng ký, để nhận ra nó trong `OnPreservedKey`.
pub(crate) const TOGGLE: GUID = GUID::from_u128(0xa732beea_86ce_4482_b707_5c6c21d94720);

/// Phím phải đăng ký với TSF, nếu phím tắt này cần.
fn wanted(key: ToggleKey) -> Option<TF_PRESERVEDKEY> {
    let bit = |on: bool, bit| if on { bit } else { 0 };
    (key.alt && key.key != 0).then(|| TF_PRESERVEDKEY {
        uVKey: u32::from(key.key),
        uModifiers: TF_MOD_ALT | bit(key.ctrl, TF_MOD_CONTROL) | bit(key.shift, TF_MOD_SHIFT),
    })
}

/// Đăng ký phím tắt đang chọn, bỏ phím đã đăng ký trước đó.
pub(crate) fn register(state: &Shared) {
    let (thread_mgr, key) = {
        let s = state.borrow();
        (s.thread_mgr.clone(), wanted(s.toggle_key))
    };
    if let Some(thread_mgr) = thread_mgr {
        replace(state, &thread_mgr, key);
    }
}

/// Bộ gõ sắp bị gỡ khỏi luồng này.
pub(crate) fn unregister(state: &Shared, thread_mgr: &ITfThreadMgr) {
    replace(state, thread_mgr, None);
}

fn replace(state: &Shared, thread_mgr: &ITfThreadMgr, key: Option<TF_PRESERVEDKEY>) {
    let (tid, old) = {
        let s = state.borrow();
        (s.client_id, s.preserved)
    };
    if old == key {
        return;
    }
    let Ok(keys) = thread_mgr.cast::<ITfKeystrokeMgr>() else {
        return;
    };
    if let Some(old) = old {
        let _ = unsafe { keys.UnpreserveKey(&TOGGLE, &old) };
        state.borrow_mut().preserved = None;
    }
    if let Some(key) = key {
        let name = w!("Đổi tiếng Việt / tiếng Anh");
        let done = unsafe { keys.PreserveKey(tid, &TOGGLE, &key, name.as_wide()) };
        trace!("giữ phím tắt có Alt: {done:?}");
        if done.is_ok() {
            state.borrow_mut().preserved = Some(key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_alt_with_a_key_is_registered() {
        for (code, expected) in [
            (0, None),
            (1, None),
            (0x600, None),
            (0x78, None),
            (0x25A, Some((0x5A, TF_MOD_ALT))),
            (
                0x75A,
                Some((0x5A, TF_MOD_ALT | TF_MOD_CONTROL | TF_MOD_SHIFT)),
            ),
        ] {
            let key = ToggleKey::from_code(code).unwrap_or(ToggleKey::OFF);
            let found = wanted(key).map(|k| (k.uVKey, k.uModifiers));
            assert_eq!(found, expected, "{code:x}");
        }
    }
}
