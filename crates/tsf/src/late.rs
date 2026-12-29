//! Hàng chờ cho ứng dụng viết bằng winit (egui: ArtCraft…).
//!
//! Enter tới cùng khung hình với chữ vừa chốt thì ứng dụng ấy bỏ mất, nên Enter phải đợi vài khung hình. Trong
//! lúc đó người dùng đã gõ tiếp, hay ứng dụng đang khựng và cả câu sau đã nằm sẵn trong hàng đợi: mọi phím ấy
//! đứng vào hàng, rồi lần lượt được xử lý như vừa bấm. egui còn tắt bộ gõ một khung hình sau khi gửi tin: phím
//! tới đúng lúc ấy không qua bộ gõ, nên phải nhìn cả thông điệp của ứng dụng.
//!
//! Phím vượt lên trước một phím đang chờ ở [`queue`](crate::queue) cũng đứng vào hàng này.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::Ime::{ImmGetContext, ImmReleaseContext};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, GetKeyboardState, SetKeyboardState, VIRTUAL_KEY, VK_CONTROL, VK_MENU, VK_RETURN,
    VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GA_ROOT, GetAncestor, GetMessageExtraInfo, KillTimer, SetTimer, WM_KEYDOWN,
    WM_NULL, WM_SYSKEYDOWN,
};

use crate::guard;
use crate::lift;
use crate::queue::{self, MessageHook, taken};
use crate::service::{
    Shared, State, focused_context, handle, held, held_besides, is_beside, keyboard_disabled,
    send_key,
};
use crate::trace::trace;

/// Đủ cho hai, ba khung hình ở màn hình 60 Hz mà tay chưa thấy trễ.
const FRAMES_MS: u32 = 50;
/// Giữa hai phím đang chờ: chỉ cần ứng dụng nhận xong phím trước.
const NEXT_MS: u32 = 10;
/// Phím đã phát mà không thấy quay lại thì đi tiếp, đừng giữ bàn phím mãi.
const LOST_MS: u32 = 300;
/// Gửi tin xong ứng dụng tắt rồi bật lại bộ gõ ở ô nhập: đợi chừng ấy lần [`FRAMES_MS`], quá nữa là nó tắt hẳn.
const CLOSED_TURNS: u32 = 8;
/// Trang web khựng thì xoá lùi có khi mất vài trăm ms. Lâu hơn nữa thì gõ tiếp như thường.
const BEHIND: Duration = Duration::from_millis(500);
/// Nhận ra phím do chính mình phát.
const MARK: usize = 0x5068_4D6F;

/// Theo thứ tự của [`held`].
const MODIFIERS: [VIRTUAL_KEY; 3] = [VK_CONTROL, VK_SHIFT, VK_MENU];

/// Phím này đã qua bộ gõ.
const VK_PROCESSED: usize = 0xE5;

/// Một phím và bàn phím đúng lúc bấm nó.
struct Held {
    vk: u32,
    lparam: LPARAM,
    keyboard: [u8; 256],
    modifiers: [bool; 3],
}

impl Held {
    fn now(vk: u32, lparam: LPARAM) -> Self {
        let mut keyboard = [0; 256];
        let _ = unsafe { GetKeyboardState(&mut keyboard) };
        let modifiers = held();
        Self {
            vk,
            lparam,
            keyboard,
            modifiers,
        }
    }

    /// Phím bổ trợ `lifted` thật ra đang được giữ (xem [`Line::lifted`]).
    fn press(&mut self, lifted: [bool; 3]) {
        for ((held, lifted), key) in self.modifiers.iter_mut().zip(lifted).zip(MODIFIERS) {
            if lifted {
                *held = true;
                if let Some(state) = self.keyboard.get_mut(usize::from(key.0)) {
                    *state |= 0x80;
                }
            }
        }
    }

    /// Xử lý phím này như vừa bấm. `true`: bộ gõ đã nhận.
    fn replay(&self, state: &Shared) -> bool {
        let mut current = [0; 256];
        let known = unsafe { GetKeyboardState(&mut current) }.is_ok()
            && unsafe { SetKeyboardState(&self.keyboard) }.is_ok();
        let eaten = handle(state, focused_context(state).as_ref(), self.vk, self.lparam);
        if known {
            let _ = unsafe { SetKeyboardState(&current) };
        }
        eaten
    }
}

