//! Hàng chờ cho ứng dụng viết bằng winit (egui: ArtCraft…).
//!
//! Enter tới cùng khung hình với chữ vừa chốt thì ứng dụng ấy bỏ mất, nên Enter phải đợi vài khung hình. Trong
//! lúc đó người dùng đã gõ tiếp, hay ứng dụng đang khựng và cả câu sau đã nằm sẵn trong hàng đợi: mọi phím ấy
//! đứng vào hàng, rồi lần lượt được xử lý như vừa bấm. egui còn tắt bộ gõ một khung hình sau khi gửi tin: phím
//! tới đúng lúc ấy không qua bộ gõ, nên phải nhìn cả thông điệp của ứng dụng.
//!
//! Phím vượt lên trước một phím đang chờ ở [`queue`](crate::queue) cũng đứng vào hàng này. Lần đổi V/E cũng vậy: đổi
//! ngay thì các phím bấm trước nó bị xử lý ở chế độ mới.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::Ime::{ImmGetContext, ImmReleaseContext};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, GetKeyboardState, SetKeyboardState, VIRTUAL_KEY, VK_CONTROL, VK_MENU, VK_PACKET,
    VK_RETURN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GA_ROOT, GetAncestor, GetMessageExtraInfo, KillTimer, SetTimer, WM_KEYDOWN,
    WM_NULL, WM_SYSKEYDOWN,
};

use crate::guard;
use crate::lift;
use crate::queue::{self, MessageHook, taken};
use crate::service::{
    Shared, State, focused_context, handle, held, held_besides, holds_toggle, is_beside,
    is_chromium, keyboard_disabled, send_key, toggle_mode, toggle_now, type_char, type_through,
};
use crate::trace::trace;

/// Đủ cho hai, ba khung hình ở màn hình 60 Hz mà tay chưa thấy trễ.
const FRAMES_MS: u32 = 50;
/// Giữa hai phím đang chờ: chỉ cần ứng dụng nhận xong phím trước.
const NEXT_MS: u32 = 10;
/// Trang web vừa hết khựng còn làm dồn các việc cũ, trong đó có gán lại chữ: trả phím ra thưa như tay gõ thì mới thấy được
/// từ bị nó phá.
const CALM_MS: u32 = 30;
/// Khựng từ chừng ấy mới tính, và chỉ cho vài phím đầu.
const STALLED: Duration = Duration::from_millis(100);
const CALM_KEYS: u32 = 8;
/// Phím đã phát mà không thấy quay lại thì đi tiếp, đừng giữ bàn phím mãi.
const LOST_MS: u32 = 300;
/// Gửi tin xong ứng dụng tắt rồi bật lại bộ gõ ở ô nhập: đợi chừng ấy lần [`FRAMES_MS`], quá nữa là nó tắt hẳn.
const CLOSED_TURNS: u32 = 8;
/// Trang web khựng thì xoá lùi có khi mất vài trăm ms. Lâu hơn nữa thì gõ tiếp như thường.
pub(crate) const BEHIND: Duration = Duration::from_millis(500);
/// Nhận ra phím do chính mình phát.
const MARK: usize = 0x5068_4D6F;

/// Theo thứ tự của [`held`].
const MODIFIERS: [VIRTUAL_KEY; 3] = [VK_CONTROL, VK_SHIFT, VK_MENU];

/// Phím này đã qua bộ gõ.
const VK_PROCESSED: usize = 0xE5;

/// Một việc trong hàng.
enum Turn {
    Key(Held),
    /// Đổi V/E, và lúc bấm (mili giây).
    Toggle(u64),
}

/// Một phím và bàn phím đúng lúc bấm nó.
struct Held {
    vk: u32,
    lparam: LPARAM,
    keyboard: Box<[u8; 256]>,
    modifiers: [bool; 3],
}

impl Held {
    fn now(vk: u32, lparam: LPARAM) -> Self {
        let mut keyboard = Box::new([0; 256]);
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
        self.with_keyboard(|| {
            let ctx = focused_context(state);
            handle(state, ctx.as_ref(), self.vk, self.lparam)
        })
    }

    /// Làm việc với bàn phím đúng như lúc bấm phím này.
    fn with_keyboard<T>(&self, work: impl FnOnce() -> T) -> T {
        let mut current = [0; 256];
        let known = unsafe { GetKeyboardState(&mut current) }.is_ok()
            && unsafe { SetKeyboardState(&self.keyboard) }.is_ok();
        let done = work();
        if known {
            let _ = unsafe { SetKeyboardState(&current) };
        }
        done
    }
}

