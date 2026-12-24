//! Chuyển luồng đang chạy sang bàn phím của một ngôn ngữ, chỉ trong những bàn phím phiên đã có.

use windows::Win32::UI::Input::KeyboardAndMouse::{
    ACTIVATE_KEYBOARD_LAYOUT_FLAGS, ActivateKeyboardLayout, GetKeyboardLayoutList, HKL,
    KLF_ACTIVATE, KLF_SUBSTITUTE_OK, LoadKeyboardLayoutW,
};
use windows::core::{HSTRING, Result};

/// Các bàn phím của phiên, cũng là những mục mà Win+Space đi qua.
pub fn session_layouts() -> Vec<HKL> {
    let mut all = vec![HKL::default(); 64];
    let count = unsafe { GetKeyboardLayoutList(Some(&mut all)) };
    all.truncate(usize::try_from(count).unwrap_or(0));
    all
}

fn language_of(layout: HKL) -> u16 {
    layout.0 as usize as u16
}

/// Chuyển luồng này sang bàn phím của `language`.
///
/// Đừng gọi thẳng `LoadKeyboardLayoutW("0000042a")`: nó nạp thêm bàn phím Tiếng Việt gốc của Windows vào
/// cả phiên, dù Phím Mộc đang nằm trên bàn phím Mỹ. Win+Space từ đó có thêm một mục cũng hiện "VIE" mà
/// không gõ được dấu.
pub fn switch_thread_to(language: u16) -> Result<HKL> {
    let found = session_layouts()
        .into_iter()
        .find(|&l| language_of(l) == language);
    unsafe {
        if let Some(layout) = found {
            ActivateKeyboardLayout(layout, ACTIVATE_KEYBOARD_LAYOUT_FLAGS::default())?;
            return Ok(layout);
        }
        let name = HSTRING::from(format!("{language:08x}"));
        let flags = ACTIVATE_KEYBOARD_LAYOUT_FLAGS(KLF_ACTIVATE.0 | KLF_SUBSTITUTE_OK.0);
        LoadKeyboardLayoutW(&name, flags)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout;

    #[test]
    fn switching_adds_no_keyboard_to_the_session() {
        let before = session_layouts();
        assert!(!before.is_empty());
        for &layout in &before {
            let language = language_of(layout);
            assert!(switch_thread_to(language).is_ok_and(|l| language_of(l) == language));
            assert_eq!(language_of(unsafe { GetKeyboardLayout(0) }), language);
        }
        assert_eq!(session_layouts(), before);
    }
}
