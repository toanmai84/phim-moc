//! Gõ thẳng: ứng dụng tắt bộ gõ (game, phần mềm tự vẽ ô nhập) thì TSF không đưa phím nào cho bộ gõ, hoặc đưa mà
//! ứng dụng không biết nhận chữ đang ghép. Chỉ ở ứng dụng người dùng tự bật.
//!
//! Phím vẫn tới ứng dụng nguyên vẹn. Bộ gõ chỉ xem các thông điệp mà luồng của chính ứng dụng ấy lấy ra: chữ sắp
//! tới (`WM_CHAR`) làm từ đang gõ đổi thì thay nó bằng phím xoá lùi và các chữ mới, xếp vào hàng đợi của cửa sổ.
//! Thông điệp xếp hàng đi trước bàn phím thật, nên phím bấm sau không chen vào giữa được.
//!
//! Ứng dụng tắt hẳn bộ gõ (`ImmDisableIME`) thì Windows không nạp DLL này: chỉ còn ô gõ nhanh.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use phimmoc_engine::{Edit, Engine, ends_macro, glues_word};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VIRTUAL_KEY, VK_BACK, VK_CAPITAL, VK_NUMPAD0, VK_NUMPAD9, VK_PACKET, VK_PROCESSKEY, VK_RETURN,
    VK_TAB,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, MSG, PostMessageW, WM_CHAR, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN,
    WM_MBUTTONDOWN, WM_NCLBUTTONDOWN, WM_NULL, WM_RBUTTONDOWN, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

use crate::guard;
use crate::queue::{MessageHook, taken};
use crate::service::{
    Shared, State, command_down, is_modifier, macro_for, options_of, types_alone,
};
use crate::service::{unheard_down, unheard_up};
use crate::trace::trace;

/// Dấu của thông điệp do chính mình xếp hàng: một bit mà Windows để dành, không ứng dụng nào đọc.
/// `TranslateMessage` chép nó từ phím sang chữ.
const MARK: isize = 1 << 25;

/// Việc phải làm sau khi ứng dụng xoá xong.
#[derive(Default)]
struct After {
    text: Vec<u16>,
    /// Phím kết thúc từ (Enter, Tab) bị giữ lại để tới sau chữ.
    key: Option<(u32, WPARAM, LPARAM)>,
}

struct Direct {
    _hook: MessageHook,
    /// Không giữ `state` sống (xem [`click`](crate::click)).
    state: Weak<RefCell<State>>,
    engine: Engine,
    /// Từ đang gõ, đúng như ứng dụng đang thấy.
    shown: String,
    /// Chữ đứng ngay trước từ ấy.
    last: Option<char>,
    /// Từ đang gõ dính liền chữ đứng trước: không phải gõ tắt.
    glued: bool,
    window: HWND,
    /// Phím gần nhất ra chữ mà bộ gõ được phép đổi.
    armed: bool,
    /// Còn chừng này phím xoá lùi chưa tới ứng dụng, rồi mới tới `after`.
    backs: u32,
    after: After,
}

thread_local! {
    static DIRECT: RefCell<Option<Direct>> = const { RefCell::new(None) };
    /// Phím gần nhất mà TSF đã đưa cho bộ gõ, và nó được bấm hay thả.
    static HEARD: Cell<Option<(usize, bool)>> = const { Cell::new(None) };
}

/// TSF vừa đưa phím này: phím tắt đổi V/E đã được xét rồi.
pub(crate) fn heard(vk: WPARAM, down: bool) {
    HEARD.set(Some((vk.0, down)));
}

/// Bật, tắt ở luồng này.
pub(crate) fn turn(state: &Shared, on: bool) {
    let _ = DIRECT.try_with(|direct| {
        let Ok(mut direct) = direct.try_borrow_mut() else {
            return;
        };
        if direct.is_some() == on {
            return;
        }
        trace!("gõ thẳng: {on}");
        *direct = on
            .then(|| MessageHook::new(Some(on_message)))
            .flatten()
            .map(|hook| Direct {
                _hook: hook,
                state: Rc::downgrade(state),
                engine: Engine::default(),
                shown: String::new(),
                last: None,
                glued: false,
                window: HWND::default(),
                armed: false,
                backs: 0,
                after: After::default(),
            });
    });
}