struct Line {
    field: HWND,
    /// Cửa sổ chứa ô ấy: Tab đưa con trỏ sang ô khác cùng cửa sổ thì các phím sau vẫn là của người dùng ở đó.
    top: HWND,
    /// Không giữ `state` sống: luồng có thể kết thúc giữa lúc đang chờ.
    state: Weak<RefCell<State>>,
    turns: VecDeque<Turn>,
    /// Phím đầu hàng thuộc về ứng dụng, không qua bộ gõ nữa.
    ready: bool,
    /// Phím đó đã phát, đang đợi nó tới nơi.
    sent: bool,
    /// Phím đã phát mà bộ gõ lại tự chèn luôn (xem [`type_now`]): nó tới nơi thì bỏ.
    typed: Option<u32>,
    /// Phím bổ trợ người dùng đang giữ mà [`send_key`] tạm nhả ra để phát phím đầu hàng. Windows hứa không để phím
    /// khác chen vào giữa một lần phát, nhưng máy có phần mềm nghe bàn phím thì vẫn chen: "D" thành "d".
    lifted: [bool; 3],
    /// Số lượt còn chịu đợi ô nhập nhận lại tiếng Việt.
    patience: u32,
    /// Phím đầu hàng đã phải phát lại vì bị gộp (xem [`pull_apart`]).
    split: bool,
    /// Đã đợi [`queue`](crate::queue) đủ lâu.
    waited: bool,
    /// Ứng dụng chưa xoá xong từ lúc này.
    behind: Option<Instant>,
    /// Ứng dụng vừa hết khựng: chừng ấy phím nữa trả ra thưa hơn (xem [`CALM_MS`]).
    calm: u32,
    _hook: Option<MessageHook>,
}

impl Line {
    fn new(state: &Shared, hook: Option<MessageHook>) -> Self {
        let field = unsafe { GetFocus() };
        Self {
            field,
            top: top_of(field),
            state: Rc::downgrade(state),
            turns: VecDeque::new(),
            ready: false,
            sent: false,
            typed: None,
            lifted: [false; 3],
            patience: 0,
            split: false,
            waited: false,
            behind: None,
            calm: 0,
            _hook: hook,
        }
    }

    /// Phím đầu hàng, nếu việc đầu hàng là một phím.
    fn first(&self) -> Option<&Held> {
        match self.turns.front()? {
            Turn::Key(key) => Some(key),
            Turn::Toggle(_) => None,
        }
    }

    fn take_first(&mut self) -> Option<Held> {
        self.first()?;
        match self.turns.pop_front()? {
            Turn::Key(key) => Some(key),
            Turn::Toggle(_) => None,
        }
    }