struct Line {
    field: HWND,
    /// Cửa sổ chứa ô ấy: Tab đưa con trỏ sang ô khác cùng cửa sổ thì các phím sau vẫn là của người dùng ở đó.
    top: HWND,
    /// Không giữ `state` sống: luồng có thể kết thúc giữa lúc đang chờ.
    state: Weak<RefCell<State>>,
    keys: VecDeque<Held>,
    /// Phím đầu hàng thuộc về ứng dụng, không qua bộ gõ nữa.
    ready: bool,
    /// Phím đó đã phát, đang đợi nó tới nơi.
    sent: bool,
    /// Phím bổ trợ người dùng đang giữ mà [`send_key`] tạm nhả ra để phát phím đầu hàng. Windows hứa không để phím
    /// khác chen vào giữa một lần phát, nhưng máy có phần mềm nghe bàn phím thì vẫn chen: "D" thành "d".
    lifted: [bool; 3],
    /// Số lượt còn chịu đợi ô nhập nhận lại tiếng Việt.
    patience: u32,
    /// Đã đợi [`queue`](crate::queue) đủ lâu.
    waited: bool,
    /// Ứng dụng chưa xoá xong từ lúc này.
    behind: Option<Instant>,
    _hook: Option<MessageHook>,
}

impl Line {
    fn new(state: &Shared, hook: Option<MessageHook>) -> Self {
        let field = unsafe { GetFocus() };
        Self {
            field,
            top: top_of(field),
            state: Rc::downgrade(state),
            keys: VecDeque::new(),
            ready: false,
            sent: false,
            lifted: [false; 3],
            patience: 0,
            waited: false,
            behind: None,
            _hook: hook,
        }
    }
}

fn top_of(window: HWND) -> HWND {
    unsafe { GetAncestor(window, GA_ROOT) }
}

thread_local! {
    static LINE: RefCell<Option<Line>> = const { RefCell::new(None) };
    static TIMER: Cell<usize> = const { Cell::new(0) };
    /// Phím do ta phát vừa được thả qua mà chưa nhả: Windows có khi hỏi nó hai lần.
    static PASSED: Cell<usize> = const { Cell::new(0) };
}

/// Làm việc với hàng chờ. Không gọi ra ngoài trong lúc này.
fn with_line<T>(work: impl FnOnce(&mut Option<Line>) -> T) -> Option<T> {
    LINE.with(|line| line.try_borrow_mut().ok().map(|mut line| work(&mut line)))
}

/// Để `vk` cho ứng dụng nhận sau vài khung hình nữa, trước mọi phím đang chờ.
pub(crate) fn send_later(state: &Shared, vk: u32, lparam: LPARAM) -> bool {
    let key = Held::now(vk, lparam);
    let put = with_line(|line| {
        let hook = || MessageHook::new(Some(on_message));
        let line = line.get_or_insert_with(|| Line::new(state, hook()));
        line.keys.push_front(key);
        line.ready = true;
        line.sent = false;
        line.patience = CLOSED_TURNS;
    });
    if put.is_some() && wait(FRAMES_MS) {
        return true;
    }
    drop_all();
    false
}

/// Ứng dụng chưa xoá xong chữ trước con trỏ (xem [`behind`](crate::behind)): lát nữa xử lý lại `vk`, trước mọi
/// phím đang chờ. `false`: đã đợi đủ lâu.
pub(crate) fn wait_for_text(state: &Shared, vk: u32, lparam: LPARAM) -> bool {
    let key = Held::now(vk, lparam);
    let put = with_line(|line| {
        let line = line.get_or_insert_with(|| Line::new(state, None));
        if line.behind.get_or_insert_with(Instant::now).elapsed() > BEHIND {
            return false;
        }
        line.keys.push_front(key);
        line.ready = false;
        line.sent = false;
        true
    });
    trace!("đợi ứng dụng xoá xong: {put:?}");
    if put == Some(true) && wait(NEXT_MS) {
        return true;
    }
    // Phím này được xử lý ngay; các phím sau, nếu có, vẫn lần lượt tới lượt.
    caught_up();
    wait(NEXT_MS);
    false
}