unsafe extern "system" fn on_message(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: đúng tham số Windows đưa cho hàm này.
    if let Some(msg) = unsafe { taken(code, wparam, lparam) } {
        let _ = guard(|| {
            see(msg);
            Ok(())
        });
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn see(msg: &mut MSG) {
    const CLICKS: [u32; 4] = [
        WM_LBUTTONDOWN,
        WM_RBUTTONDOWN,
        WM_MBUTTONDOWN,
        WM_NCLBUTTONDOWN,
    ];
    let keys = [WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_CHAR];
    if !keys.contains(&msg.message) && !CLICKS.contains(&msg.message) {
        return;
    }
    // Hỏi cửa sổ có nhập chữ không là gọi vào mã của ứng dụng: không được đang mượn `DIRECT` lúc đó.
    let taken = DIRECT.with(|direct| direct.try_borrow_mut().ok().and_then(|mut d| d.take()));
    let Some(mut direct) = taken else { return };
    let Some(state) = direct.state.upgrade() else {
        return;
    };
    if CLICKS.contains(&msg.message) {
        direct.forget();
    } else {
        direct.key_message(&state, msg);
    }
    DIRECT.with(|slot| {
        if let Ok(mut slot) = slot.try_borrow_mut() {
            slot.get_or_insert(direct);
        }
    });
}

impl Direct {
    fn key_message(&mut self, state: &Shared, msg: &mut MSG) {
        if msg.lParam.0 & MARK != 0 {
            if msg.message == WM_KEYUP && self.backs > 0 {
                // Lần xoá này đã được đổi thành chữ `\b` xếp trong hàng: chữ mới xếp sau nó.
                self.backs -= 1;
                if self.backs == 0 {
                    self.send_after(msg.hwnd);
                }
            }
            return;
        }
        let down = matches!(msg.message, WM_KEYDOWN | WM_SYSKEYDOWN);
        if msg.message == WM_CHAR {
            return self.char(state, msg);
        }
        let unheard = HEARD.take() != Some((msg.wParam.0, down));
        if !down {
            if unheard {
                unheard_up(state, msg.wParam);
            }
            return;
        }
        if unheard && unheard_down(state, msg.wParam, msg.lParam) {
            // Phím tắt đổi V/E có kèm phím thường: ứng dụng không nhận nó, như ở mọi ô khác.
            self.forget();
            msg.message = WM_NULL;
            return;
        }
        self.key(state, msg);
    }

    fn key(&mut self, state: &Shared, msg: &mut MSG) {
        let vk = VIRTUAL_KEY(msg.wParam.0 as u16);
        if is_modifier(u32::from(vk.0)) || vk == VK_CAPITAL {
            return;
        }
        if self.backs > 0 {
            // Ứng dụng lấy phím trước cả hàng đợi: thà chữ tới sớm còn hơn mất.
            self.backs = 0;
            self.send_after(msg.hwnd);
        }
        if msg.hwnd != self.window {
            self.forget();
            self.window = msg.hwnd;
        }
        let repeat = (msg.lParam.0 >> 30) & 1 == 1;
        // Bàn phím số là để gõ số, `VK_PACKET` là chữ phần mềm khác bơm vào, `VK_PROCESSKEY` là phím bộ gõ đã nhận.
        let typed = !matches!(vk, VK_PACKET | VK_PROCESSKEY)
            && !(VK_NUMPAD0.0..=VK_NUMPAD9.0).contains(&vk.0)
            && msg.message == WM_KEYDOWN
            && !command_down();
        self.armed = typed && types_alone(state, msg.hwnd, repeat);
        if !self.armed {
            return self.forget();
        }
        if self.shown.is_empty() {
            let options = options_of(state);
            if *self.engine.options() != options {
                self.engine.set_options(options);
                self.engine.set_final(true);
            }
        }
        match vk {
            VK_RETURN | VK_TAB => {
                let next = if vk == VK_RETURN { '\r' } else { '\t' };
                let edit = self.finish(state, next);
                self.forget();
                if edit != Edit::default() {
                    let key = (msg.message, msg.wParam, LPARAM(msg.lParam.0 | MARK));
                    self.replace(msg.hwnd, &edit, Some(key));
                    msg.message = WM_NULL;
                }
            }
            _ if !makes_text(vk) => self.forget(),
            _ => {}
        }
    }

    /// Chữ sắp tới ứng dụng.
    fn char(&mut self, state: &Shared, msg: &mut MSG) {
        if !self.armed || msg.hwnd != self.window {
            return;
        }
        let Some(c) = char::from_u32(msg.wParam.0 as u32) else {
            return self.forget();
        };
        if c == '\u{8}' {
            // Ứng dụng tự xoá chữ cuối; phần còn lại có khi phải đổi ("vieetjd" xoá "d" thành "việt").
            let mut left = std::mem::take(&mut self.shown);
            left.pop();
            let edit = self.engine.backspace();
            self.shown.clone_from(&left);
            if edit.is_some() {
                self.engine.current_word().clone_into(&mut self.shown);
                self.replace(msg.hwnd, &between(&left, &self.shown.clone()), None);
            }
            if self.shown.is_empty() {
                self.last = None;
            }
            return;
        }
        if c.is_control() {
            return self.forget();
        }
        if self.engine.accepts_key(c) {
            if self.shown.is_empty() {
                self.glued = self.last.is_some_and(glues_word);
            }
            let edit = self.engine.push_key(c);
            edit.apply_to(&mut self.shown);
            self.put(msg, &edit);
            return;
        }
        let mut edit = self.finish(state, c);
        self.last = Some(c);
        edit.insert.push(c);
        self.put(msg, &edit);
    }

    /// Hết từ vì ký tự `next`: phần phải đổi trong chữ ứng dụng đang có.
    fn finish(&mut self, state: &Shared, next: char) -> Edit {
        let shown = std::mem::take(&mut self.shown);
        let whole = !shown.is_empty() && shown == self.engine.current_word();
        let short = whole && !self.glued && (ends_macro(next) || next == '\r');
        let macros = short.then(|| macro_for(state, &shown, &self.engine.current_keys()));
        let text = match macros.flatten() {
            Some(text) => text,
            None => whole
                .then(|| self.engine.restored(Some(next)))
                .flatten()
                .unwrap_or_else(|| shown.clone()),
        };
        // Chữ đứng trước không sửa được nữa (xem [`Engine::set_final`]).
        let _ = self.engine.end_word(next);
        self.engine.reset();
        between(&shown, &text)
    }

    /// Đổi chữ sắp tới thành `edit`.
    fn put(&mut self, msg: &mut MSG, edit: &Edit) {
        let mut units = edit.insert.encode_utf16();
        if let (0, Some(only), None) = (edit.delete, units.next(), units.next()) {
            msg.wParam = WPARAM(usize::from(only));
            return;
        }
        self.replace(msg.hwnd, edit, None);
        msg.message = WM_NULL;
    }

    /// Xếp `edit`, rồi phím `key`, vào hàng đợi của cửa sổ.
    fn replace(&mut self, window: HWND, edit: &Edit, key: Option<(u32, WPARAM, LPARAM)>) {
        self.after = After {
            text: edit.insert.encode_utf16().collect(),
            key,
        };
        let back = WPARAM(usize::from(VK_BACK.0));
        let down = LPARAM(MARK | 0x0E << 16 | 1);
        let up = LPARAM(down.0 | 0xC000_0000_u32 as isize);
        for _ in 0..edit.delete {
            let sent = [(WM_KEYDOWN, down), (WM_KEYUP, up)]
                .iter()
                .all(|&(what, lparam)| {
                    unsafe { PostMessageW(Some(window), what, back, lparam) }.is_ok()
                });
            if sent {
                self.backs += 1;
            }
        }
        if self.backs == 0 {
            self.send_after(window);
        }
    }

    fn send_after(&mut self, window: HWND) {
        let After { text, key } = std::mem::take(&mut self.after);
        for unit in text {
            let unit = WPARAM(usize::from(unit));
            let _ = unsafe { PostMessageW(Some(window), WM_CHAR, unit, LPARAM(MARK | 1)) };
        }
        if let Some((what, vk, lparam)) = key {
            let _ = unsafe { PostMessageW(Some(window), what, vk, lparam) };
        }
    }

    /// Con trỏ có thể đã đi nơi khác: không còn biết trước nó là chữ gì.
    fn forget(&mut self) {
        self.shown.clear();
        self.last = None;
        self.engine.reset();
        self.engine.forget_sentence();
    }
}

/// Phím ra chữ, hoặc xoá lùi. Mũi tên, Home, Esc, F1… thì không.
fn makes_text(vk: VIRTUAL_KEY) -> bool {
    matches!(vk.0, 0x08 | 0x20 | 0x30..=0x39 | 0x41..=0x5A | 0x6A..=0x6F | 0xBA..=0xC0 | 0xDB..=0xDF | 0xE2)
}

/// Phải xoá bao nhiêu chữ cuối của `old`, thêm gì vào, để thành `new`.
fn between(old: &str, new: &str) -> Edit {
    let same = old.chars().zip(new.chars()).take_while(|(a, b)| a == b);
    let same = same.count();
    Edit {
        delete: old.chars().count() - same,
        insert: new.chars().skip(same).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_changed_end_of_a_word_is_retyped() {
        let edit = |delete, insert: &str| Edit {
            delete,
            insert: insert.into(),
        };
        assert_eq!(between("việt", "việt"), edit(0, ""));
        assert_eq!(between("viêt", "việt"), edit(2, "ệt"));
        assert_eq!(between("ko", "không"), edit(1, "hông"));
        assert_eq!(between("ýe", "yes"), edit(2, "yes"));
        assert_eq!(between("", "a"), edit(0, "a"));
    }

    #[test]
    fn keys_that_move_the_caret_end_the_word() {
        for vk in [b'A', b'Z', b'0', b' ', 8] {
            assert!(makes_text(VIRTUAL_KEY(u16::from(vk))), "{vk}");
        }
        for vk in [0x1B, 0x25, 0x24, 0x2E, 0x70, 0x5B] {
            assert!(!makes_text(VIRTUAL_KEY(vk)), "{vk}");
        }
    }
}