    fn put_first(&mut self, key: Held) {
        self.turns.push_front(Turn::Key(key));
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
    /// Đang gõ gấp (xem [`type_now`]): không phím nào được đợi.
    static HURRY: Cell<bool> = const { Cell::new(false) };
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
        line.put_first(key);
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
    if HURRY.get() {
        return false;
    }
    let key = Held::now(vk, lparam);
    let browser = !is_waiting() && focused_context(state).is_some_and(|ctx| is_chromium(&ctx));
    let hook = if browser {
        MessageHook::new(Some(on_packet))
    } else {
        None
    };
    let put = with_line(|line| {
        let line = line.get_or_insert_with(|| Line::new(state, hook));
        if line.behind.get_or_insert_with(Instant::now).elapsed() > BEHIND {
            return false;
        }
        line.put_first(key);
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

/// Ứng dụng còn cất phím bấm trước `vk` (xem [`backlog`](crate::backlog)): lát nữa xử lý lại nó, trước mọi phím
/// đang chờ. Nhịp hẹn giờ của hàng này và của `backlog` cùng tới khi ứng dụng rảnh nên không phải đặt hạn.
pub(crate) fn wait_for_keys(state: &Shared, vk: u32, lparam: LPARAM) -> bool {
    if HURRY.get() {
        return false;
    }
    let key = Held::now(vk, lparam);
    let put = with_line(|line| {
        let line = line.get_or_insert_with(|| Line::new(state, None));
        line.put_first(key);
        line.ready = false;
        line.sent = false;
    });
    trace!("đợi ứng dụng xử lý phím trước: {}", put.is_some());
    if put.is_none() {
        return false;
    }
    if wait(NEXT_MS) {
        return true;
    }
    // Phím này được xử lý ngay, không còn ai trong hàng.
    drop_all();
    false
}

/// Một ký tự do phần mềm khác bơm vào đang tới (`VK_PACKET`). Nó không đứng vào hàng được vì không biết nó là chữ
/// gì, nên gõ xong ngay mọi phím đang chờ để nó khỏi vượt lên trước.
fn type_now(state: &Shared) {
    // Phím đầu hàng đã phát thì còn nằm sau ký tự kia trong hàng đợi của Windows: chèn luôn, lát nữa bỏ nó.
    let sent = with_line(|line| line.as_mut().filter(|l| l.sent)?.take_first());
    if let Some(key) = sent.flatten() {
        let typed = key.with_keyboard(|| type_char(state, key.vk, key.lparam));
        with_line(|line| {
            if let Some(line) = line {
                if typed {
                    line.sent = false;
                    line.typed = Some(key.vk);
                } else {
                    line.put_first(key);
                }
            }
        });
        if !typed {
            return;
        }
    }
    let turns = with_line(|line| {
        let turns = line.as_mut().map(|l| std::mem::take(&mut l.turns));
        // Còn phải bỏ phím đã phát thì hàng vẫn mở, hẹn giờ lúc phát sẽ đóng nó.
        let done = line.take_if(|l| l.typed.is_none());
        (turns, done)
    });
    let Some((Some(turns), done)) = turns else {
        return;
    };
    if done.is_some() {
        stop_timer();
    }
    trace!("gõ gấp {} phím đang chờ", turns.len());
    let _hurry = Hurry::new();
    let mut late = false;
    for turn in turns {
        let key = match turn {
            Turn::Key(key) => key,
            Turn::Toggle(at) => {
                toggle_now(state, focused_context(state).as_ref(), at);
                continue;
            }
        };
        // Sau một phím phải phát lại (Enter, mũi tên…) thì các phím sau cũng phải đi đường ấy.
        late = late || !key.with_keyboard(|| type_through(state, key.vk, key.lparam));
        if late {
            send_key(key.vk, key.lparam, key.modifiers, 0);
        }
    }
}

/// Phím này đã phát, nhưng bộ gõ đã tự chèn ký tự của nó rồi.
fn is_typed(key: WPARAM) -> bool {
    let typed = with_line(|line| {
        let line = line
            .as_mut()
            .filter(|l| l.typed.is_some_and(|vk| vk as usize == key.0))?;
        (unsafe { GetMessageExtraInfo() }.0 as usize == MARK).then(|| line.typed = None)
    });
    typed.flatten().is_some()
}

struct Hurry;

impl Hurry {
    fn new() -> Self {
        HURRY.set(true);
        Self
    }
}

impl Drop for Hurry {
    fn drop(&mut self) {
        HURRY.set(false);
    }
}

/// Phím đang xử lý không phải đợi nữa: lần sau có phải đợi thì tính giờ lại từ đầu.
pub(crate) fn caught_up() {
    with_line(|line| {
        let line = line.as_mut()?;
        let since = line.behind.take()?;
        if since.elapsed() >= STALLED {
            line.calm = CALM_KEYS;
        }
        Some(())
    });
}

/// Phím bổ trợ thứ `index` tạm nhả ra để phát lại một phím đã được bấm lại: từ đây luồng lại thấy đúng nó.
pub(crate) fn held_again(index: usize) {
    with_line(|line| {
        let lifted = line.as_mut()?.lifted.get_mut(index)?;
        *lifted = false;
        Some(())
    });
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
            line.turns.push_back(Turn::Key(key));
        })
    })
    .flatten()
    .is_some()
}

/// Vừa bấm đổi V/E lúc `at`: còn ai trong hàng thì đứng sau họ. `false`: không có hàng, cứ đổi ngay.
pub(crate) fn toggle_later(at: u64) -> bool {
    with_line(|line| {
        line.as_mut()
            .map(|line| line.turns.push_back(Turn::Toggle(at)))
    })
    .flatten()
    .is_some()
}

/// Sự kiện phím đang tới không phải do người dùng: phím phát lại, hay phím bổ trợ đi kèm nó. `asking`: xem
/// [`comes_back`], dấu có khi là của phím trước nên chỉ tin khi hàng còn mở.
pub(crate) fn is_ours(asking: bool) -> bool {
    let mark = unsafe { GetMessageExtraInfo() }.0 as usize;
    (mark == MARK || mark == lift::MARK) && (!asking || is_waiting())
}