/// Phím đang xử lý không phải đợi nữa: lần sau có phải đợi thì tính giờ lại từ đầu.
pub(crate) fn caught_up() {
    with_line(|line| line.iter_mut().for_each(|l| l.behind = None));
}

/// Vừa có một phím được nhả.
pub(crate) fn released() {
    PASSED.set(0);
}

pub(crate) fn is_waiting() -> bool {
    with_line(|line| line.is_some()).unwrap_or(false)
}

/// Xếp một phím vừa bấm vào sau phím đang chờ ở [`queue`](crate::queue).
pub(crate) fn hold_behind_queue(state: &Shared, vk: u32, lparam: LPARAM) -> bool {
    let first = with_line(|line| {
        let first = line.is_none();
        line.get_or_insert_with(|| Line::new(state, None));
        first
    });
    // Bình thường [`resume`] đánh thức hàng này. Hẹn giờ chỉ để phím không bị giữ mãi.
    let ms = if queue::is_waiting() {
        LOST_MS
    } else {
        NEXT_MS
    };
    if first == Some(true) && !wait(ms) {
        drop_all();
        return false;
    }
    hold(vk, lparam)
}

/// Phím chờ ở [`queue`](crate::queue) vừa đi: tới lượt các phím đứng sau nó.
pub(crate) fn resume() {
    if is_waiting() {
        go_on(NEXT_MS);
    }
}

/// Xếp một phím vừa bấm vào cuối hàng.
pub(crate) fn hold(vk: u32, lparam: LPARAM) -> bool {
    let mut key = Held::now(vk, lparam);
    with_line(|line| {
        line.as_mut().map(|line| {
            key.press(line.lifted);
            line.keys.push_back(key);
        })
    })
    .flatten()
    .is_some()
}

/// Phím đang tới là phím do [`tick`] phát: thả cho ứng dụng, rồi mới tới phím sau.
///
/// `asking`: Windows mới hỏi thử. Ở ô kiểu cũ thì lúc ấy phím còn chưa được lấy ra khỏi hàng đợi, và dấu xem được là
/// dấu của phím trước nó. Nên chỉ xét có đang đợi đúng phím ấy không. Trùng với phím người dùng vừa bấm cũng không
/// sao: hai phím như nhau, phím tới sau đứng vào hàng.
pub(crate) fn comes_back(key: WPARAM, asking: bool) -> bool {
    if asking {
        if PASSED.get() == key.0 {
            return true;
        }
        let expected = with_line(|line| {
            line.as_ref()
                .filter(|l| l.sent)
                .and_then(|l| l.keys.front())
                .is_some_and(|k| k.vk as usize == key.0)
        });
        if expected != Some(true) {
            return false;
        }
        PASSED.set(key.0);
    } else {
        let mark = unsafe { GetMessageExtraInfo() }.0 as usize;
        if mark != MARK && mark != lift::MARK {
            return false;
        }
    }
    if is_beside(key) {
        // Phím bổ trợ đi kèm: nó đã được giữ lại như trước.
        with_line(|line| {
            let line = line.as_mut()?;
            let back = MODIFIERS.iter().position(|m| usize::from(m.0) == key.0)?;
            line.lifted.get_mut(back).map(|lifted| *lifted = false)
        });
        return true;
    }
    let passed = with_line(|line| {
        let line = line.as_mut().filter(|l| l.sent)?;
        line.sent = false;
        line.keys.pop_front()
    });
    if let Some(key) = passed.flatten() {
        // Sau Enter thì hàng vẫn mở dù đã trống: chữ đầu câu sau cũng không được chung khung hình với nó.
        let enter = key.vk == u32::from(VK_RETURN.0);
        go_on(if enter { FRAMES_MS } else { NEXT_MS });
    }
    true
}

