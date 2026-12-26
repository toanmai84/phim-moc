//! Chữ cái mở ô trong bảng (DataGridView của phần mềm bán hàng, kế toán; StringGrid của Delphi…).
//!
//! Con trỏ đứng ở bảng thì chưa phải đang nhập chữ, phím phải đi thẳng. Nhưng bảng dùng chính chữ cái đó để mở
//! ô và đặt sẵn nó vào trong, nên phím sau tới một ô đã có một chữ mà bộ gõ không biết: "ddi" ra "ddi". Gặp
//! đúng cảnh ấy thì nhận lại chữ đó, coi như vừa gõ trong ô.

use windows::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows::Win32::UI::WindowsAndMessaging::GetMessageTime;

use crate::boxes;
use crate::service::Shared;
use crate::trace::trace;

/// Các chữ cái vừa đi thẳng tới một nơi không nhập chữ.
#[derive(Default)]
pub(crate) struct Opening {
    window: isize,
    letters: String,
    /// Windows hỏi mỗi phím có khi hai lần: cùng một lúc là cùng một phím.
    time: i32,
}

impl Opening {
    /// Chữ `letter` vừa đi thẳng tới cửa sổ đang nhận phím.
    pub(crate) fn note(&mut self, letter: char) {
        let window = unsafe { GetFocus() }.0 as isize;
        let time = unsafe { GetMessageTime() };
        if self.window != window {
            self.letters.clear();
        } else if self.time == time && !self.letters.is_empty() {
            return;
        }
        (self.window, self.time) = (window, time);
        // Bảng mở ô ngay từ chữ đầu, máy khựng thì thêm một hai chữ. Nhiều hơn là đang gõ phím tắt.
        if self.letters.len() < 4 {
            self.letters.push(letter);
        }
    }

    pub(crate) fn has_letters(&self) -> bool {
        !self.letters.is_empty()
    }

    pub(crate) fn forget(&mut self) {
        self.letters.clear();
    }
}

/// Sắp gõ từ đầu tiên ở một ô: nếu trong ô chỉ có đúng những chữ vừa mở nó ra thì lấy lại chúng để gõ tiếp.
pub(crate) fn adopt(state: &Shared) {
    let window = unsafe { GetFocus() }.0 as isize;
    let letters = {
        let mut s = state.borrow_mut();
        let opening = std::mem::take(&mut s.opening);
        if !opening.has_letters() || opening.window == window || !s.composed.is_empty() {
            return;
        }
        opening.letters
    };
    if !boxes::take_back(&letters) {
        return;
    }
    trace!("nhận lại chữ đã mở ô");
    let s = &mut *state.borrow_mut();
    for letter in letters.chars() {
        s.engine.push_key(letter).apply_to(&mut s.composed);
    }
}