/// Phím do [`tick`] phát tới cùng lúc với chính phím ấy người dùng vừa bấm: Windows gộp cả hai thành một lần bấm, mà
/// Chrome chỉ tính là một, nên xoá lùi ba lần còn hai. Giữ cả lại rồi phát từng phím. Chỉ làm một lần cho mỗi phím:
/// ứng dụng khựng mà người dùng giữ lì phím thì lần nào cũng gộp.
pub(crate) fn pull_apart(key: WPARAM, lparam: LPARAM, asking: bool) -> bool {
    let times = lparam.0 & 0xffff;
    if times < 2 {
        return false;
    }
    let single = LPARAM(lparam.0 & !0xffff | 1);
    let done = with_line(|line| {
        let line = line.as_mut().filter(|l| l.sent && !l.split)?;
        line.first().filter(|k| k.vk as usize == key.0)?;
        if !asking {
            line.sent = false;
            line.ready = true;
            line.split = true;
            for _ in 1..times {
                let key = Held::now(key.0 as u32, single);
                line.turns.push_back(Turn::Key(key));
            }
        }
        Some(())
    });
    let apart = done.flatten().is_some();
    if apart && !asking {
        trace!("phím phát lại bị gộp với phím vừa bấm: {times}");
        go_on(NEXT_MS);
    }
    apart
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
                .and_then(Line::first)
                .is_some_and(|k| k.vk as usize == key.0)
        });
        if expected != Some(true) {
            return false;
        }
        PASSED.set(key.0);
    } else if !is_ours(false) {
        return false;
    }
    if is_beside(key) {
        // Phím bổ trợ đi kèm.
        return true;
    }
    let passed = with_line(|line| {
        let line = line.as_mut().filter(|l| l.sent)?;
        line.sent = false;
        line.split = false;
        line.take_first()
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

/// Chromium tự chèn ký tự do phần mềm khác bơm vào mà không cho bộ gõ biết, nên phải nhìn thông điệp của nó.
unsafe extern "system" fn on_packet(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: đúng tham số Windows đưa cho hàm này.
    if let Some(msg) = unsafe { taken(code, wparam, lparam) } {
        let _ = guard(|| {
            if msg.message != WM_KEYDOWN {
                return Ok(());
            }
            if is_typed(msg.wParam) {
                msg.message = WM_NULL;
                go_on(NEXT_MS);
                return Ok(());
            }
            let state = with_line(|line| line.as_ref().and_then(|l| l.state.upgrade()));
            let packet = msg.wParam.0 == usize::from(VK_PACKET.0);
            if let Some(state) = state.flatten().filter(|_| packet) {
                type_now(&state);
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
    for turn in line
        .into_iter()
        .filter(|l| l.field == focus)
        .flat_map(|l| l.turns)
    {
        if let Turn::Key(key) = turn {
            send_key(key.vk, key.lparam, key.modifiers, 0);
        }
    }
}

/// Các phím còn trong hàng thì bỏ. Người dùng đã bấm đổi V/E thì vẫn phải đổi, hai lần là như cũ.
fn drop_all() {
    stop_timer();
    let Some(line) = with_line(Option::take).flatten() else {
        return;
    };
    let is_toggle = |turn: &&Turn| matches!(turn, Turn::Toggle(_));
    if line.turns.iter().filter(is_toggle).count() % 2 == 1
        && let Some(state) = line.state.upgrade()
    {
        toggle_mode(&state, None);
    }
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
                    line.put_first(key);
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
            line.split = false;
            line.take_first();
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
    let turn = with_line(|line| {
        let line = line.as_mut()?;
        line.ready = false;
        line.turns.pop_front()
    });
    let key = match turn.flatten() {
        Some(Turn::Key(key)) => key,
        Some(Turn::Toggle(at)) => {
            toggle_now(&state, focused_context(&state).as_ref(), at);
            return go_on(NEXT_MS);
        }
        None => return drop_all(),
    };
    if ready || !key.replay(&state) {
        let (vk, lparam, modifiers) = (key.vk, key.lparam, key.modifiers);
        let lifted = held_besides(modifiers);
        // Tạm nhả các phím ấy lúc này thì trông như vừa bấm xong phím tắt đổi V/E.
        if lifted.contains(&true) && holds_toggle(&state) {
            with_line(|line| {
                if let Some(line) = line {
                    line.put_first(key);
                    line.ready = true;
                }
            });
            return go_on(NEXT_MS);
        }
        with_line(|line| {
            if let Some(line) = line {
                line.put_first(key);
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
    let calm = with_line(|line| {
        let line = line.as_mut().filter(|l| !l.ready)?;
        let calm = line.calm > 0;
        line.calm = line.calm.saturating_sub(1);
        Some(calm)
    });
    if let Some(calm) = calm.flatten() {
        go_on(if calm { CALM_MS } else { NEXT_MS });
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