unsafe extern "system" fn on_message(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: đúng tham số Windows đưa cho hàm này.
    if let Some(msg) = unsafe { taken(code, wparam, lparam) } {
        let _ = guard(|| {
            let key = matches!(msg.message, WM_KEYDOWN | WM_SYSKEYDOWN) && is_waiting();
            // Phím không qua bộ gõ, và cũng không phải do ta phát.
            if key
                && msg.wParam.0 != VK_PROCESSED
                && !comes_back(msg.wParam, false)
                && !is_beside(msg.wParam)
                && hold(msg.wParam.0 as u32, msg.lParam)
            {
                msg.message = WM_NULL;
            }
            Ok(())
        });
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// Hẹn lượt sau.
fn go_on(ms: u32) {
    if !wait(ms) {
        drop_all();
    }
}

fn wait(ms: u32) -> bool {
    stop_timer();
    TIMER.set(unsafe { SetTimer(None, 0, ms, Some(tick)) });
    TIMER.get() != 0
}

fn stop_timer() {
    let id = TIMER.take();
    if id != 0 {
        let _ = unsafe { KillTimer(None, id) };
    }
}

/// Bộ gõ sắp rời ứng dụng: trả ngay các phím đang chờ.
pub(crate) fn let_go() {
    stop_timer();
    let focus = unsafe { GetFocus() };
    let line = with_line(Option::take).flatten();
    for key in line
        .into_iter()
        .filter(|l| l.field == focus)
        .flat_map(|l| l.keys)
    {
        send_key(key.vk, key.lparam, key.modifiers, 0);
    }
}

fn drop_all() {
    stop_timer();
    let line = with_line(Option::take);
    drop(line);
}

unsafe extern "system" fn tick(_hwnd: HWND, _msg: u32, id: usize, _time: u32) {
    let _ = guard(|| {
        if TIMER.get() == id {
            advance();
        } else {
            let _ = unsafe { KillTimer(None, id) };
        }
        Ok(())
    });
}

/// Tới lượt phím đầu hàng.
fn advance() {
    stop_timer();
    if queue::is_waiting() {
        let first = with_line(|line| {
            line.as_mut()
                .is_some_and(|l| !std::mem::replace(&mut l.waited, true))
        });
        if first == Some(true) {
            return go_on(LOST_MS);
        }
        trace!("phím chờ sau chữ vừa chốt không tới lượt");
        if let Some((vk, lparam)) = queue::give_up() {
            let key = Held::now(vk, lparam);
            with_line(|line| {
                if let Some(line) = line {
                    line.keys.push_front(key);
                    line.ready = true;
                }
            });
        }
    }
    let focus = unsafe { GetFocus() };
    let top = top_of(focus);
    let turn = with_line(|line| {
        let line = line.as_mut()?;
        line.waited = false;
        // Đã sang cửa sổ khác thì thôi: phím không được rơi vào chỗ lạ.
        if line.field != focus && (focus.is_invalid() || line.top != top) {
            return None;
        }
        line.field = focus;
        if std::mem::take(&mut line.sent) {
            trace!("phím đã phát không thấy quay lại");
            line.keys.pop_front();
        }
        Some((line.state.upgrade()?, line.ready, line.patience > 0))
    });
    let Some((state, ready, patient)) = turn.flatten() else {
        return drop_all();
    };
    if !ready && patient && !takes_keys(&state) {
        with_line(|line| line.iter_mut().for_each(|l| l.patience -= 1));
        return go_on(FRAMES_MS);
    }
    let key = with_line(|line| {
        let line = line.as_mut()?;
        line.ready = false;
        line.keys.pop_front()
    });
    let Some(key) = key.flatten() else {
        return drop_all();
    };
    if ready || !key.replay(&state) {
        let (vk, lparam, modifiers) = (key.vk, key.lparam, key.modifiers);
        let lifted = held_besides(modifiers);
        with_line(|line| {
            if let Some(line) = line {
                line.keys.push_front(key);
                line.sent = true;
                line.lifted = lifted;
            }
        });
        return if send_key(vk, lparam, modifiers, MARK) {
            go_on(LOST_MS);
        } else {
            drop_all();
        };
    }
    // `ready`: phím vừa rồi là Enter kết thúc một từ, `send_later` đã hẹn giờ.
    if with_line(|line| line.as_ref().is_some_and(|l| !l.ready)) == Some(true) {
        go_on(NEXT_MS);
    }
}

/// Ô đang nhận phím có gõ được tiếng Việt không.
fn takes_keys(state: &Shared) -> bool {
    let window = unsafe { GetFocus() };
    let ime = unsafe { ImmGetContext(window) };
    if ime.is_invalid() {
        return false;
    }
    let _ = unsafe { ImmReleaseContext(window, ime) };
    focused_context(state).is_some_and(|ctx| !keyboard_disabled(&ctx))
}
