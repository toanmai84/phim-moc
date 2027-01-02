//! Text service: nhận phím từ TSF, chạy engine, cập nhật chữ đang gõ (composition).
//!
//! Quy tắc an toàn:
//! - Chỉ "ăn" phím khi đang có ô nhập văn bản, không bị ứng dụng tắt bàn phím,
//!   không giữ Ctrl/Alt/Win, đang ở chế độ tiếng Việt, và phím thuộc từ đang gõ.
//!   Còn lại cho phím đi thẳng.
//! - Composition luôn gắn với đúng context đã tạo ra nó: đổi ô nhập, đổi bộ gõ thì
//!   chốt composition cũ trên context cũ, không bao giờ dùng nhầm sang ô mới.
//! - Không giữ `borrow` của `RefCell` khi gọi lại vào TSF (edit session có thể chạy ngay).
//! - Mọi điểm vào đều qua [`crate::guard`] để panic không làm chết ứng dụng.
//! - Trạng thái gắn với luồng STA qua [`ThreadBound`].
//! - Không đọc/ghi file, registry hay mạng khi gõ chữ (registry chỉ dùng lúc kích hoạt,
//!   nhận focus và đổi cài đặt); không ghi log nội dung phím.

use std::cell::{Cell, RefCell};
use std::mem::ManuallyDrop;
use std::rc::Rc;
use std::time::{Duration, Instant};

use phimmoc_config::{self as settings, ToggleKey};
use phimmoc_engine::{
    Earlier, Engine, Extent, InputMethod, MAX_MACRO_NAME, MAX_WORD_KEYS, Macros, Options, Rescue,
    Rescuer, Symbols, ToneStyle, convert, ends_macro, fill_time, glues_word, is_function_name,
};
use windows::Win32::Foundation::{E_FAIL, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Globalization::{CP_UTF8, GetACP};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::SystemInformation::{GetLocalTime, GetTickCount, GetTickCount64};
use windows::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId};
use windows::Win32::System::Variant::VT_I4;
use windows::Win32::UI::Input::Ime::{
    CFS_DEFAULT, COMPOSITIONFORM, GCS_RESULTSTR, ImmGetCompositionWindow, ImmGetContext,
    ImmGetDefaultIMEWnd, ImmReleaseContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetDoubleClickTime, GetFocus, GetKeyState, GetKeyboardState, INPUT, INPUT_0,
    INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
    SendInput, ToUnicode, VIRTUAL_KEY, VK_BACK, VK_CAPITAL, VK_CONTROL, VK_ESCAPE, VK_LCONTROL,
    VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MEDIA_PLAY_PAUSE, VK_MENU, VK_NUMLOCK, VK_NUMPAD0, VK_NUMPAD9,
    VK_OEM_2, VK_PACKET, VK_RCONTROL, VK_RETURN, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SCROLL, VK_SHIFT,
    VK_TAB, VK_VOLUME_MUTE,
};
use windows::Win32::UI::TextServices::*;
use windows::Win32::UI::WindowsAndMessaging::{
    CWPSTRUCT, CallNextHookEx, ES_PASSWORD, GUITHREADINFO, GWL_STYLE, GetClassNameW,
    GetGUIThreadInfo, GetMessageExtraInfo, GetMessageTime, GetWindowLongW,
    GetWindowThreadProcessId, IsWindowUnicode, KillTimer, SendMessageW, SetTimer,
    SetWindowsHookExW, UNICODE_NOCHAR, UnhookWindowsHookEx, WH_CALLWNDPROC, WM_IME_COMPOSITION,
    WM_IME_ENDCOMPOSITION, WM_IME_STARTCOMPOSITION, WM_UNICHAR,
};
use windows::core::{BOOL, GUID, HRESULT, IUnknown, Interface, Ref, Result, implement};

use crate::behind::Behind;
use crate::capital::{self, Act, Capitals};
use crate::chord::{self, ChordPoll, Mods, PollStep, ToggleChord};
use crate::grid::{self, Opening};
use crate::thread::ThreadBound;
use crate::trace::trace;
use crate::{
    altkey, backlog, behind, bubble, click, coding, direct, guard, langbar, late, launch, lift,
    pause, queue, rescue, tk, unsaved, wheel,
};

/// Dấu của lần nhả thêm (xem [`is_extra_up`]).
const EXTRA_UP: usize = 0x5068_4D71;
const POLL_MS: u32 = 10;

thread_local! {
    /// Text service của luồng đang chạy bộ đếm giờ (hàm hẹn giờ không mang theo dữ liệu).
    static POLLING: RefCell<std::rc::Weak<RefCell<State>>> = const { RefCell::new(std::rc::Weak::new()) };
}

fn start_poll(state: &Shared) {
    if state.borrow().poll_timer != 0 {
        return;
    }
    let id = unsafe { SetTimer(None, 0, POLL_MS, Some(poll_tick)) };
    if id != 0 {
        let is_chord = {
            let mut s = state.borrow_mut();
            s.poll_timer = id;
            s.poll = ChordPoll::default();
            s.first_repeat = wheel::first_repeat();
            s.toggle_key.is_chord()
        };
        if is_chord {
            wheel::watch(state);
        }
        POLLING.with(|p| *p.borrow_mut() = Rc::downgrade(state));
    }
}

fn stop_poll(state: &Shared) {
    wheel::stop();
    let id = {
        let mut s = state.borrow_mut();
        s.poll = ChordPoll::default();
        s.preserved_down = false;
        std::mem::take(&mut s.poll_timer)
    };
    if id != 0 {
        unsafe {
            let _ = KillTimer(None, id);
        }
    }
}

unsafe extern "system" fn poll_tick(_hwnd: HWND, _msg: u32, id: usize, _time: u32) {
    let _ = guard(|| {
        let state = POLLING.with(|p| p.borrow().upgrade());
        let Some(state) = state.filter(|s| s.borrow().poll_timer == id) else {
            unsafe {
                let _ = KillTimer(None, id);
            }
            return Ok(());
        };
        let down = |vk: u16| unsafe { GetAsyncKeyState(i32::from(vk)) } < 0;
        let key = state.borrow().toggle_key;
        if state.borrow().preserved_down {
            if !down(u16::from(key.key)) {
                stop_poll(&state);
            }
            return Ok(());
        }
        let wanted = Mods::of(key);
        let held = wanted.and(Mods {
            ctrl: down(VK_CONTROL.0),
            alt: down(VK_MENU.0),
            shift: down(VK_SHIFT.0),
            win: false,
        });
        let other = chord::BESIDE.iter().any(|vk| {
            let own = Mods::key(u32::from(vk.0)).and(wanted).any();
            !own && down(vk.0)
        });
        let now = unsafe { GetTickCount64() };
        // Hỏi trước đã: mỗi nhịp phải nhớ lại lần nhập cuối.
        let rolled = wheel::rolled_elsewhere();
        let step = {
            let mut s = state.borrow_mut();
            let first_repeat = s.first_repeat;
            s.poll
                .saw_unknown_input(rolled, first_repeat, held, other, key, now);
            let refused = s.poll.refuses();
            let step = s.poll.step(held, other, key, now);
            // Phím đã thả thật mà thông điệp thả phím chưa tới: kết luận ở đây rồi thì lúc nó tới không đổi nữa.
            if step == PollStep::Done && refused || matches!(step, PollStep::Fire(_)) {
                s.toggle.cancel();
            }
            step
        };
        if step != PollStep::Continue {
            stop_poll(&state);
            trace!("poll {step:?}");
            if let PollStep::Fire(times) = step {
                (0..times.min(2)).for_each(|_| toggle_by_hand(&state, None));
            }
        }
        Ok(())
    });
}

/// Phím `vk` vừa được bấm. Đang giữ đủ phím tắt chỉ gồm phím bổ trợ thì đó là phím tắt của ứng dụng (Ctrl+Shift+T),
/// không phải đổi V/E. TSF đưa phím tới ([`track_down`]); có ứng dụng không đưa, thì thấy ở thông điệp phím mà luồng
/// này lấy ra ([`wheel`]).
///
/// Ứng dụng khựng thì phím gõ trước phím tắt tới muộn, đúng lúc bàn phím thật đang giữ đủ phím tắt. `after`: các phím của
/// phím tắt đã tới trước phím này. `typed_at`: lúc bấm phím này (mili giây, như `GetMessageTime`).
pub(crate) fn other_key_pressed(state: &Shared, vk: u32, after: bool, typed_at: u32) {
    let Ok(mut s) = state.try_borrow_mut() else {
        return;
    };
    let wanted = Mods::of(s.toggle_key);
    let other = !Mods::key(vk).and(wanted).any() && !chord::is_mask(vk);
    let all = |mods: Mods| mods.and(wanted) == wanted;
    // Phím bấm từ lâu thì bàn phím thật lúc này không nói gì về lúc đó, chỉ tin trạng thái phím của luồng.
    let just_typed = (unsafe { GetTickCount() }.wrapping_sub(typed_at) as i32) < JUST_MS;
    let held = || after || all(mods_heard()) || just_typed && all(mods_now());
    // Bộ dò không chạy thì không ai xoá dấu này.
    if other && s.poll_timer != 0 && held() {
        s.poll.spoil();
    }
}

/// Xem [`other_key_pressed`]. Không ai gõ một chữ rồi bấm xong cả hai phím của phím tắt nhanh thế này.
const JUST_MS: i32 = 50;

/// Các phím bổ trợ đang giữ theo những thông điệp mà luồng này đã lấy ra.
fn mods_heard() -> Mods {
    Mods {
        ctrl: is_down(VK_CONTROL.0),
        alt: is_down(VK_MENU.0),
        shift: is_down(VK_SHIFT.0),
        win: is_down(VK_LWIN.0) || is_down(VK_RWIN.0),
    }
}

/// Các phím bổ trợ đang giữ.
fn mods_now() -> Mods {
    Mods {
        ctrl: modifier_down(VK_CONTROL.0),
        alt: modifier_down(VK_MENU.0),
        shift: modifier_down(VK_SHIFT.0),
        win: modifier_down(VK_LWIN.0) || modifier_down(VK_RWIN.0),
    }
}

pub(crate) fn is_repeat(lparam: LPARAM) -> bool {
    (lparam.0 >> 30) & 1 == 1
}

/// Một từ trong văn bản của ứng dụng. Ứng dụng đang bận thì các lần sửa phải xếp hàng, và lúc tới
/// lượt, người dùng có thể đã sang từ khác: mỗi lần sửa giữ đúng từ của nó, không hỏi "từ hiện tại".
#[derive(Default)]
struct Word {
    composition: RefCell<Option<ITfComposition>>,
    /// Ô chứa từ này.
    context: RefCell<Option<ITfContext>>,
    /// Chữ đã ghi vào composition ở lần sửa gần nhất.
    shown: RefCell<String>,
    /// Mọi dạng của từ đã ghi vào ô, theo thứ tự (xem [`Settled::repeated`]).
    forms: RefCell<Vec<String>>,
    /// Số lần sửa đã xin.
    asked: Cell<u32>,
    /// Cửa sổ Tk chứa từ này: chữ chốt phải gửi theo cách riêng (xem [`tk`]).
    tk: Cell<Option<HWND>>,
    /// Đã sang từ khác: lần sửa cuối cùng phải chốt luôn, không để composition treo.
    left: Cell<bool>,
    /// Trang web phá vùng ghép (xem [`torn`]): chốt sau mỗi phím, phím sau lại mở đúng đoạn đó.
    bare: Cell<bool>,
    /// Phím vừa rồi chỉ nối thêm chính nó vào từ: ô phá vùng ghép thì để trang tự gõ phím ấy.
    native: Cell<bool>,
    /// Bộ gõ vừa tự viết hoa chữ đầu của từ.
    raised: Cell<bool>,
    /// Lần sửa vừa rồi đã nhường như thế, không ghi gì.
    left_to_page: Cell<bool>,
    /// Bộ gõ tự ghi từ này lần gần nhất lúc nào.
    wrote: Cell<Option<Instant>>,
    /// Trang đang điền sẵn gợi ý sau từ này: xoá lùi chỉ bỏ phần gợi ý.
    tip: Cell<bool>,
    /// Phím gốc của từ trước những lần xoá lùi để trang tự làm mà chưa thấy kết quả: gợi ý bật ra đúng lúc ấy thì trang
    /// chỉ bỏ gợi ý, từ còn nguyên.
    erased: RefCell<Option<String>>,
    /// Chữ đứng trước từ này lúc bắt đầu gõ.
    before: RefCell<String>,
    /// Chỗ của từ trên màn hình lúc có phím gần nhất (trái, phải), và chữ của nó lúc ấy.
    place: RefCell<Option<(i32, i32, String)>>,
    /// Trang đã nhân đôi từ: những chữ có thể đang nằm trong ô (khả năng nhất đứng đầu), đợi ứng dụng báo lại
    /// để thay bằng từ đúng.
    doubled: RefCell<Option<[String; 3]>>,
    /// Từ đã chốt trước từ này, chỉ gửi ở đây để được thả cùng lúc (xem [`State::leave_word`]).
    past: RefCell<Option<Settled>>,
}

#[derive(Default)]
pub(crate) struct State {
    pub(crate) thread_mgr: Option<ITfThreadMgr>,
    pub(crate) client_id: u32,
    key_sink_advised: bool,
    /// Mã đăng ký của [`FocusSink`].
    focus_cookie: Option<u32>,
    /// Phím tắt đổi V/E đang chọn.
    pub(crate) toggle_key: ToggleKey,
    /// Phím tắt có Alt đã đăng ký với TSF (xem [`altkey`]), và nó còn đang được giữ.
    pub(crate) preserved: Option<TF_PRESERVEDKEY>,
    preserved_down: bool,
    /// Vừa trả lời Windows là sẽ nhận phím này, vì nó phải đứng sau phím đang chờ.
    asked_to_wait: bool,
    toggle: ToggleChord,
    pub(crate) poll: ChordPoll,
    /// Giữ phím bao lâu thì Windows cho nó tự lặp (mili giây).
    first_repeat: u64,
    /// Mã bộ đếm giờ của `poll` (0: không chạy).
    poll_timer: usize,
    /// Lúc bấm phím hay nút đổi V/E lần trước, nếu từ đó chưa có phím nào khác (mili giây).
    pub(crate) toggled_at: Option<u64>,
    /// Bấm hai lần liền thì chữa câu vừa gõ.
    twice_rescues: bool,
    /// Hiện phím gỗ V/E cạnh con trỏ mỗi khi đổi.
    show_mode: bool,
    pub(crate) rescuer: Rescuer,
    /// Đã nhờ chữa câu mà ứng dụng còn bận, từ lúc nào (xem [`rescue`]).
    pub(crate) rescue_asked: Option<Instant>,
    /// Chế độ tiếng Anh: không biến đổi phím nào. Mỗi ứng dụng nhớ riêng (`settings`).
    pub(crate) english: bool,
    /// Người dùng cho bỏ dấu cả ở ô mật khẩu.
    vietnamese_in_password: bool,
    /// Esc bỏ hết dấu của từ đang gõ.
    esc_undoes_marks: bool,
    /// Tự viết hoa đầu câu.
    pub(crate) capitals: Capitals,
    /// Lần hỏi gần nhất, ô đang gõ là loại nào.
    purpose: Purpose,
    pub(crate) engine: Engine,
    /// Chữ đang nằm trong composition (có thể dài hơn từ của engine khi tràn).
    pub(crate) composed: String,
    /// Người dùng tắt gõ tắt: `macros` để trống.
    no_macros: bool,
    /// Bảng gõ tắt và dấu thời gian của nó trong registry.
    macros: Macros,
    macros_stamp: u64,
    /// Các chữ tắt có dấu câu hay chữ số, tìm trong chữ đứng trước con trỏ.
    symbols: Symbols,
    /// Chữ đứng ngay trước từ đang gõ, đủ dài cho một chữ tắt trong `symbols`.
    ahead: String,
    /// Từ đang gõ dính liền chữ đứng trước (`vnexpress.vn`): không phải gõ tắt.
    glued: bool,
    /// Từ đang gõ đứng ở chỗ của tên hàm nếu nó kết thúc bằng "(" (`=if(`).
    function_place: bool,
    /// Ký tự của phím gần nhất không thuộc từ nào (dấu cách, dấu chấm…), cho ô không đọc
    /// được chữ đứng trước con trỏ (Windows Terminal, ô Win32 cũ).
    pub(crate) last_char: Option<char>,
    /// Ô nhận `last_char` (chỉ để so, không dùng làm con trỏ).
    pub(crate) last_field: (usize, usize),
    /// Chữ đứng trước cần sửa ngay khi chốt xong từ này, và ký tự của phím kết thúc từ.
    fix: Option<(Fix, char)>,
    /// Từ vừa chốt đã được kể cho engine, để hiểu các từ sau dù ứng dụng không cho đọc lại chữ.
    told: bool,
    /// Ứng dụng này đã từng cho đọc chữ đứng trước: không cần `last_char` nữa.
    pub(crate) reads_text: bool,
    /// Phím gốc của từ vừa chốt bằng dấu cách hoặc dấu câu, để quay lại sửa được.
    pub(crate) recent: Option<String>,
    /// Phím gần nhất là xoá lùi: phím chữ tiếp theo có thể đang sửa từ `recent`.
    pub(crate) went_back: bool,
    /// Từ đang gõ vừa bị ứng dụng tự chốt (`recent` là từ đó), lúc nào: phím chữ tiếp theo gõ tiếp nó.
    cut_short: Option<Instant>,
    /// Ứng dụng đã kịp xoá những gì người dùng xoá chưa.
    pub(crate) behind: Behind,
    /// Chữ vừa đi thẳng tới một bảng, có khi là để mở một ô của nó.
    pub(crate) opening: Opening,
    /// Dấu câu vừa rồi được chốt cùng từ (xem `goes_along`), lúc nào (mili giây).
    along: bool,
    along_at: u64,
    /// Phần của từ đang gõ nằm trong văn bản của ứng dụng.
    word: Rc<Word>,
    /// Từ gần nhất gõ trong ô mà trang phá vùng ghép (xem [`torn`]): còn thấy nó thì vẫn là ô ấy.
    bare_word: Option<String>,
    /// Từ vừa chốt, để biết trang có làm nó vào ô hai lần không (xem [`Settled::repeated`]).
    settled: Option<Settled>,
    /// Phím vừa chốt từ còn bị giữ để xem lại từ ấy (xem [`may_be_filled`]), hay đợi trang gán lại chữ (xem
    /// [`must_rewrite`]), từ lúc nào.
    checking: Option<(u32, Instant)>,
    /// Lúc thả cho ứng dụng dấu cách, dấu câu kết thúc từ (xem [`is_shown`]).
    released: Option<Instant>,
    /// Số lần liền đợi hụt ký tự ấy.
    unseen: u32,
    /// Nút V/E đã thêm vào khay ngôn ngữ.
    langbar_item: Option<ITfLangBarItemButton>,
    /// Lúc xử lý phím gần nhất (xem [`is_settled`]).
    touched: Option<Instant>,
    /// Sink để báo khay ngôn ngữ vẽ lại nút.
    pub(crate) langbar_sink: Option<ITfLangBarItemSink>,
}

impl State {
    /// Bắt đầu một từ mới. Trả lại từ cũ để người gọi thả sau khi đã trả `borrow`: việc thả đối
    /// tượng COM có thể gọi ngược vào đây.
    #[must_use]
    fn leave_word(&mut self) -> Rc<Word> {
        self.engine.reset();
        if !std::mem::take(&mut self.told) {
            self.engine.forget_sentence();
        }
        let text = std::mem::take(&mut self.composed);
        click::stop();
        let old = std::mem::take(&mut self.word);
        let (bare, any) = (old.bare.get(), !text.is_empty());
        let settled = (any && !bare).then(|| {
            let mut forms = old.forms.take();
            let shown = old.shown.borrow().clone();
            if forms.last() != Some(&shown) {
                forms.push(shown);
            }
            Settled {
                context: old.context.borrow().clone(),
                before: old.before.take(),
                forms,
                text: text.clone(),
                seen: None,
            }
        });
        // Từ chốt trước đó cũng giữ một đối tượng COM: không thả ở đây.
        old.past
            .replace(std::mem::replace(&mut self.settled, settled));
        if any && bare {
            self.bare_word = Some(text);
        }
        old.left.set(true);
        old
    }

    fn remember_ahead(&mut self, before: &str) {
        self.behind.stands_after(before);
        self.ahead.clear();
        if !self.symbols.is_empty() {
            let skipped = before.chars().count().saturating_sub(MAX_MACRO_NAME);
            self.ahead.extend(before.chars().skip(skipped));
        }
    }

    fn composition(&self) -> Option<ITfComposition> {
        self.word.composition.borrow().clone()
    }

    /// `text`: chữ đứng trước con trỏ; xem [`Rescuer::rescue`].
    pub(crate) fn rescue(&mut self, text: &str, extent: Extent) -> Option<Rescue> {
        self.rescuer.rescue(text, extent, self.engine.options())
    }

    /// Đã thay chữ trong ô nhập xong.
    pub(crate) fn rescued(&mut self, rescue: &Rescue) {
        self.engine.heed(rescue);
        self.recent = None;
        self.last_char = None;
    }
}

pub(crate) type Shared = Rc<RefCell<State>>;

#[implement(ITfTextInputProcessorEx, ITfTextInputProcessor)]
pub struct TextService {
    state: ThreadBound<Shared>,
}

impl TextService {
    pub fn new() -> Self {
        Self {
            state: ThreadBound::new(Rc::default()),
        }
    }
}

impl Default for TextService {
    fn default() -> Self {
        Self::new()
    }
}

impl ITfTextInputProcessor_Impl for TextService_Impl {
    fn Activate(&self, ptim: Ref<ITfThreadMgr>, tid: u32) -> Result<()> {
        self.ActivateEx(ptim, tid, 0)
    }

    fn Deactivate(&self) -> Result<()> {
        guard(|| {
            let state = self.state.get()?;
            // Chốt chữ đang gõ trước khi gỡ, để ứng dụng không giữ composition treo.
            end_composition_async(state);
            let (thread_mgr, tid, advised, item, focus) = {
                let mut s = state.borrow_mut();
                (
                    s.thread_mgr.take(),
                    s.client_id,
                    std::mem::take(&mut s.key_sink_advised),
                    s.langbar_item.take(),
                    s.focus_cookie.take(),
                )
            };
            // Gỡ nút trước (TSF sẽ tự gọi UnadviseSink), rồi mới bỏ sink còn sót: để khay
            // ngôn ngữ không giữ lại một nút đã chết.
            if let (Some(tm), Some(item)) = (&thread_mgr, item)
                && let Ok(mgr) = tm.cast::<ITfLangBarItemMgr>()
            {
                let _ = unsafe { mgr.RemoveItem(&item) };
            }
            // Thả đối tượng COM sau khi đã trả `borrow`: việc thả có thể gọi ngược vào đây.
            let sink = state.borrow_mut().langbar_sink.take();
            drop(sink);
            late::let_go();
            direct::turn(state, false);
            backlog::stop();
            pause::stop();
            stop_poll(state);
            bubble::hide();
            if let (Some(tm), Some(cookie)) = (&thread_mgr, focus)
                && let Ok(source) = tm.cast::<ITfSource>()
            {
                let _ = unsafe { source.UnadviseSink(cookie) };
            }
            if let Some(tm) = &thread_mgr {
                altkey::unregister(state, tm);
            }
            if let (Some(tm), true) = (thread_mgr, advised)
                && let Ok(km) = tm.cast::<ITfKeystrokeMgr>()
            {
                // Lỗi khi gỡ không cần báo lên: TSF đang huỷ text service.
                let _ = unsafe { km.UnadviseKeyEventSink(tid) };
            }
            Ok(())
        })
    }
}

impl ITfTextInputProcessorEx_Impl for TextService_Impl {
    fn ActivateEx(&self, ptim: Ref<ITfThreadMgr>, tid: u32, _flags: u32) -> Result<()> {
        guard(|| {
            let state = self.state.get()?;
            let thread_mgr = ptim.ok()?.clone();
            trace!("ActivateEx");
            {
                let mut s = state.borrow_mut();
                s.thread_mgr = Some(thread_mgr.clone());
                s.client_id = tid;
            }
            let keystroke: ITfKeystrokeMgr = thread_mgr.cast()?;
            let sink: ITfKeyEventSink = KeySink {
                state: ThreadBound::new(state.clone()),
            }
            .into();
            unsafe { keystroke.AdviseKeyEventSink(tid, &sink, true)? };
            state.borrow_mut().key_sink_advised = true;
            apply_settings(state);
            // Không nghe được thì cài đặt mới chỉ có tác dụng ở lần bật bộ gõ sau.
            if let Ok(source) = thread_mgr.cast::<ITfSource>() {
                let sink: ITfThreadFocusSink = FocusSink {
                    state: ThreadBound::new(state.clone()),
                }
                .into();
                let cookie = unsafe { source.AdviseSink(&ITfThreadFocusSink::IID, &sink) };
                state.borrow_mut().focus_cookie = cookie.ok();
            }
            // Nút V/E là phụ: thiếu khay ngôn ngữ (ứng dụng đặc biệt) vẫn gõ được.
            if let Ok(mgr) = thread_mgr.cast::<ITfLangBarItemMgr>() {
                let item = langbar::LangBarButton::create(state);
                if unsafe { mgr.AddItem(&item) }.is_ok() {
                    state.borrow_mut().langbar_item = Some(item);
                }
            }
            Ok(())
        })
    }
}

/// Việc cần làm với một phím.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyAction {
    /// Không liên quan tới bộ gõ: cho đi thẳng.
    Pass,
    /// Phím thuộc từ: đưa vào engine.
    Char(char),
    /// Xoá trong từ đang gõ.
    Backspace,
    /// Esc: trả lại nguyên phím của từ đang gõ.
    UndoMarks,
    /// Ở E: gõ hộ chữ hoa này, vì nó mở đầu một câu.
    Capital(char),
    /// Ở E: trả lại chữ thường của chữ vừa viết hoa.
    Lower,
    /// Chốt từ đang gõ rồi cho phím đi tiếp (dấu cách, Enter, mũi tên, Ctrl+…).
    CommitAndPass,
}

#[implement(ITfKeyEventSink)]
struct KeySink {
    state: ThreadBound<Shared>,
}

/// Người dùng quay lại cửa sổ của ứng dụng này: cài đặt có thể vừa đổi ở nơi khác.
/// (`ITfKeyEventSink::OnSetFocus` không được gọi trong trường hợp này.)
#[implement(ITfThreadFocusSink)]
struct FocusSink {
    state: ThreadBound<Shared>,
}

impl ITfThreadFocusSink_Impl for FocusSink_Impl {
    fn OnSetThreadFocus(&self) -> Result<()> {
        guard(|| {
            trace!("luồng nhận focus");
            apply_settings(self.state.get()?);
            Ok(())
        })
    }

    fn OnKillThreadFocus(&self) -> Result<()> {
        guard(|| {
            // Ctrl giữ ở đây rồi sang ứng dụng khác mới bấm Shift: là phím tắt của bên kia, không
            // đổi chế độ của ứng dụng này.
            let state = self.state.get()?;
            stop_poll(state);
            bubble::hide();
            let mut s = state.borrow_mut();
            s.toggle = ToggleChord::default();
            s.rescuer.forget();
            s.rescue_asked = None;
            Ok(())
        })
    }
}

/// Hai con trỏ interface có trỏ tới cùng một đối tượng COM không.
pub(crate) fn same_object(a: &impl Interface, b: &impl Interface) -> bool {
    match (a.cast::<IUnknown>(), b.cast::<IUnknown>()) {
        (Ok(x), Ok(y)) => x.as_raw() == y.as_raw(),
        _ => false,
    }
}

/// Composition đang mở ở ô khác (người dùng đã chuyển ô nhập): chốt nó ở ô cũ.
fn follow_context(state: &Shared, ctx: Option<&ITfContext>) {
    let stale = {
        let s = state.borrow();
        let old = s.word.context.borrow();
        match (&*old, ctx) {
            (Some(old), Some(new)) => !same_object(old, new),
            (Some(_), None) => true,
            (None, _) => false,
        }
    };
    if stale {
        end_composition_async(state);
    }
}

/// Chốt composition đang mở (nếu có) bằng một edit session trên đúng context của nó.
fn end_composition_async(state: &Shared) {
    let (tid, word) = {
        let mut s = state.borrow_mut();
        (s.client_id, s.leave_word())
    };
    let open = word.composition.borrow().clone();
    // Chưa mở mà còn lần sửa đang xếp hàng thì lần cuối tự chốt (`Word::left`).
    let Some((composition, ctx)) = open.zip(word.context.borrow().clone()) else {
        return;
    };
    let session: ITfEditSession = EndSession {
        inner: ThreadBound::new((composition, word, false)),
    }
    .into();
    // Lỗi ở đây nghĩa là context đã bị huỷ; khi đó TSF tự dọn composition của nó.
    let _ = edit_when_free(&ctx, tid, &session);
}

/// Ô kiểu cũ sắp nhận một lần bấm chuột: chốt từ đang gõ khi con trỏ còn ở chỗ cũ (xem [`click`]).
pub(crate) fn leave_for_click(state: &Shared) {
    end_composition_async(state);
    let mut s = state.borrow_mut();
    s.recent = None;
    s.last_char = None;
}

/// Sửa văn bản ngay nếu được, không thì khi ứng dụng rảnh. TSF làm các lần sửa theo đúng thứ tự.
pub(crate) fn edit_when_free(
    ctx: &ITfContext,
    tid: u32,
    session: &ITfEditSession,
) -> Result<HRESULT> {
    let request = |when: TF_CONTEXT_EDIT_CONTEXT_FLAGS| {
        let flags = TF_CONTEXT_EDIT_CONTEXT_FLAGS(when.0 | TF_ES_READWRITE.0);
        unsafe { ctx.RequestEditSession(tid, session, flags) }
    };
    let asked = request(TF_ES_ASYNCDONTCARE);
    if !is_busy(&asked) {
        return asked;
    }
    // Đang ở giữa một lần sửa khác, Windows 11 tự xếp hàng, còn Windows 10 (và Server 2022) từ chối
    // trừ khi xin hẳn là "làm sau".
    let later = request(TF_ES_ASYNC);
    trace!("không xếp hàng được {asked:?}, xin làm sau: {later:?}");
    later
}

fn classify(state: &Shared, ctx: Option<&ITfContext>, vk: u32, lparam: LPARAM) -> KeyAction {
    if is_modifier(vk) || is_beside_text(vk) {
        return KeyAction::Pass;
    }
    {
        let mut s = state.borrow_mut();
        s.rescue_asked = None;
        if vk != u32::from(VK_BACK.0) {
            s.capitals.raised = None;
        }
    }
    if may_open_text(vk) {
        PLACES.set((0, 0, false));
    }
    let action = action_for(state, ctx, vk, lparam);
    if matches!(action, KeyAction::Pass | KeyAction::CommitAndPass) {
        let last = key_char(vk, lparam).filter(|c| !c.is_control());
        let command = command_down();
        if let Some(ctx) = ctx.filter(|_| vk == u32::from(VK_BACK.0) && !command) {
            behind::before_backspace(state, ctx);
        }
        let mut s = state.borrow_mut();
        s.toggled_at = None;
        if s.composed.is_empty() {
            // Hết một từ quá dài đã được chốt từng khúc (xem `LONG_PIECE`).
            s.engine.reset();
            // Chữ cái tới đây là đang ở chế độ E: không biết đó là câu gì.
            match last.filter(|c| !command && !c.is_alphabetic()) {
                Some(c) => drop(s.engine.end_word(c)),
                None if vk == u32::from(VK_BACK.0) && !command => drop(s.engine.backspace()),
                None => s.engine.forget_sentence(),
            }
            s.behind.passed(last.is_none(), (lparam.0 & 0xffff).max(1));
        }
        let before = s.composed.chars().next_back().or(s.last_char);
        if command || last.is_none_or(glues_word) {
            s.released = None;
        } else if before.is_some_and(glues_word) {
            s.released = Some(Instant::now());
        }
        s.last_char = last;
        let alone = s.composed.is_empty() && s.last_field == field_id(ctx);
        s.last_field = field_id(ctx);
        s.capitals.passed(last, alone, vk == u32::from(VK_BACK.0));
        match last.filter(|&c| !command && !s.english && s.engine.accepts_key(c)) {
            Some(c) => s.opening.note(c),
            None => s.opening.forget(),
        }
        s.went_back = vk == u32::from(VK_BACK.0) && !command;
        s.cut_short = None;
        s.along &= last.is_some() && !command;
        if command || (last.is_none() && !s.went_back) {
            // Enter, mũi tên, Ctrl+…: con trỏ đã đi nơi khác.
            s.recent = None;
        }
    }
    action
}

/// Các ô IMM32 trong một cửa sổ dùng chung context: phải xem cả cửa sổ con đang nhận phím.
pub(crate) fn field_id(ctx: Option<&ITfContext>) -> (usize, usize) {
    let ctx = ctx.map_or(0, |c| c.as_raw() as usize);
    (ctx, unsafe { GetFocus() }.0 as usize)
}

/// Đang giữ Ctrl, Alt hoặc phím Windows: phím là lệnh, không phải chữ.
pub(crate) fn command_down() -> bool {
    [VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN]
        .iter()
        .any(|k| is_down(k.0))
}

fn action_for(state: &Shared, ctx: Option<&ITfContext>, vk: u32, lparam: LPARAM) -> KeyAction {
    follow_context(state, ctx);
    let (composing, english) = {
        let s = state.borrow();
        (!s.composed.is_empty(), s.english)
    };
    let pass = if composing {
        KeyAction::CommitAndPass
    } else {
        KeyAction::Pass
    };
    let Some(ctx) = ctx else { return pass };
    if english && !composing && !command_down() {
        let key = (vk, key_char(vk, lparam));
        let back = vk == u32::from(VK_BACK.0);
        return match capital::in_english(state, ctx, key, back, is_repeat(lparam)) {
            Some(Act::Type(c)) => KeyAction::Capital(c),
            Some(Act::Lower) => KeyAction::Lower,
            None => pass,
        };
    }
    if english || keyboard_disabled(ctx) || command_down() {
        return pass;
    }
    if vk == u32::from(VK_BACK.0) {
        return if composing {
            KeyAction::Backspace
        } else {
            KeyAction::Pass
        };
    }
    if vk == u32::from(VK_ESCAPE.0) && composing {
        let s = state.borrow();
        if s.esc_undoes_marks && s.composed == s.engine.current_word() && s.engine.has_marks() {
            return KeyAction::UndoMarks;
        }
    }
    // Ký tự do phần mềm khác bơm vào (SendInput Unicode: dán từng chữ, điều khiển từ xa,
    // gõ tắt…) là chữ đã xong, không phải phím gõ: không bao giờ biến đổi.
    if vk == u32::from(VK_PACKET.0) {
        return pass;
    }
    // Bàn phím số là để gõ số: kiểu VNI chỉ bỏ dấu bằng hàng số phía trên.
    if (u32::from(VK_NUMPAD0.0)..=u32::from(VK_NUMPAD9.0)).contains(&vk) {
        return pass;
    }
    match key_char(vk, lparam) {
        // Chỉ hỏi ở đầu từ: đang gõ dở thì chắc chắn không phải ô mật khẩu.
        Some(c) if state.borrow().engine.accepts_key(c) => {
            let ask = !composing && !state.borrow().vietnamese_in_password;
            let no_text = !composing
                && (is_read_only(ctx)
                    || is_imm32(ctx)
                        && (focus_takes_no_text(ctx, is_repeat(lparam)) || focus_loses_letters()));
            if no_text || (ask && purpose_of(state, ctx) != Purpose::Text) {
                KeyAction::Pass
            } else {
                KeyAction::Char(c)
            }
        }
        _ => pass,
    }
}

/// Ô nhập để làm gì, theo lời nó tự khai (`InputScope`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Purpose {
    #[default]
    Text,
    /// Địa chỉ email, tên đăng nhập: không có dấu bao giờ nên gõ thẳng. Chữ thấy được, nên gõ tắt và Chữa câu thì vẫn
    /// dùng.
    Address,
    /// Mật khẩu, mã PIN: gõ thẳng, vì người dùng không thấy chữ nên không biết nó đã bị bỏ dấu.
    Hidden,
}

impl Purpose {
    fn of(scope: InputScope) -> Self {
        match scope {
            IS_PASSWORD | IS_NUMERIC_PASSWORD | IS_NUMERIC_PIN | IS_ALPHANUMERIC_PIN => {
                Self::Hidden
            }
            IS_EMAIL_USERNAME
            | IS_EMAIL_SMTPEMAILADDRESS
            | IS_LOGINNAME
            | IS_EMAILNAME_OR_ADDRESS => Self::Address,
            _ => Self::Text,
        }
    }
}

fn purpose_of(state: &Shared, ctx: &ITfContext) -> Purpose {
    let tid = state.borrow().client_id;
    let found = Rc::new(Cell::new(Purpose::Text));
    let session: ITfEditSession = PurposeCheck {
        inner: ThreadBound::new((ctx.clone(), found.clone())),
    }
    .into();
    let flags = TF_CONTEXT_EDIT_CONTEXT_FLAGS(TF_ES_SYNC.0 | TF_ES_READ.0);
    let asked = unsafe { ctx.RequestEditSession(tid, &session, flags) };
    if is_busy(&asked) {
        // Ứng dụng đang bận với phím trước, tức là vẫn ở ô đó: dùng câu trả lời lần trước.
        return state.borrow().purpose;
    }
    // Không hỏi được vì lý do khác thì coi như ô thường.
    state.borrow_mut().purpose = found.get();
    found.get()
}

#[implement(ITfEditSession)]
struct PurposeCheck {
    inner: ThreadBound<(ITfContext, Rc<Cell<Purpose>>)>,
}

impl ITfEditSession_Impl for PurposeCheck_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        guard(|| {
            let (ctx, found) = self.inner.get()?;
            if let Some(range) = selected(ctx, ec)? {
                // Khai nhiều loại thì theo loại phải giữ kín hơn.
                let purposes = scopes(ctx, ec, &range)?.into_iter().map(Purpose::of);
                found.set(purposes.max().unwrap_or_default());
            }
            Ok(())
        })
    }
}

/// Các loại nội dung mà ô nhập tự khai cho chỗ `range`; không khai gì thì rỗng.
pub(crate) fn scopes(ctx: &ITfContext, ec: u32, range: &ITfRange) -> Result<Vec<InputScope>> {
    let property = unsafe { ctx.GetAppProperty(&GUID_PROP_INPUTSCOPE)? };
    let value = unsafe { property.GetValue(ec, range)? };
    let Ok(scope) = IUnknown::try_from(&value).and_then(|u| u.cast::<ITfInputScope>()) else {
        return Ok(Vec::new());
    };
    let mut list = std::ptr::null_mut();
    let mut count = 0u32;
    unsafe {
        scope.GetInputScopes(&mut list, &mut count)?;
        if list.is_null() {
            return Ok(Vec::new());
        }
        // SAFETY: TSF trả về mảng `count` phần tử do CoTaskMemAlloc cấp.
        let scopes = std::slice::from_raw_parts(list, count as usize).to_vec();
        CoTaskMemFree(Some(list.cast()));
        Ok(scopes)
    }
}

/// Cập nhật composition theo `composed`; `commit` thì chốt luôn.
fn update(state: &Shared, ctx: &ITfContext, commit: bool) -> Result<()> {
    let (tid, text, fix, word) = {
        let mut s = state.borrow_mut();
        let text = s.composed.clone();
        let fix = s.fix.take().filter(|_| commit);
        let word = if commit {
            // Lỡ một phím rồi xoá nó đi: chữ đứng trước vẫn là chữ engine đã biết.
            s.told |= text.is_empty();
            s.leave_word()
        } else {
            s.word.clone()
        };
        (s.client_id, text, fix, word)
    };
    // Ghi hai lần liền thì trang chen vào giữa, phá vùng ghép của lần sau: sửa cả hai từ trong một lần ghi.
    if let Some((Fix::Earlier(earlier), next)) = &fix
        && word.bare.get()
        && word.composition.borrow().is_none()
    {
        let there = word.shown.borrow().clone();
        let fix = Fix::Earlier(earlier.clone());
        if !there.is_empty() && correct_text(state, ctx, fix, *next, there, &text) {
            return Ok(());
        }
    }
    word.asked.set(word.asked.get() + 1);
    let missing = word.context.borrow().is_none();
    if missing {
        word.context.replace(Some(ctx.clone()));
    }
    let write = |open_only: bool| -> ITfEditSession {
        EditSession {
            inner: ThreadBound::new(SessionData {
                state: state.clone(),
                context: ctx.clone(),
                turn: word.asked.get(),
                word: word.clone(),
                text: text.clone(),
                commit,
                open_only,
            }),
        }
        .into()
    };
    let flags = TF_CONTEXT_EDIT_CONTEXT_FLAGS(TF_ES_SYNC.0 | TF_ES_READWRITE.0);
    // Mở vùng ghép trên chữ cũ và ghi chữ mới trong một lượt thì trình duyệt xoá, chèn, rồi chốt: trang nhận ba sự kiện,
    // sự kiện đầu thiếu cả từ. Mở trước ở một lượt riêng thì trang chỉ nhận một, chữ mới thay chữ cũ.
    let opens = {
        let shown = word.shown.borrow();
        word.bare.get()
            && word.composition.borrow().is_none()
            && !shown.is_empty()
            && *shown != text
    };
    if opens {
        let opened = unsafe { ctx.RequestEditSession(tid, &write(true), flags) };
        trace!("mở vùng ghép trên chữ cũ: {opened:?}");
    }
    let session = write(false);
    let mut asked = unsafe { ctx.RequestEditSession(tid, &session, flags) };
    trace!("sửa văn bản: {asked:?}");
    if is_busy(&asked) {
        // Ứng dụng đang bận chèn phím trước (Notepad, khi gõ rất nhanh sau dấu cách): xếp hàng,
        // không phải ô không cho sửa.
        asked = edit_when_free(ctx, tid, &session);
        trace!("ứng dụng đang bận: xếp hàng {asked:?}");
    }
    asked?.ok()?;
    if let Some((fix, next)) = fix.filter(|_| word.tk.get().is_none() && !is_imm32(ctx)) {
        correct_text(state, ctx, fix, next, text.clone(), &text);
    }
    Ok(())
}

/// Từ vừa chốt (`text`) cho thấy từ ngay trước là tiếng Anh ("Thí option"): mở lại cả hai từ rồi chốt cho
/// đúng; `now`: chữ thay cho từ vừa chốt. `true`: đã ghi. Nới luôn composition của từ sau thì gọn hơn, nhưng ô EditContext của Chromium (VS Code) nhân đôi
/// chữ ở các từ tiếp theo.
fn correct_text(
    state: &Shared,
    ctx: &ITfContext,
    fix: Fix,
    next: char,
    text: String,
    now: &str,
) -> bool {
    let tid = state.borrow().client_id;
    let late = Rc::new(Cell::new(false));
    let session: ITfEditSession = CorrectSession {
        inner: ThreadBound::new(Correction {
            state: state.clone(),
            context: ctx.clone(),
            fix,
            text,
            now: now.to_owned(),
            next,
            late: late.clone(),
        }),
    }
    .into();
    let flags = TF_CONTEXT_EDIT_CONTEXT_FLAGS(TF_ES_SYNC.0 | TF_ES_READWRITE.0);
    let mut asked = unsafe { ctx.RequestEditSession(tid, &session, flags) };
    if is_busy(&asked) {
        // Word chỉ cho sửa ngay một lần trong mỗi phím.
        late.set(true);
        asked = edit_when_free(ctx, tid, &session);
    }
    let opened = !late.get() && state.borrow().composition().is_some();
    trace!("sửa chữ đứng trước: {asked:?}, mở lại được: {opened}");
    if opened {
        // Engine đã hiểu lại câu rồi, đừng quên nó.
        state.borrow_mut().told = true;
        update_or_give_up(state, ctx, true);
    }
    opened
}

/// Chữ đứng trước con trỏ cần thay sau khi chốt một từ.
enum Fix {
    /// Từ vừa chốt cho thấy từ ngay trước nó là tiếng Anh.
    Earlier(Earlier),
    /// Từ vừa chốt (`word`) là khúc cuối của một chữ tắt có dấu câu ("g.h"): `ahead` là khúc trước.
    Symbol {
        ahead: String,
        word: String,
        put: String,
    },
    /// Không gõ dở từ nào: tìm chữ tắt trong chữ đứng trước con trỏ ("->", "t7"). `words`: ô gõ thẳng, tìm cả chữ tắt
    /// toàn chữ cái.
    Look { next: Option<char>, words: bool },
}

struct Correction {
    state: Shared,
    context: ITfContext,
    fix: Fix,
    /// Chữ vừa chốt, chữ sẽ thay nó, và ký tự của phím kết thúc nó.
    text: String,
    now: String,
    next: char,
    /// Tới lượt trễ: ký tự kết thúc từ, có khi cả từ sau, đã vào ô rồi.
    late: Rc<Cell<bool>>,
}

/// Thay một đoạn trước con trỏ: lùi `back` đơn vị UTF-16 là đầu đoạn, bỏ lại `kept` đơn vị ở cuối.
struct Change {
    back: usize,
    kept: usize,
    put: String,
    /// Toàn bộ chữ từ đầu đoạn tới con trỏ, sau khi thay.
    whole: String,
}

impl Correction {
    /// `all`: chữ đứng trước con trỏ (hoặc trước từ đang gõ, khi tới lượt trễ).
    fn change(&self, all: &str) -> Option<Change> {
        let units = coding::units;
        if let Fix::Look { next, words } = &self.fix {
            let (typed, put) = {
                let s = self.state.borrow();
                let word = || s.macros.expand_before(all, s.engine.options());
                let symbol = s.symbols.expand(all, *next);
                symbol.or_else(|| words.then(word).flatten())?
            };
            let put = with_time(&put);
            return Some(Change {
                back: units(&typed),
                kept: 0,
                whole: put.clone(),
                put,
            });
        }
        let before = all.strip_suffix(self.text.as_str()).or_else(|| {
            let all = all.strip_suffix(self.next).filter(|_| self.late.get())?;
            all.strip_suffix(self.text.as_str())
        })?;
        let after = units(&all[before.len()..]);
        Some(match &self.fix {
            Fix::Earlier(earlier) => {
                let mut put = earlier.replaces(before)?;
                let whole = format!("{put}{}", self.now);
                // Không đụng tới ký tự ngăn giữa hai từ.
                put.pop();
                Change {
                    back: units(&earlier.shown) + 1 + after,
                    kept: 1 + after,
                    put,
                    whole,
                }
            }
            Fix::Symbol { ahead, word, put } => {
                let rest = self.text.strip_prefix(word.as_str())?;
                before.strip_suffix(ahead.as_str())?;
                Change {
                    back: units(ahead) + after,
                    kept: after - units(word),
                    put: put.clone(),
                    whole: format!("{put}{rest}"),
                }
            }
            Fix::Look { .. } => return None,
        })
    }
}

/// Mở lại chữ đứng trước để [`correct_text`] ghi chữ đúng vào.
#[implement(ITfEditSession)]
struct CorrectSession {
    inner: ThreadBound<Correction>,
}

impl ITfEditSession_Impl for CorrectSession_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        guard(|| {
            let d = self.inner.get()?;
            let late = d.late.get();
            let typing = d.state.borrow().composition();
            let range = match typing {
                Some(composition) if late => Some(unsafe { composition.GetRange()? }),
                Some(_) => None,
                None => caret(&d.context, ec)?,
            };
            let Some(range) = range else {
                return Ok(());
            };
            unsafe { range.Collapse(ec, TF_ANCHOR_START)? };
            // Chữ trong ô phải đúng như đã nhớ (ứng dụng có thể tự sửa chữ), nếu không thì thôi.
            let Some(change) = d.change(&text_before(&range, ec)) else {
                return Ok(());
            };
            let back = -(change.back as i32);
            let mut moved = 0;
            unsafe { range.ShiftStart(ec, back, &mut moved, std::ptr::null())? };
            if moved != back {
                return Ok(());
            }
            if late {
                // Chỉ thay đúng đoạn đó, không đụng tới con trỏ hay từ đang gõ.
                let kept = -(change.kept as i32);
                unsafe { range.ShiftEnd(ec, kept, &mut moved, std::ptr::null())? };
                return unsafe { range.SetText(ec, 0, &coding::wide(&change.put)) };
            }
            open_word(&d.state, &d.context, ec, &range, change.whole)
        })
    }
}

/// Mở lại `range` thành từ đang gõ, với chữ mới `text`: lần sửa sau mới ghi vào ô.
pub(crate) fn open_word(
    state: &Shared,
    ctx: &ITfContext,
    ec: u32,
    range: &ITfRange,
    text: String,
) -> Result<()> {
    let compositions: ITfContextComposition = ctx.cast()?;
    let sink: ITfCompositionSink = CompositionSink {
        state: ThreadBound::new(state.clone()),
    }
    .into();
    let started = unsafe { compositions.StartComposition(ec, range, &sink)? };
    let mut s = state.borrow_mut();
    s.word.composition.replace(Some(started));
    s.word.context.replace(Some(ctx.clone()));
    s.composed = text;
    Ok(())
}

/// Con trỏ nhập chữ, nếu không có vùng nào đang bôi đen.
pub(crate) fn caret(ctx: &ITfContext, ec: u32) -> Result<Option<ITfRange>> {
    let Some(caret) = selected(ctx, ec)? else {
        return Ok(None);
    };
    let empty = unsafe { caret.IsEmpty(ec)? }.as_bool();
    Ok(empty.then_some(caret))
}

/// Vùng đang bôi đen; không có thì là con trỏ.
pub(crate) fn selected(ctx: &ITfContext, ec: u32) -> Result<Option<ITfRange>> {
    let mut selection = [TF_SELECTION::default()];
    let mut fetched = 0u32;
    unsafe { ctx.GetSelection(ec, TF_DEFAULT_SELECTION, &mut selection, &mut fetched)? };
    let [first] = selection;
    Ok(ManuallyDrop::into_inner(first.range))
}

/// Ứng dụng không cho sửa văn bản (chỉ đọc, ô đặc biệt…): bỏ từ đang gõ, chốt
/// phần đã hiện (nếu có) và trả phím lại cho ứng dụng, để không bao giờ mất phím.
pub(crate) fn update_or_give_up(state: &Shared, ctx: &ITfContext, commit: bool) -> bool {
    if update(state, ctx, commit).is_ok() {
        return true;
    }
    end_composition_async(state);
    false
}

/// Phím này không qua bộ gõ mà vẫn đổi chữ trước con trỏ, nên không đối chiếu được với từ vừa chốt nữa: chữ Anh, chữ
/// dán vào ngay sau một từ có thể trùng với chính từ ấy ("ha" rồi "ha"), đâu phải trang làm lặp. Dấu câu thì được.
fn stop_comparing(state: &Shared, action: KeyAction, vk: u32, lparam: LPARAM) {
    if action != KeyAction::Pass || is_modifier(vk) {
        return;
    }
    let apart =
        !command_down() && key_char(vk, lparam).is_some_and(|c| !c.is_control() && !glues_word(c));
    if !apart {
        forget_settled(state);
    }
}

/// Không xem lại từ vừa chốt nữa.
pub(crate) fn forget_settled(state: &Shared) {
    let old = state.borrow_mut().settled.take();
    drop(old);
}

/// Từ vừa ghi, hay từ vừa chốt, có thể đã bị trang làm lặp mà chưa thấy được (xem [`pause`]).
fn is_unsure(state: &Shared, ctx: &ITfContext) -> bool {
    let unsure = {
        let s = state.borrow();
        let open = s.word.composition.borrow().is_some() && !s.word.bare.get();
        open || s.settled.is_some()
    };
    unsure && is_chromium(ctx)
}

/// Phím kết thúc từ đầu tiên của ô (Enter, Tab, ↓, dấu cách…): trang có thể vừa điền gợi ý và phá vùng ghép (xem
/// [`torn`]) mà trình duyệt chưa kịp báo, chốt từ là chèn thêm nó một lần nữa. Không có cách nào biết trước, nên chốt
/// xong thì giữ phím lại một chút để xem.
fn may_be_filled(state: &Shared, ctx: &ITfContext, vk: u32, lparam: LPARAM) -> bool {
    /// Tay người không bấm hai phím sát nhau hơn thế, phần mềm gõ hộ thì có. Ký tự nó bơm vào ngay sau đó không được
    /// vượt lên trước phím bị giữ, mà Enter hay Tab thì không gõ gấp được như dấu cách (xem [`late`]).
    const BY_HAND: Duration = Duration::from_millis(30);
    let printable = key_char(vk, lparam).is_some_and(|c| !c.is_control());
    let first = {
        let s = state.borrow();
        let word = &s.word;
        word.composition.borrow().is_some()
            && !word.bare.get()
            && !s.glued
            && word.before.borrow().is_empty()
            && !s.composed.is_empty()
            && (printable || s.touched.is_some_and(|at| at.elapsed() >= BY_HAND))
    };
    first
        && vk != u32::from(VK_PACKET.0)
        && !is_repeat(lparam)
        && mods_now() == Mods::default()
        && is_chromium(ctx)
}

/// Chốt từ này là phải viết lại nó hay từ trước nó (sửa chính tả, bỏ phần bị lặp) trong ô phá vùng ghép: trang gán lại chữ ngay
/// sau đó. Phím kết thúc từ mà tới trước lúc ấy thì bị gán đè, mất chính nó. Nên giữ phím lại một chút cho trang làm xong.
fn must_rewrite(state: &Shared, vk: u32, lparam: LPARAM) -> bool {
    let wrong = {
        let s = state.borrow();
        let word = &s.word;
        word.bare.get()
            && word.composition.borrow().is_none()
            && !s.composed.is_empty()
            && (s.fix.is_some() || word.shown.borrow().to_lowercase() != s.composed.to_lowercase())
    };
    let shift = mods_now().shift && key_char(vk, lparam).is_none_or(char::is_control);
    wrong && vk != u32::from(VK_PACKET.0) && !is_repeat(lparam) && !command_down() && !shift
}

/// Phím `vk` đang bị giữ để xem lại từ nó vừa chốt: đã xem xong chưa. `None`: không có phím nào như thế.
fn has_checked(state: &Shared, vk: u32, lparam: LPARAM) -> Option<bool> {
    /// Đủ để trình duyệt làm xong lần chốt và báo lại chữ.
    const LOOK: Duration = Duration::from_millis(40);
    let (key, since) = state.borrow_mut().checking.take()?;
    // Phím ấy đã bị bỏ (đổi cửa sổ…): đây là một phím khác.
    if key != vk || since.elapsed() > late::BEHIND || !state.borrow().composed.is_empty() {
        return None;
    }
    let repeated = mend_settled(state);
    let early = {
        let s = state.borrow();
        since.elapsed() < if s.settled.is_some() { LOOK } else { SETTLE }
    };
    if (repeated || early) && late::wait_for_text(state, vk, lparam) {
        state.borrow_mut().checking = Some((key, since));
        return Some(false);
    }
    late::caught_up();
    let mut s = state.borrow_mut();
    let now = Instant::now();
    s.touched = Some(now);
    s.released = s.released.map(|_| now);
    Some(true)
}

/// Trình duyệt chèn dấu cách, dấu câu ở một tiến trình khác. Trang đang khựng, hay phím vừa bị giữ nên chữ sau nó tới
/// ngay, thì trước con trỏ vẫn còn là chữ cũ: gõ luôn thì từ mới bị coi là dính liền từ trước, không quay lại sửa từ ấy
/// được nữa ("thí works").
fn is_shown(state: &Shared, ctx: &ITfContext) -> bool {
    /// Trang không nhận dấu cách thì đợi hụt chừng ấy lần là thôi.
    const MAX_MISSES: u32 = 3;
    let released = state.borrow_mut().released.take();
    let Some(at) = released.filter(|_| is_chromium(ctx)) else {
        return true;
    };
    let before = char_before(state, ctx).ok().flatten();
    let mut s = state.borrow_mut();
    if !before.is_some_and(glues_word) {
        s.unseen = 0;
        return true;
    }
    if at.elapsed() >= late::BEHIND {
        s.unseen += 1;
    } else if s.unseen < MAX_MISSES {
        s.released = released;
        return false;
    }
    true
}

/// Gõ ngay một phím đang chờ (xem [`late::type_now`]). Ký tự nào đáng lẽ thả cho ứng dụng thì bộ gõ tự chèn. `false`:
/// không phải ký tự, chỉ còn cách phát lại nó.
pub(crate) fn type_through(state: &Shared, vk: u32, lparam: LPARAM) -> bool {
    let Some(ctx) = focused_context(state) else {
        return false;
    };
    // Từ trước phím này đã chốt rồi.
    let checking = state.borrow_mut().checking.take();
    let checked = checking.is_some_and(|(key, _)| key == vk) && state.borrow().composed.is_empty();
    !checked && handle(state, Some(&ctx), vk, lparam) || type_char(state, vk, lparam)
}

/// Chèn ký tự của phím này vào chỗ con trỏ. `false`: nó không có ký tự nào.
pub(crate) fn type_char(state: &Shared, vk: u32, lparam: LPARAM) -> bool {
    let c = key_char(vk, lparam).filter(|c| !c.is_control() && !command_down());
    let (Some(ctx), Some(c)) = (focused_context(state), c) else {
        return false;
    };
    let session: ITfEditSession = InsertSession {
        inner: ThreadBound::new((ctx.clone(), c)),
    }
    .into();
    let flags = TF_CONTEXT_EDIT_CONTEXT_FLAGS(TF_ES_SYNC.0 | TF_ES_READWRITE.0);
    let tid = state.borrow().client_id;
    unsafe { ctx.RequestEditSession(tid, &session, flags) }.is_ok_and(|done| done.is_ok())
}

/// Người dùng vừa ngừng tay (xem [`pause`]).
pub(crate) fn look_again(state: &Shared) {
    if late::is_waiting() || queue::is_waiting() {
        return;
    }
    let word = state.borrow().word.clone();
    let Some(ctx) = word.context.borrow().clone() else {
        if mend_settled(state) {
            pause::again();
        }
        return;
    };
    if word.composition.borrow().is_some() {
        check_word(state, &ctx, true);
    }
    let wrong = {
        let s = state.borrow();
        word.bare.get()
            && word.composition.borrow().is_none()
            && (word.doubled.borrow().is_some()
                || word.shown.borrow().to_lowercase() != s.composed.to_lowercase())
    };
    if !wrong || !is_settled(state) && pause::again() || mend(state, &ctx, false, pause::again) {
        return;
    }
    if Rc::ptr_eq(&word, &state.borrow().word) {
        trace!("sửa từ bị lặp lúc người dùng ngừng tay");
        state.borrow_mut().touched = Some(Instant::now());
        update_or_give_up(state, &ctx, false);
    }
}

/// Từ vừa chốt nằm trong ô hai lần (xem [`Settled`]): sửa lại. `true`: có vẻ bị lặp, lát nữa nhìn tiếp.
fn mend_settled(state: &Shared) -> bool {
    let (tid, ctx) = {
        let s = state.borrow();
        let ctx = s.settled.as_ref().and_then(|old| old.context.clone());
        (s.client_id, ctx)
    };
    let Some(ctx) = ctx else { return false };
    let opened = Rc::new(RefCell::new(None));
    let session: ITfEditSession = MendSettled {
        inner: ThreadBound::new((state.clone(), ctx.clone(), opened.clone())),
    }
    .into();
    let flags = TF_CONTEXT_EDIT_CONTEXT_FLAGS(TF_ES_SYNC.0 | TF_ES_READWRITE.0);
    let _ = unsafe { ctx.RequestEditSession(tid, &session, flags) };
    // Lượt sau mới ghi, để trang chỉ thấy chữ mới thay chữ cũ (xem [`update`]).
    if opened.borrow().is_some() {
        let _ = edit_when_free(&ctx, tid, &session);
    }
    let s = state.borrow();
    s.settled.as_ref().is_some_and(|old| old.seen.is_some())
}

/// Vùng ghép vừa mở trên từ bị lặp, và chữ đúng.
type Reopened = Rc<RefCell<Option<(ITfComposition, String)>>>;

#[implement(ITfEditSession)]
struct MendSettled {
    inner: ThreadBound<(Shared, ITfContext, Reopened)>,
}

impl ITfEditSession_Impl for MendSettled_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        guard(|| {
            let (state, ctx, opened) = self.inner.get()?;
            if let Some((composition, put)) = opened.take() {
                unsafe {
                    composition
                        .GetRange()?
                        .SetText(ec, 0, &coding::wide(&put))?
                };
                move_caret_to_end(ctx, &unsafe { composition.GetRange()? }, ec)?;
                return unsafe { composition.EndComposition(ec) };
            }
            let Some(range) = caret(ctx, ec)? else {
                return Ok(());
            };
            let before = text_before(&range, ec);
            let found =
                (state.borrow_mut().settled.as_mut()).and_then(|s| s.repeated_still(before));
            let Some((wrong, put)) = found else {
                return Ok(());
            };
            let back = -(coding::units(&wrong) as i32);
            let mut moved = 0;
            unsafe { range.ShiftStart(ec, back, &mut moved, std::ptr::null())? };
            if moved != back {
                return Ok(());
            }
            trace!("trang làm từ vừa chốt vào ô hai lần: sửa lúc người dùng ngừng tay");
            let settled = state.borrow_mut().settled.take();
            let text = settled.map(|settled| settled.text);
            state.borrow_mut().bare_word = text;
            let sink: ITfCompositionSink = CompositionSink {
                state: ThreadBound::new(state.clone()),
            }
            .into();
            let composing: ITfContextComposition = ctx.cast()?;
            let composition = unsafe { composing.StartComposition(ec, &range, &sink)? };
            opened.replace(Some((composition, put)));
            Ok(())
        })
    }
}

/// Con trỏ không còn ở ngay cuối từ đang gõ (người dùng click, bôi đen, ứng dụng tự
/// di chuyển…) mà ứng dụng không kết thúc composition: chốt từ cũ tại chỗ cũ để
/// phím tiếp theo bắt đầu từ mới đúng ở vị trí con trỏ.
///
/// Trả về `false` nếu ứng dụng không cho kiểm tra.
fn drop_if_caret_moved(state: &Shared, ctx: &ITfContext) -> bool {
    check_word(state, ctx, false)
}

/// Xem lại từ đang gõ (xem [`drop_if_caret_moved`], [`torn`]). `idle`: không có phím nào tới (xem [`pause`]), chỉ sửa
/// từ bị lặp.
fn check_word(state: &Shared, ctx: &ITfContext, idle: bool) -> bool {
    let (tid, composition) = {
        let s = state.borrow();
        (s.client_id, s.composition())
    };
    let Some(composition) = composition else {
        return true;
    };
    let word = state.borrow().word.clone();
    let moved = Rc::new(Cell::new(false));
    let session: ITfEditSession = CaretCheck {
        inner: ThreadBound::new(Place {
            composition: composition.clone(),
            context: ctx.clone(),
            word: word.clone(),
            idle,
            moved: moved.clone(),
        }),
    }
    .into();
    // Chỉ xin quyền đọc: xin quyền sửa thì ứng dụng vẽ lại ô, mỗi phím chậm thêm vô ích.
    let flags = TF_CONTEXT_EDIT_CONTEXT_FLAGS(TF_ES_SYNC.0 | TF_ES_READ.0);
    let asked = unsafe { ctx.RequestEditSession(tid, &session, flags) };
    if is_busy(&asked) {
        // Đang bận với phím trước, tức là vẫn ở từ đó: chốt ở đây là cắt đôi từ.
        return true;
    }
    if moved.get() {
        if !idle {
            trace!("con trỏ đã rời từ đang gõ: chốt từ");
            end_composition_async(state);
        }
    } else if word.doubled.borrow().is_some() {
        trace!("trang đã phá vùng ghép: ghi lại từ");
        word.bare.set(true);
        word.composition.take();
        let session: ITfEditSession = EndSession {
            inner: ThreadBound::new((composition, word, true)),
        }
        .into();
        let _ = edit_when_free(ctx, tid, &session);
    }
    asked.is_ok_and(|hr| hr.is_ok())
}

/// Ứng dụng đang giữ văn bản nên chưa làm ngay được, không phải là ô không cho sửa.
pub(crate) fn is_busy(asked: &Result<HRESULT>) -> bool {
    match asked {
        Ok(hr) => *hr == TF_E_SYNCHRONOUS || *hr == TF_E_LOCKED,
        Err(e) => e.code() == TF_E_SYNCHRONOUS || e.code() == TF_E_LOCKED,
    }
}

/// `shown` hơi khác đi, để con trỏ phải nhích.
fn nudged(shown: &str) -> String {
    let mut text = shown.to_owned();
    match (text.pop(), text.is_empty()) {
        (Some(only), true) => [only, only].iter().collect(),
        _ => text,
    }
}

/// Có trang web gán lại giá trị của ô sau mỗi phím (React, Vue…). Chromium khi ấy bỏ vùng ghép mà không báo cho
/// TSF: lần ghi sau, thay vì thay chữ cũ, lại chèn cả từ vào sau nó, "t" rồi "ti" thành "tti". Đọc chữ trong ô
/// cũng không thấy, chỉ còn một dấu vết: từ đang gõ nhảy sang mép phải cũ của chính nó.
///
/// Trang tự bôi đen phần gợi ý thì trông cũng vậy: Chromium không biết chỗ của từng chữ nữa, hỏi chữ nào cũng trả về
/// khung của vùng bôi đen. `first`: khung của riêng chữ đầu, để biết đó có phải là chỗ thật không.
fn torn(word: &Word, place: RECT, first: impl FnOnce() -> Option<RECT>) -> bool {
    /// Làm tròn điểm ảnh.
    const NEAR: i32 = 2;
    let (left, right) = (place.left, place.right);
    let shown = word.shown.borrow().clone();
    let old = word.place.replace(Some((left, right, shown.clone())));
    let Some((old_left, old_right, old_text)) = old else {
        return false;
    };
    // Trang có thể đã đổi chữ hoa thành chữ thường: chữ cũ hẹp hơn lúc đo.
    let width = old_right - old_left;
    let moved = left - old_left;
    let jumped = moved >= NEAR && moved * 3 >= width && moved <= width + NEAR;
    // Một phím không thêm được chỗ rộng hơn một chữ: rộng hơn thì đó là phần gợi ý ứng dụng tự điền.
    let grown = right - left - width;
    let jumped = jumped && grown <= place.bottom - place.top;
    let real = || {
        if shown.chars().nth(1).is_none() {
            return grown <= NEAR;
        }
        first().is_some_and(|first| first.right + NEAR <= right)
    };
    if jumped && !old_text.is_empty() && !shown.is_empty() && real() {
        // Chốt nguyên từ thì con trỏ đứng yên, mà Chromium chỉ báo lại chữ trong ô khi con trỏ nhích. Nên chốt một
        // chữ hơi khác. Trang lại vừa phá vùng ghép lần nữa thì chữ đó chèn thêm vào sau, không thì nó thay từ này.
        let nudge = nudged(&shown);
        let again = format!("{old_text}{shown}{nudge}");
        word.doubled
            .replace(Some([again, old_text + &nudge, nudge]));
        return true;
    }
    false
}

/// Từ vừa chốt ở ô chưa thấy phá vùng ghép.
struct Settled {
    context: Option<ITfContext>,
    /// Chữ đứng trước nó.
    before: String,
    /// Các dạng của từ đã ghi vào ô trước lúc chốt, theo thứ tự.
    forms: Vec<String>,
    text: String,
    /// Chữ trước con trỏ, thấy có từ bị lặp từ lúc nào.
    seen: Option<(String, Instant)>,
}

impl Settled {
    /// Trang phá vùng ghép (xem [`torn`]) đúng lúc từ được chốt thì không còn phím nào để thấy nó nhảy chỗ: chữ đang
    /// hiện nằm lại, từ được chốt chèn thêm vào sau, "the " thành "thethe ". Trang chậm hơn người gõ mấy phím thì phần
    /// nằm lại là một dạng cũ hơn của từ, có khi nhiều lần: "ttiếng", "tthithí". `now`: chữ đứng trước từ kế tiếp. Trả
    /// về đoạn cần thay, và chữ thay vào.
    fn repeated(&self, now: &str) -> Option<(String, String)> {
        let last = |text: &str| text.trim_end_matches(|c| !glues_word(c)).len();
        let (there, gap) = now.split_at_checked(last(now))?;
        let text = self.text.get(..last(&self.text))?;
        if text.is_empty() {
            return None;
        }
        if !lower(there).ends_with(&lower(text)) {
            return None;
        }
        let put = format!("{text}{gap}");
        let wrong = left_behind(now, &self.before, &self.forms, &put)?;
        Some((wrong.to_owned(), put))
    }

    /// Như [`Self::repeated`], khi chữ đã đứng yên. Trang điền gợi ý thường điền lại một lần nữa ngay sau khi từ được
    /// chốt, mà chữ đọc được ở đây chậm hơn trang chừng một khung hình: sửa ngay thì xoá nhầm chữ trang vừa điền.
    fn repeated_still(&mut self, now: String) -> Option<(String, String)> {
        const STILL: Duration = Duration::from_millis(25);
        let found = self.repeated(&now);
        let since = match self.seen.take() {
            _ if found.is_none() => return None,
            Some((text, since)) if text == now => since,
            _ => Instant::now(),
        };
        self.seen = Some((now, since));
        found.filter(|_| since.elapsed() >= STILL)
    }
}

/// Chữ `now` trước con trỏ kết thúc bằng `text`, mà giữa `before` (chữ đứng trước từ lúc bắt đầu gõ) và nó còn sót các
/// dạng cũ của từ: trả về cả đoạn từ phần sót. Trang có thể đã đổi chữ hoa, chữ thường.
fn left_behind<'a>(now: &'a str, before: &str, forms: &[String], text: &str) -> Option<&'a str> {
    let forms: Vec<String> = forms.iter().map(|form| lower(form)).collect();
    let extra = left_in(&lower(now), &lower(before), &forms, &lower(text))?;
    let (at, _) = now.char_indices().rev().nth(extra.checked_sub(1)?)?;
    now.get(at..)
}

/// Viết thường từng chữ một, số chữ giữ nguyên.
fn lower(text: &str) -> String {
    let one = |c: char| {
        let mut small = c.to_lowercase();
        small.next().filter(|_| small.next().is_none()).unwrap_or(c)
    };
    text.chars().map(one).collect()
}

/// [`left_behind`], khi mọi chữ đã viết thường: đoạn ấy dài mấy chữ.
fn left_in(now: &str, before: &str, forms: &[String], text: &str) -> Option<usize> {
    let there = now.strip_suffix(text)?;
    // Đúng như chữ phải có, không sót gì (kể cả giữa một dãy dài cùng một chữ).
    if format!("{before}{text}").ends_with(now) {
        return None;
    }
    let cut = coding::units(now) >= LOOK_BACK;
    let (_, extra) = there
        .char_indices()
        .filter_map(|(at, _)| there.split_at_checked(at))
        .filter(|(rest, _)| *rest == before || cut && before.ends_with(rest))
        .find(|(_, extra)| is_left_over(extra, forms))?;
    Some(extra.chars().count() + text.chars().count())
}

/// `extra` chỉ gồm những dạng của từ, đúng thứ tự đã ghi.
fn is_left_over(extra: &str, forms: &[String]) -> bool {
    // Những phần đuôi còn lại sau khi bỏ đi vài dạng đã xét.
    let mut tails = vec![extra];
    for form in forms.iter().filter(|form| !form.is_empty()) {
        for n in 0..tails.len() {
            if let Some(tail) = tails
                .get(n)
                .and_then(|tail| tail.strip_prefix(form.as_str()))
                && !tails.contains(&tail)
            {
                tails.push(tail);
            }
        }
    }
    tails.contains(&"")
}

/// Khung trên màn hình của ký tự đầu trong `range`.
fn first_char_place(ctx: &ITfContext, range: &ITfRange, ec: u32) -> Option<RECT> {
    let (mut place, mut clipped, mut moved) = (RECT::default(), BOOL::default(), 0);
    unsafe {
        let first = range.Clone().ok()?;
        first.Collapse(ec, TF_ANCHOR_START).ok()?;
        first.ShiftEnd(ec, 1, &mut moved, std::ptr::null()).ok()?;
        let view = ctx.GetActiveView().ok()?;
        view.GetTextExt(ec, &first, &mut place, &mut clipped).ok()?;
    }
    (moved == 1).then_some(place)
}

/// Trang phá vùng ghép gán lại chữ sau mỗi phím một nhịp. Ghi tiếp trước lúc đó (các phím bị giữ được trả ra dồn
/// dập) thì chữ mới lại chèn vào sau chữ cũ. Gõ tay bình thường thưa hơn mức này.
const SETTLE: Duration = Duration::from_millis(30);

fn is_settled(state: &Shared) -> bool {
    let s = state.borrow();
    let torn = s.bare_word.is_some() || s.word.bare.get();
    !torn || s.touched.is_none_or(|at| at.elapsed() >= SETTLE)
}

/// Ô phá vùng ghép mà phím này chỉ nối thêm chính nó vào từ, hay bớt đúng chữ cuối: trang tự làm lấy. Bộ gõ không ghi
/// gì thì không phải đợi trang, và trang thấy đúng phím người dùng bấm.
fn is_native(state: &Shared, ctx: Option<&ITfContext>, vk: u32, lparam: LPARAM) -> bool {
    let bare = {
        let s = state.borrow();
        let word = &s.word;
        word.bare.get()
            && word.composition.borrow().is_none()
            && word.doubled.borrow().is_none()
            && !s.composed.is_empty()
            && word.shown.borrow().to_lowercase() == s.composed.to_lowercase()
    };
    if !bare {
        return false;
    }
    let action = action_for(state, ctx, vk, lparam);
    let s = state.borrow();
    let (mut engine, mut text, mut want) =
        (s.engine.clone(), s.composed.clone(), s.composed.clone());
    let edit = match action {
        KeyAction::Backspace if s.capitals.raised.is_none() => {
            want.pop();
            engine.backspace()
        }
        // Chưa biết trang đã xoá những gì.
        KeyAction::Char(c) if s.word.erased.borrow().is_none() => {
            want.push(c);
            Some(engine.push_key(c))
        }
        _ => None,
    };
    edit.is_some_and(|edit| {
        edit.apply_to(&mut text);
        text == want
    })
}

/// Phím này có thể khiến bộ gõ ghi chữ. Phím khác thì khỏi giữ: ứng dụng tự lo thứ tự của chúng.
fn may_write(state: &Shared, vk: u32, lparam: LPARAM) -> bool {
    if vk == u32::from(VK_BACK.0) {
        return !state.borrow().composed.is_empty();
    }
    !command_down() && key_char(vk, lparam).is_some_and(|c| !c.is_control() && c != ' ')
}

/// Từ đang gõ nằm trong ô phá vùng ghép: chữ ngay trước con trỏ có đúng là nó không. `true`: ứng dụng chưa báo
/// lại chữ mới, `wait` đã hẹn thử lại sau. `native`: trang tự làm phím này (xem [`is_native`]), khỏi đợi.
fn mend(state: &Shared, ctx: &ITfContext, native: bool, wait: impl Fn() -> bool) -> bool {
    let (tid, word) = {
        let s = state.borrow();
        (s.client_id, s.word.clone())
    };
    if !word.bare.get() || word.composition.borrow().is_some() {
        return false;
    }
    let doubled = word.doubled.borrow().clone();
    let expected = match doubled {
        Some(texts) => texts.to_vec(),
        None => vec![word.shown.borrow().clone()],
    };
    if expected.iter().any(String::is_empty) {
        return false;
    }
    // Lâu rồi mới gõ tiếp thì ô đã báo lại từ lâu: không thấy từ là vì con trỏ đã sang chỗ khác.
    let recent = (state.borrow().touched).is_some_and(|at| at.elapsed() < late::BEHIND);
    let found = Rc::new(RefCell::new(None));
    let tip = Rc::new(Cell::new(false));
    let session: ITfEditSession = FindWord {
        inner: ThreadBound::new(Search {
            context: ctx.clone(),
            word: word.clone(),
            texts: expected.clone(),
            found: found.clone(),
            tip: tip.clone(),
        }),
    }
    .into();
    let flags = TF_CONTEXT_EDIT_CONTEXT_FLAGS(TF_ES_SYNC.0 | TF_ES_READ.0);
    let _ = unsafe { ctx.RequestEditSession(tid, &session, flags) };
    let found = found.take();
    let which = found.as_ref().map(|(n, _)| *n);
    trace!("chữ trước con trỏ: khả năng {which:?}");
    // Khả năng cuối là chữ bộ gõ vừa ghi: ứng dụng chưa báo lại gì.
    let sure = which.is_some_and(|n| n == 0 || n + 1 < expected.len());
    if let Some((_, there)) = found.as_ref().filter(|_| sure) {
        if word.doubled.take().is_some() {
            // Vừa chốt xong thì trang cũng sắp gán lại chữ: đợi nó.
            word.shown.replace(there.clone());
            state.borrow_mut().touched = Some(Instant::now());
            if wait() {
                return true;
            }
        }
        late::caught_up();
    } else if recent && (native || wait()) {
        word.tip.set(false);
        return !native;
    }
    word.doubled.take();
    word.tip.set(tip.get());
    if let Some((_, there)) = found {
        word.shown.replace(there);
        word.erased.take();
        return false;
    }
    trace!("không thấy từ đang gõ trước con trỏ");
    let mut s = state.borrow_mut();
    let old = s.leave_word();
    if let Some(keys) = old.erased.take() {
        // Trang không xoá chữ nào: mở lại từ như khi người dùng xoá lùi về một từ đã chốt.
        s.recent = Some(keys);
        s.went_back = true;
    } else {
        s.bare_word = None;
    }
    drop(s);
    drop(old);
    false
}

/// Chữ nào trong `texts` đang đứng ngay trước con trỏ.
struct Search {
    context: ITfContext,
    word: Rc<Word>,
    texts: Vec<String>,
    /// Khả năng thứ mấy, và chữ ấy.
    found: Rc<RefCell<Option<(usize, String)>>>,
    /// Sau nó là phần gợi ý trang tự điền.
    tip: Rc<Cell<bool>>,
}

#[implement(ITfEditSession)]
struct FindWord {
    inner: ThreadBound<Search>,
}

impl ITfEditSession_Impl for FindWord_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        guard(|| {
            let d = self.inner.get()?;
            // Trang chậm mấy phím thì phần sót lại là dạng cũ hơn những khả năng đã đoán.
            if d.word.doubled.borrow().is_some()
                && let Some(nudge) = d.texts.last()
                && let Some(range) = selected(&d.context, ec)?
            {
                let now = text_before(&range, ec);
                let (before, forms) = (d.word.before.borrow(), d.word.forms.borrow());
                if let Some(there) = left_behind(&now, &before, &forms, nudge) {
                    d.found.replace(Some((0, there.to_owned())));
                    d.tip.set(caret(&d.context, ec)?.is_none());
                    return Ok(());
                }
            }
            for (n, text) in d.texts.iter().enumerate() {
                if word_before_caret(&d.context, ec, text)?.is_some() {
                    d.found.replace(Some((n, text.clone())));
                    d.tip.set(caret(&d.context, ec)?.is_none());
                    break;
                }
            }
            Ok(())
        })
    }
}

/// Từ đang gõ, và con trỏ đã rời nó chưa.
struct Place {
    composition: ITfComposition,
    context: ITfContext,
    word: Rc<Word>,
    /// Xem [`check_word`].
    idle: bool,
    moved: Rc<Cell<bool>>,
}

#[implement(ITfEditSession)]
struct CaretCheck {
    inner: ThreadBound<Place>,
}

impl ITfEditSession_Impl for CaretCheck_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        guard(|| {
            let Place {
                composition,
                context: ctx,
                word,
                idle,
                moved,
            } = self.inner.get()?;
            let range = unsafe { composition.GetRange()? };
            let mut selection = [TF_SELECTION::default()];
            let mut fetched = 0u32;
            unsafe { ctx.GetSelection(ec, TF_DEFAULT_SELECTION, &mut selection, &mut fetched)? };
            let [first] = selection;
            let caret = ManuallyDrop::into_inner(first.range);
            let in_place = match (fetched, caret) {
                // Chỉ coi là "đã rời đi" khi con trỏ nằm ngoài từ đang gõ hoặc có vùng
                // bôi đen: ứng dụng đặt con trỏ ở đầu/giữa composition vẫn gõ tiếp được.
                (1, Some(caret)) => unsafe {
                    caret.IsEmpty(ec)?.as_bool()
                        && caret.CompareStart(ec, &range, TF_ANCHOR_START)? >= 0
                        && caret.CompareStart(ec, &range, TF_ANCHOR_END)? <= 0
                },
                // Ứng dụng không cho biết vùng chọn: giữ nguyên như cũ.
                _ => true,
            };
            moved.set(!in_place);
            if in_place && is_chromium(ctx) {
                let mut place = RECT::default();
                let mut clipped = BOOL::default();
                let view = unsafe { ctx.GetActiveView() };
                let known = view
                    .and_then(|v| unsafe { v.GetTextExt(ec, &range, &mut place, &mut clipped) });
                let first = || first_char_place(ctx, &range, ec);
                let last_key = word.place.borrow().clone();
                if known.is_ok() && torn(word, place, first) {
                    trace!("vùng ghép nhảy chỗ");
                } else if *idle {
                    // Ứng dụng có thể chưa vẽ xong: phím sau vẫn so với chỗ lúc có phím trước.
                    word.place.replace(last_key);
                }
            }
            Ok(())
        })
    }
}

/// Ô nhập không biết TSF (EDIT cổ điển, phần mềm cũ): Windows giả lập IMM32 cho nó và đánh
/// dấu context là "tạm thời" (cờ 0x4). Chromium cũng tự nhận là "tạm thời" nhưng kèm
/// `NOHIDDENTEXT` (0xc) và hiểu TSF thật: phát lại phím cho nó thì Enter bị mất.
pub(crate) fn is_imm32(ctx: &ITfContext) -> bool {
    unsafe { ctx.GetStatus() }.is_ok_and(|s| {
        s.dwStaticFlags & (TF_SS_TRANSITORY | TS_SS_NOHIDDENTEXT) == TF_SS_TRANSITORY
    })
}

/// Ô nhập của Chromium (Chrome, Edge, Electron…); xem [`is_imm32`].
pub(crate) fn is_chromium(ctx: &ITfContext) -> bool {
    let both = TF_SS_TRANSITORY | TS_SS_NOHIDDENTEXT;
    unsafe { ctx.GetStatus() }.is_ok_and(|s| s.dwStaticFlags & both == both)
}

/// Ô chỉ đọc: chữ không vào được, còn phím thì có thể là phím tắt của ứng dụng (tìm, sang trang).
pub(crate) fn is_read_only(ctx: &ITfContext) -> bool {
    unsafe { ctx.GetStatus() }.is_ok_and(|s| s.dwDynamicFlags & TF_SD_READONLY != 0)
}

/// Context do chính Windows dựng lên cho cửa sổ không biết TSF. Windows Terminal tự khai context
/// thật của nó là "tạm thời" y như vậy, chỉ khác ở hai bit cao này (đo trên Windows 11, không có
/// trong tài liệu). Không thấy bit nào thì coi là ô nhập thật: gõ được tiếng Việt như thường.
pub(crate) fn is_emulated(ctx: &ITfContext) -> bool {
    const BY_WINDOWS: u32 = 0xC000_0000;
    unsafe { ctx.GetStatus() }.is_ok_and(|s| s.dwDynamicFlags & BY_WINDOWS != 0)
}

/// Việc phải làm trước khi chốt từ vì phím `vk`, ở mọi chỗ chốt.
fn finish_word(state: &Shared, vk: u32, lparam: LPARAM) {
    if expand_symbols(state, vk, lparam) {
        return;
    }
    if !expand_macro(state, vk, lparam) {
        restore_word(state, vk, lparam);
    }
    remember_word(state, vk, lparam);
}

/// Phím này kết thúc một chữ tắt: ký tự của nó, `None` bên trong là Enter.
fn macro_end(vk: u32, lparam: LPARAM) -> Option<Option<char>> {
    if vk == u32::from(VK_PACKET.0) || command_down() {
        return None;
    }
    if vk == u32::from(VK_RETURN.0) {
        return Some(None);
    }
    key_char(vk, lparam).filter(|&c| ends_macro(c)).map(Some)
}

/// Từ sắp được chốt vì phím `vk` là khúc cuối của một chữ tắt có dấu câu ("g.h"): chốt như thường rồi
/// thay cả chữ tắt. Trả về `true` nếu sẽ thay.
fn expand_symbols(state: &Shared, vk: u32, lparam: LPARAM) -> bool {
    let s = &mut *state.borrow_mut();
    if s.ahead.is_empty() || s.symbols.is_empty() || s.composed != s.engine.current_word() {
        return false;
    }
    let Some(next) = macro_end(vk, lparam) else {
        return false;
    };
    let before = format!("{}{}", s.ahead, s.composed);
    let Some((typed, put)) = s.symbols.expand(&before, next) else {
        return false;
    };
    let Some(ahead) = typed.strip_suffix(s.composed.as_str()) else {
        return false;
    };
    let fix = Fix::Symbol {
        ahead: ahead.to_owned(),
        word: s.composed.clone(),
        put: with_time(&put),
    };
    s.fix = Some((fix, next.unwrap_or('\r')));
    s.recent = None;
    true
}

/// Phím `vk` tới khi không gõ dở từ nào, mà ngay trước con trỏ là một chữ tắt ("->", "t7"): thay nó
/// trước khi phím tới ứng dụng.
fn expand_symbols_before(state: &Shared, ctx: &ITfContext, vk: u32, lparam: LPARAM) {
    {
        let s = state.borrow();
        if s.english || !s.composed.is_empty() || s.macros.is_empty() {
            return;
        }
    }
    let Some(next) = macro_end(vk, lparam) else {
        return;
    };
    // Ở ô thường, chữ tắt toàn chữ cái đi theo từ đang gõ (xem [`expand_macro`]). Chữ cái vừa gõ đã hỏi loại ô rồi,
    // khỏi hỏi lại ở từng dấu cách.
    let (symbols, may_be_address) = {
        let s = state.borrow();
        let address = !s.vietnamese_in_password && s.purpose == Purpose::Address;
        (s.symbols.end_in_symbol(), address)
    };
    if !symbols && !may_be_address || keyboard_disabled(ctx) || is_imm32(ctx) || is_read_only(ctx) {
        return;
    }
    let words = match purpose_of(state, ctx) {
        Purpose::Hidden => return,
        Purpose::Address => !state.borrow().vietnamese_in_password,
        Purpose::Text => false,
    };
    // Dấu chấm và các dấu khác là một phần của địa chỉ: chưa gõ xong chữ tắt.
    let inside = words && next.is_some_and(|c| !matches!(c, ' ' | ',' | ';'));
    if inside || !symbols && !words {
        return;
    }
    let fix = Fix::Look { next, words };
    correct_text(state, ctx, fix, next.unwrap_or('\r'), String::new(), "");
}

/// Điền `{ngày}`, `{giờ}` trong nội dung gõ tắt.
fn with_time(text: &str) -> String {
    fill_time(text, || {
        let t = unsafe { GetLocalTime() };
        [t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute]
    })
}

/// Từ sắp được chốt vì phím `vk`: là gõ tắt thì thay bằng nội dung của nó. Trả về `true` nếu
/// đã thay.
fn expand_macro(state: &Shared, vk: u32, lparam: LPARAM) -> bool {
    {
        let s = state.borrow();
        if s.macros.is_empty() || s.glued || s.composed != s.engine.current_word() {
            return false;
        }
    }
    if macro_end(vk, lparam).is_none() {
        return false;
    }
    let s = &mut *state.borrow_mut();
    let Some(text) = s.macros.expand(&s.composed, &s.engine.current_keys()) else {
        return false;
    };
    s.composed = with_time(&text);
    true
}

/// Gõ xong một từ bằng dấu cách, dấu câu, Enter, Tab: từ có dấu mà không phải tiếng Việt
/// ("ýe", "ủe") được trả lại nguyên phím (yes, user). Mũi tên, Ctrl+… thì để yên chữ đang thấy.
fn restore_word(state: &Shared, vk: u32, lparam: LPARAM) {
    if vk == u32::from(VK_PACKET.0) || command_down() || key_char(vk, lparam).is_none() {
        return;
    }
    let s = &mut *state.borrow_mut();
    if s.composed != s.engine.current_word() {
        return;
    }
    let function = s.function_place && key_char(vk, lparam) == Some('(');
    if function {
        s.composed = s.engine.current_keys();
    } else if let Some(keys) = s.engine.restored(key_char(vk, lparam)) {
        s.composed = keys;
    }
}

/// Nhớ từ sắp được chốt vì phím `vk`, nếu là dấu cách, dấu câu…: xoá lùi về là sửa tiếp được
/// ("viêt", dấu cách, xoá lùi, "j" → "việt"). Từ vừa thay bằng gõ tắt thì không.
fn remember_word(state: &Shared, vk: u32, lparam: LPARAM) {
    let next = key_char(vk, lparam).filter(|_| vk != u32::from(VK_PACKET.0) && !command_down());
    let printable = next.is_some_and(|c| !c.is_control());
    let mut s = state.borrow_mut();
    let keys = s.engine.current_keys();
    let restored = s
        .engine
        .restored(key_char(vk, lparam))
        .is_some_and(|k| k == s.composed);
    let whole = !keys.is_empty() && (restored || s.composed == s.engine.current_word());
    s.recent = (printable && whole).then_some(keys);
    let word = s.recent.is_some().then(|| s.composed.clone());
    s.behind.start(word.as_deref());
    if let Some(c) = next.filter(|_| whole) {
        s.fix = s.engine.end_word(c).map(|e| (Fix::Earlier(e), c));
        s.told = printable;
    }
}

/// Vừa xoá lùi về một từ đã chốt, hoặc từ đang gõ bị ứng dụng chốt ngang, rồi gõ tiếp chữ:
/// mở lại từ đó, để phím dấu có tác dụng.
/// Chữ đứng trước con trỏ không phải từ đã nhớ thì thôi, phím bắt đầu từ mới như thường.
/// `false`: ứng dụng chưa kịp xoá, phím phải đợi rồi thử lại.
fn reopen_word(state: &Shared, ctx: &ITfContext) -> bool {
    /// Trình duyệt báo lại chữ sau khi trang phá từ thì cần chừng ấy.
    const CUT_SETTLES: Duration = Duration::from_millis(100);
    let (tid, keys, cut) = {
        let mut s = state.borrow_mut();
        let went_back = std::mem::take(&mut s.went_back);
        let cut_short = std::mem::take(&mut s.cut_short);
        if !s.composed.is_empty() {
            return true;
        }
        let keys = (s.recent.clone()).filter(|_| went_back || cut_short.is_some());
        (s.client_id, keys, cut_short.filter(|_| !went_back))
    };
    let Some(keys) = keys else { return true };
    let session: ITfEditSession = ReopenSession {
        inner: ThreadBound::new((state.clone(), ctx.clone(), keys, cut.is_some())),
    }
    .into();
    let flags = TF_CONTEXT_EDIT_CONTEXT_FLAGS(TF_ES_SYNC.0 | TF_ES_READWRITE.0);
    let result = unsafe { ctx.RequestEditSession(tid, &session, flags) };
    let opened = state.borrow().composition().is_some();
    trace!("mở lại từ: {result:?}, được: {opened}");
    // Trang vừa phá từ thì chữ đọc được còn là chữ cũ.
    if !opened && cut.is_some_and(|at| at.elapsed() < CUT_SETTLES) && is_chromium(ctx) {
        state.borrow_mut().cut_short = cut;
        return false;
    }
    if !opened {
        // Thả sau khi hết `borrow`, nên không gộp vào một câu lệnh.
        let old = state.borrow_mut().leave_word();
        drop(old);
    }
    let mut s = state.borrow_mut();
    let late = s.behind.take_late();
    s.went_back |= late;
    !late
}

#[implement(ITfEditSession)]
struct ReopenSession {
    /// `bool`: từ phải còn nguyên (chưa xoá lùi thì thiếu chữ nghĩa là con trỏ đã đi chỗ khác).
    inner: ThreadBound<(Shared, ITfContext, String, bool)>,
}

impl ITfEditSession_Impl for ReopenSession_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        guard(|| {
            let (state, ctx, keys, whole) = self.inner.get()?;
            // Ô phá vùng ghép có thể đang bôi đen phần gợi ý sau từ: mở lại cả phần ấy (xem [`word_before_caret`]).
            let bare = state.borrow().bare_word.is_some();
            // Trang phá từ rồi mà vẫn còn nhận vài phím sau đó thì chữ cũ nằm lại trước từ, "việ" thành "vviệ".
            let left = if *whole && is_chromium(ctx) {
                selected(ctx, ec)?.and_then(|range| {
                    let all = text_before(&range, ec);
                    let (wrong, put) = (state.borrow().settled.as_ref())?.repeated(&all)?;
                    let back = coding::units(&wrong) as i32;
                    Some((wrong, back, put))
                })
            } else {
                None
            };
            let place = if bare || left.is_some() {
                selected(ctx, ec)?
            } else {
                caret(ctx, ec)?
            };
            let Some(caret) = place else {
                return Ok(());
            };
            // Đọc dư một ký tự để biết từ có dính liền chữ đứng trước không.
            let range = unsafe { caret.Clone()? };
            unsafe { range.Collapse(ec, TF_ANCHOR_START)? };
            let mut moved = 0;
            let mut buf = [0u16; behind::SEEN];
            let mut read = 0;
            unsafe {
                range.ShiftStart(ec, -(buf.len() as i32), &mut moved, std::ptr::null())?;
                range.GetText(ec, 0, &mut buf, &mut read)?;
            }
            let before = &buf[..(read as usize).min(buf.len())];
            // Phải đọc được đúng phần đã lùi qua (ảnh, đối tượng nhúng… làm lệch vị trí).
            if before.len() != moved.unsigned_abs() as usize {
                return Ok(());
            }
            let before: Vec<char> = coding::read(before).chars().collect();
            let len = before.iter().rev().take_while(|c| glues_word(**c)).count();
            let word: String = before[before.len() - len..].iter().collect();
            let back = coding::units(&word) as i32;
            let (shown, back, word) = left.unwrap_or_else(|| (word.clone(), back, word));
            {
                let s = &mut *state.borrow_mut();
                let options = s.engine.options();
                let was = |text: &str| {
                    (1..keys.len())
                        .filter_map(|n| keys.get(..n))
                        .any(|keys| convert(keys, options) == text)
                };
                if !*whole && s.behind.notice(&before, was) {
                    return Ok(());
                }
                if !s.engine.resume(keys, &word) {
                    return Ok(());
                }
                if *whole && s.engine.current_keys().len() != keys.len() {
                    s.engine.reset();
                    return Ok(());
                }
            }
            let range = unsafe { caret.Clone()? };
            unsafe { range.ShiftStart(ec, -back, &mut moved, std::ptr::null())? };
            let ctx_comp: ITfContextComposition = ctx.cast()?;
            let sink: ITfCompositionSink = CompositionSink {
                state: ThreadBound::new(state.clone()),
            }
            .into();
            let started = unsafe { ctx_comp.StartComposition(ec, &range, &sink)? };
            let mut s = state.borrow_mut();
            if shown != word {
                s.bare_word = Some(word.clone());
            }
            s.word.composition.replace(Some(started));
            s.word.context.replace(Some(ctx.clone()));
            s.word.shown.replace(shown);
            s.word.bare.set(s.bare_word.is_some());
            s.composed = word;
            let before = text_before(&range, ec);
            s.remember_ahead(&before);
            read_sentence(&mut s, &before);
            s.glued = false;
            s.function_place = false;
            Ok(())
        })
    }
}

/// Phím này sẽ vượt lên trước chữ vừa chốt. `VK_PACKET` thì đành cho qua: không phát lại
/// được vì ký tự của nó không nằm trong thông điệp phím.
fn waits_in_queue(ctx: &ITfContext, vk: u32) -> bool {
    vk != u32::from(VK_PACKET.0) && is_imm32(ctx)
}

/// Chốt từ ở ô IMM32. Chữ chốt tới ô bằng thông điệp xếp hàng, chậm hơn phím được thả qua:
/// để phím đi thẳng thì "Việt " thành " Việt", Enter xuống dòng trước chữ, Ctrl+S lưu thiếu
/// từ cuối. Nên dấu cách, dấu câu, chữ số được chốt cùng từ; phím khác thì phát lại, tới sau
/// chữ vừa chốt. Trả về `true` nếu đã nhận phím.
fn commit_in_order(state: &Shared, ctx: &ITfContext, vk: u32, lparam: LPARAM) -> bool {
    let printable = key_char(vk, lparam).filter(|c| !command_down() && !c.is_control());
    if let Some(c) = printable {
        state.borrow_mut().composed.push(c);
        return update_or_give_up(state, ctx, true);
    }
    if !update_or_give_up(state, ctx, true) {
        return false;
    }
    if vk == u32::from(VK_RETURN.0) && drops_early_enter() && late::send_later(state, vk, lparam) {
        return true;
    }
    if !queue::send_after_text(vk, lparam) {
        return resend_key(vk, lparam);
    }
    // Phím không quay lại đây nữa: kể luôn cho engine.
    let _ = classify(state, Some(ctx), vk, lparam);
    true
}

/// Dấu cách, dấu câu phải chốt cùng từ trong Notepad mới. Nó chèn một phím được thả qua chậm tới vài
/// chục ms và khoá văn bản trong lúc đó: chữ gõ ngay sau dấu cách phải xếp hàng rồi chen lên trước
/// ("thank youf or"). Các ký tự khác thì vẫn thả qua, vì Notepad dùng chúng để định dạng ("**đậm**").
///
/// GTK (GIMP, Inkscape…) xếp phím được thả qua vào hàng đợi của nó, còn chữ bộ gõ chốt thì chèn ngay: đang khựng
/// thì từ sau vượt lên trước dấu câu, `(xyz). "pqr"` thành `(xyz)pqr". "`. Nên mọi ký tự nối tiếp một từ đều đi
/// cùng đường với chữ. Ký tự không theo ngay sau từ nào có thể là phím tắt (vừa bấm chuột ra bản vẽ), vẫn thả qua.
fn goes_along(state: &Shared, action: KeyAction, vk: u32, lparam: LPARAM) -> Option<char> {
    if vk == u32::from(VK_PACKET.0) || command_down() {
        return None;
    }
    let c = key_char(vk, lparam)?;
    let follows = match action {
        KeyAction::CommitAndPass => true,
        KeyAction::Pass => state.borrow().along,
        _ => false,
    };
    if !follows || c.is_control() {
        return None;
    }
    /// Lâu hơn thì GTK đã nhận xong phím trước, chẳng còn gì để vượt.
    const RUN_MS: u64 = 1000;
    let soon = {
        let s = state.borrow();
        unsafe { GetTickCount64() }.saturating_sub(s.along_at) < RUN_MS
    };
    let wanted = match action {
        _ if is_gtk_class(&focused_class()) => action == KeyAction::CommitAndPass || soon,
        KeyAction::Pass => c == ' ' && focused_class() == "RichEditD2DPT",
        _ => {
            matches!(c, ' ' | ',' | '.' | ';' | ':' | '?' | '!')
                && focused_class() == "RichEditD2DPT"
        }
    };
    wanted.then_some(c)
}

/// Cửa sổ của GTK 3 hay GTK 4.
pub(crate) fn is_gtk_class(class: &str) -> bool {
    class.to_ascii_lowercase().starts_with("gdk")
}

/// Phím đang tới chỗ không nhập chữ: danh sách (gõ chữ là để nhảy tới mục), nút bấm, game, trình
/// phát video, phần mềm có phím tắt một chữ cái… Windows giả lập ô nhập IMM32 cho mọi cửa sổ, nên
/// nếu bộ gõ gom phím ở đó thì phím không tới nơi, còn chữ hiện trong một ô tạm ở góc trên bên trái
/// màn hình.
fn focus_takes_no_text(ctx: &ITfContext, repeat: bool) -> bool {
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    let asked = unsafe { GetGUIThreadInfo(GetCurrentThreadId(), &mut info) };
    // Có con trỏ nhập chữ của Windows: chắc chắn là ô nhập.
    if asked.is_err() || belongs_here(info.hwndCaret) {
        return false;
    }
    is_list_or_button(&focused_class())
        || (is_emulated(ctx) && !places_composition(unsafe { GetFocus() }, repeat))
}

/// Cửa sổ còn sống và thuộc tiến trình này. Windows 11 có lúc báo cho luồng mới một con trỏ nhập chữ
/// nằm ở cửa sổ đã huỷ của tiến trình khác.
pub(crate) fn belongs_here(window: HWND) -> bool {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    process == unsafe { GetCurrentProcessId() }
}

/// Cửa sổ tự vẽ có biết hiện chữ đang ghép không. Phần mềm tự vẽ ô nhập phải cho bộ gõ biết chỗ
/// hiện chữ, hoặc nhận việc tự hiện chữ, muộn nhất là lúc bộ gõ bắt đầu ghép; game, trình phát
/// video… thì để mặc Windows lo.
///
/// `repeat`: phím đang giữ tự lặp (giữ W để chạy trong game), vẫn là câu trả lời của lần bấm đầu.
fn places_composition(window: HWND, repeat: bool) -> bool {
    /// Trong khoảng này thì dùng lại câu trả lời trước: Windows hỏi mỗi phím hai lần.
    const YES_MS: u64 = 300;
    /// Cửa sổ không nhập chữ (game): mỗi lần hỏi là một thông điệp ghép chữ giả, chơi liên tục thì không hỏi mãi.
    const NO_MS: u64 = 2000;
    if window.is_invalid() || composition_place(window) != Some(CFS_DEFAULT) {
        return true;
    }
    let now = unsafe { GetTickCount64() };
    let (asked, at, answer) = PLACES.get();
    let keep = if answer { YES_MS } else { NO_MS };
    if asked == window.0 as isize && (repeat || now.saturating_sub(at) < keep) {
        return answer;
    }
    let draws = draws_composition(window);
    let answer = draws || composition_place(window) != Some(CFS_DEFAULT);
    trace!(
        "cửa sổ tự vẽ {}: tự hiện chữ {draws}, nhập chữ {answer}",
        focused_class()
    );
    PLACES.set((window.0 as isize, now, answer));
    answer
}

thread_local! {
    /// Cửa sổ vừa hỏi, lúc hỏi và câu trả lời của [`places_composition`].
    static PLACES: Cell<(isize, u64, bool)> = const { Cell::new((0, 0, false)) };
}

/// Các phím game dùng để mở, đóng khung trò chuyện: chữ cái sau đó phải hỏi lại cửa sổ.
fn may_open_text(vk: u32) -> bool {
    [VK_RETURN, VK_ESCAPE, VK_TAB, VK_OEM_2]
        .iter()
        .any(|k| u32::from(k.0) == vk)
}

/// Báo cho cửa sổ một lần ghép chữ bị bỏ ngang (chuyện mà phần mềm nào cũng gặp), xem nó tự hiện
/// chữ hay để mặc Windows.
fn draws_composition(window: HWND) -> bool {
    let left = is_left_to_windows(window, WM_IME_STARTCOMPOSITION, LPARAM(0));
    unsafe { SendMessageW(window, WM_IME_ENDCOMPOSITION, None, None) };
    left == Some(false)
}

/// Cửa sổ kiểu cũ (ANSI) nhận mỗi ký tự là một mã trong bảng mã của Windows, mà bảng mã thường dùng
/// không có đủ chữ Việt: "Việt đường" thành "Vi?t du?ng". Trình soạn VBA của Office, phần mềm viết
/// bằng VB6, MFC cũ là loại này. Thà để phím đi thẳng còn hơn làm mất chữ.
fn focus_loses_letters() -> bool {
    thread_local! {
        static LAST: Cell<(isize, bool)> = const { Cell::new((0, false)) };
    }
    let window = unsafe { GetFocus() };
    if window.is_invalid() || unsafe { IsWindowUnicode(window) }.as_bool() || code_page_is_enough()
    {
        return false;
    }
    let (asked, answer) = LAST.get();
    if asked == window.0 as isize {
        return answer;
    }
    let class = focused_class();
    // RichEdit lúc nào cũng chứa chữ Unicode, dù cửa sổ là kiểu cũ.
    let rich = class.to_ascii_lowercase().contains("rich");
    let answer = class == "VbaWindow" || !rich && !reads_unicode(window);
    trace!("cửa sổ kiểu cũ {class}: mất chữ Việt {answer}");
    LAST.set((window.0 as isize, answer));
    answer
}

/// Bảng mã của Windows có đủ các chữ bộ gõ sẽ đưa ra: người dùng bật UTF-8 cho cả hệ thống, hoặc ứng dụng dùng font cũ
/// mà bảng mã là Tây Âu (mỗi mã của TCVN3, VNI Windows là một chữ Latin-1).
fn code_page_is_enough() -> bool {
    const WESTERN: u32 = 1252;
    let page = unsafe { GetACP() };
    page == CP_UTF8 || page == WESTERN && !coding::is_unicode()
}

/// Cửa sổ kiểu cũ mà vẫn nhận đủ chữ: nhận `WM_UNICHAR`, hoặc tự hiện, tự lấy chữ của bộ gõ. Cửa sổ
/// để mặc Windows thì Windows đổi chữ sang bảng mã rồi mới đưa cho nó.
fn reads_unicode(window: HWND) -> bool {
    let nothing = Some(WPARAM(UNICODE_NOCHAR as usize));
    if unsafe { SendMessageW(window, WM_UNICHAR, nothing, None) }.0 != 0 {
        return true;
    }
    if draws_composition(window) {
        return true;
    }
    // Báo "có chữ vừa chốt" lúc không có chữ nào: ai nhận việc thì thấy rỗng và thôi.
    let done = LPARAM(GCS_RESULTSTR.0 as isize);
    is_left_to_windows(window, WM_IME_COMPOSITION, done) != Some(true)
}

/// Gửi cho cửa sổ một thông điệp ghép chữ, xem nó để mặc Windows lo không: để mặc thì Windows chuyển
/// thông điệp tới cửa sổ bộ gõ mặc định của luồng. `None` nếu không theo dõi được.
fn is_left_to_windows(window: HWND, message: u32, lparam: LPARAM) -> Option<bool> {
    thread_local! {
        static WATCHED: Cell<(u32, bool)> = const { Cell::new((0, false)) };
    }
    unsafe extern "system" fn watch(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code >= 0 && lparam.0 != 0 {
            let sent = unsafe { &*(lparam.0 as *const CWPSTRUCT) };
            if sent.message == WATCHED.get().0
                && sent.hwnd == unsafe { ImmGetDefaultIMEWnd(sent.hwnd) }
            {
                WATCHED.set((sent.message, true));
            }
        }
        unsafe { CallNextHookEx(None, code, wparam, lparam) }
    }
    WATCHED.set((message, false));
    unsafe {
        let hook = SetWindowsHookExW(WH_CALLWNDPROC, Some(watch), None, GetCurrentThreadId());
        SendMessageW(window, message, None, Some(lparam));
        let hook = hook.ok()?;
        let _ = UnhookWindowsHookEx(hook);
    }
    Some(WATCHED.get().1)
}

/// Kiểu đặt chỗ hiện chữ đang ghép. `None` nếu cửa sổ không có bộ gõ kiểu IMM32.
fn composition_place(window: HWND) -> Option<u32> {
    unsafe {
        let imc = ImmGetContext(window);
        if imc.is_invalid() {
            return None;
        }
        let mut form = COMPOSITIONFORM::default();
        // Chưa ai đặt thì Windows trả lời "không có": cũng là chưa đặt.
        let set = ImmGetCompositionWindow(imc, &mut form).as_bool();
        let _ = ImmReleaseContext(window, imc);
        Some(if set { form.dwStyle } else { CFS_DEFAULT })
    }
}

/// Tên lớp cửa sổ là loại chỉ để chọn, bấm. WinForms, Delphi… thêm chữ quanh tên gốc
/// (`WindowsForms10.SysListView32.app.0…`) nên chỉ cần có chứa.
fn is_list_or_button(class: &str) -> bool {
    const KINDS: [&str; 11] = [
        // File Explorer, hộp Mở/Lưu file.
        "directuihwnd",
        "shelldll_defview",
        "syslistview32",
        "systreeview32",
        "systabcontrol32",
        "toolbarwindow32",
        "msctls_trackbar32",
        "listbox",
        "combolbox",
        // Ô sổ xuống chỉ để chọn; loại gõ được thì con trỏ nằm ở ô "Edit" bên trong.
        "combobox",
        "button",
    ];
    let class = class.to_ascii_lowercase();
    KINDS.iter().any(|kind| class.contains(kind))
}

/// Ứng dụng viết bằng winit (egui: ArtCraft…, tên lớp cửa sổ mặc định "Window Class") có thể bỏ
/// Enter tới cùng khung hình với chữ vừa chốt: từ được chốt nhưng không xuống dòng.
fn drops_early_enter() -> bool {
    focused_class() == "Window Class"
}

/// Tên lớp của cửa sổ đang nhận phím.
pub(crate) fn focused_class() -> String {
    let mut name = [0u16; 128];
    let n = unsafe { GetClassNameW(GetFocus(), &mut name) }.max(0) as usize;
    String::from_utf16_lossy(name.get(..n).unwrap_or_default())
}

/// Phím bổ trợ (Ctrl, Shift, Alt) đang giữ theo hàng đợi thông điệp.
pub(crate) fn held() -> [bool; 3] {
    [VK_CONTROL.0, VK_SHIFT.0, VK_MENU.0].map(is_down)
}

/// Phím bổ trợ lúc này người dùng đang giữ mà không có trong `held`: [`send_key`] sẽ tạm nhả ra.
pub(crate) fn held_besides(held: [bool; 3]) -> [bool; 3] {
    let mut index = 0;
    [VK_CONTROL.0, VK_SHIFT.0, VK_MENU.0].map(|vk| {
        let was = held.get(index).copied().unwrap_or(false);
        index += 1;
        !was && unsafe { GetAsyncKeyState(i32::from(vk)) } < 0
    })
}

/// Phát lại một phím, kèm các phím bổ trợ đang giữ lúc nó được bấm (có thể đã thả rồi).
fn resend_key(vk: u32, lparam: LPARAM) -> bool {
    send_key(vk, lparam, held(), 0)
}

/// Phát phím `vk` với đúng các phím bổ trợ `held`, dù lúc này đang giữ phím khác. `mark` đi kèm để nhận lại nó.
pub(crate) fn send_key(vk: u32, lparam: LPARAM, held: [bool; 3], mark: usize) -> bool {
    let down = |vk: u16| unsafe { GetAsyncKeyState(i32::from(vk)) } < 0;
    let scan = ((lparam.0 >> 16) & 0xff) as u16;
    let extended = if lparam.0 & (1 << 24) != 0 {
        KEYEVENTF_EXTENDEDKEY
    } else {
        KEYBD_EVENT_FLAGS(0)
    };
    let released: Vec<u16> = [VK_CONTROL.0, VK_SHIFT.0, VK_MENU.0]
        .into_iter()
        .zip(held)
        .filter(|&(m, held)| held && !down(m))
        .map(|(m, _)| m)
        .collect();
    // Vừa giữ thêm sau lúc bấm (Shift cho chữ hoa đầu dòng sau): tạm nhả, xong thì giữ lại.
    let [ctrl, shift, alt] = held;
    let extra = [
        (ctrl, VK_LCONTROL.0, VK_RCONTROL.0),
        (shift, VK_LSHIFT.0, VK_RSHIFT.0),
        (alt, VK_LMENU.0, VK_RMENU.0),
    ]
    .map(|(held, left, right)| {
        let mut sides = vec![left, right];
        sides.retain(|&m| !held && down(m));
        sides
    });
    lift::watch(&extra);
    let extra = extra.concat();
    let again = |flags| {
        extra
            .iter()
            .map(move |&m| key_input(m, 0, flags, lift::MARK))
    };
    let mut inputs: Vec<INPUT> = Vec::with_capacity(8);
    inputs.extend(again(KEYEVENTF_KEYUP));
    let none = KEYBD_EVENT_FLAGS(0);
    inputs.extend(released.iter().map(|&m| key_input(m, 0, none, mark)));
    if down(vk as u16) {
        // Ngón tay chưa nhấc: phím phát lại thành phím tự lặp, Enter như thế thì Chromium không xuống dòng.
        inputs.push(key_input(
            vk as u16,
            scan,
            extended | KEYEVENTF_KEYUP,
            EXTRA_UP,
        ));
    }
    inputs.push(key_input(vk as u16, scan, extended, mark));
    // Luôn kèm lần nhả: lần nhả thật có thể đã qua trước, phím sẽ bị coi là còn giữ.
    inputs.push(key_input(vk as u16, scan, extended | KEYEVENTF_KEYUP, mark));
    let up = |&m: &u16| key_input(m, 0, KEYEVENTF_KEYUP, mark);
    inputs.extend(released.iter().rev().map(up));
    inputs.extend(again(none));
    let sent = send_inputs(&inputs);
    trace!("phát lại một phím: {sent}/{}", inputs.len());
    sent > released.len() + extra.len()
}

fn key_input(vk: u16, scan: u16, flags: KEYBD_EVENT_FLAGS, mark: usize) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: scan,
                dwFlags: flags,
                dwExtraInfo: mark,
                ..Default::default()
            },
        },
    }
}

fn send_inputs(inputs: &[INPUT]) -> usize {
    unsafe { SendInput(inputs, size_of::<INPUT>() as i32) as usize }
}

/// Nhả hẳn các phím bổ trợ này (xem [`lift`]).
pub(crate) fn release_keys(keys: &[u16]) {
    let up = |&m: &u16| key_input(m, 0, KEYEVENTF_KEYUP, lift::MARK);
    send_inputs(&keys.iter().map(up).collect::<Vec<_>>());
}

/// Xử lý một phím, vừa bấm hay đã đợi trong hàng (xem [`late`]). `true`: bộ gõ đã nhận.
pub(crate) fn handle(state: &Shared, ctx: Option<&ITfContext>, vk: u32, lparam: LPARAM) -> bool {
    let eaten = act_on(state, ctx, vk, lparam);
    watch(state, ctx);
    eaten
}

/// Không còn phím nào nữa thì lát sau nhìn lại từ vừa ghi (xem [`pause`]).
fn watch(state: &Shared, ctx: Option<&ITfContext>) {
    if ctx.is_some_and(|ctx| is_unsure(state, ctx)) {
        pause::start(state);
    }
}

fn act_on(state: &Shared, ctx: Option<&ITfContext>, vk: u32, lparam: LPARAM) -> bool {
    // Shift, Ctrl… không ghi gì. Giữ lại rồi phát lại thì phím sau không còn thấy chúng đang được giữ.
    let writes = !is_modifier(vk);
    if let Some(checked) = writes.then(|| has_checked(state, vk, lparam)).flatten() {
        return !checked;
    }
    let filled = writes && ctx.is_some_and(|ctx| may_be_filled(state, ctx, vk, lparam));
    let native = writes && is_native(state, ctx, vk, lparam);
    // Phím trang tự làm thì khỏi đợi trang, trừ phím bị giữ được trả ra (người gõ không bấm dồn dập như thế), và phím
    // tới ngay sau lúc bộ gõ ghi lại từ: trang sắp gán lại chữ cũ đè lên nó.
    let wrote = state.borrow().word.wrote.get();
    let left = native && wrote.is_none_or(|at| at.elapsed() >= SETTLE);
    let hurried = if late::is_waiting() {
        !command_down()
    } else {
        !left && may_write(state, vk, lparam)
    };
    let too_soon = writes && hurried && ctx.is_some() && !is_settled(state);
    if too_soon && late::wait_for_text(state, vk, lparam) {
        return true;
    }
    if let Some(ctx) = ctx
        && !drop_if_caret_moved(state, ctx)
    {
        end_composition_async(state);
    }
    let wait = || late::wait_for_text(state, vk, lparam);
    if writes && ctx.is_some_and(|ctx| mend(state, ctx, native, wait)) {
        return true;
    }
    if writes {
        state.borrow_mut().touched = Some(Instant::now());
    }
    let action = classify(state, ctx, vk, lparam);
    stop_comparing(state, action, vk, lparam);
    let Some(ctx) = ctx else { return false };
    match action {
        KeyAction::CommitAndPass => finish_word(state, vk, lparam),
        KeyAction::Pass => expand_symbols_before(state, ctx, vk, lparam),
        _ => {}
    }
    let along = goes_along(state, action, vk, lparam);
    {
        let mut s = state.borrow_mut();
        s.along = along.is_some();
        s.along_at = unsafe { GetTickCount64() };
        if let Some(c) = along {
            s.composed.push(c);
            // Dấu cách đứng một mình: `classify` đã kể nó cho engine rồi.
            s.told |= action == KeyAction::Pass;
        }
    }
    if along.is_some() {
        return update_or_give_up(state, ctx, true);
    }
    match action {
        KeyAction::Pass => false,
        KeyAction::CommitAndPass if waits_in_queue(ctx, vk) => {
            commit_in_order(state, ctx, vk, lparam)
        }
        KeyAction::CommitAndPass => {
            let rewrites = must_rewrite(state, vk, lparam);
            let done = update_or_give_up(state, ctx, true);
            let check = done && (rewrites || filled && state.borrow().settled.is_some());
            if check && late::wait_for_text(state, vk, lparam) {
                state.borrow_mut().checking = Some((vk, Instant::now()));
                return true;
            }
            false
        }
        KeyAction::Char(c) => {
            // Từ mới phải tới sau các phím ứng dụng còn cất.
            let first = state.borrow().composed.is_empty();
            if first && backlog::is_pending() && late::wait_for_keys(state, vk, lparam) {
                return true;
            }
            if first && !is_shown(state, ctx) && late::wait_for_text(state, vk, lparam) {
                return true;
            }
            let opened = state.borrow().opening.has_letters();
            if opened && is_imm32(ctx) {
                grid::adopt(state);
            }
            if !reopen_word(state, ctx) {
                if late::wait_for_text(state, vk, lparam) {
                    return true;
                }
                let mut s = state.borrow_mut();
                s.went_back = false;
                s.behind.missed();
            }
            let raised = if state.borrow().composed.is_empty() {
                match capital::raise(state, ctx, c) {
                    Err(Busy) if late::wait_for_text(state, vk, lparam) => return true,
                    raised => raised.ok().flatten(),
                }
            } else {
                None
            };
            let (typed, c) = (c, raised.unwrap_or(c));
            // Chỉ "w" cần biết: "65w" là đơn vị, không phải "65ư".
            let number = matches!(c, 'w' | 'W') && is_after_digit(state, ctx);
            let (full, fresh) = {
                let s = &mut *state.borrow_mut();
                let fresh = s.composed.is_empty().then(|| s.word.clone());
                if number {
                    s.engine.follows_digit();
                }
                let mut longer = s.composed.clone();
                // Trang nhân đôi từ thì chữ trong ô khác từ đang gõ: phải ghi lại.
                let same = s.word.shown.borrow().to_lowercase() == longer.to_lowercase();
                longer.push(c);
                s.engine.push_key(c).apply_to(&mut s.composed);
                s.capitals.raised = raised.map(|capital| (capital, typed));
                // Ô phá vùng ghép mà phím này chỉ nối thêm một chữ: để trang tự gõ. Không ghi gì thì không có gì để
                // trang phá.
                let there = s.word.bare.get() && s.word.composition.borrow().is_none();
                s.word.native.set(s.composed == longer && raised.is_none());
                s.word.raised.set(raised.is_some());
                if there && same && fresh.is_none() && s.composed == longer {
                    s.word.shown.replace(longer);
                    late::caught_up();
                    return false;
                }
                // Từ mới: ứng dụng chốt ngang nó thì từ trước không còn để đối chiếu.
                s.behind.start(None);
                let full = s.engine.is_overflowing() && s.composed.chars().count() >= LONG_PIECE;
                (full, fresh)
            };
            let word = state.borrow().word.clone();
            let written = update(state, ctx, full);
            // Lần sửa còn xếp hàng thì phải tự ghi: phím này đã được nhận.
            word.native.set(false);
            let left_to_page = word.left_to_page.take();
            let done = written.is_ok();
            if let Err(error) = written {
                end_composition_async(state);
                // Trang web vừa tự điền phần gợi ý mà chưa kịp báo lại chữ mới: chưa có gì được ghi, lát nữa gõ lại
                // phím này. Thả nó đi thẳng thì từ bị cắt đôi.
                let untouched = fresh.is_some_and(|word| word.shown.borrow().is_empty());
                if untouched && error.code() == TF_E_INVALIDPOS {
                    return late::wait_for_text(state, vk, lparam);
                }
            }
            late::caught_up();
            if left_to_page {
                return false;
            }
            if !full && done && is_imm32(ctx) {
                click::watch(state);
            }
            if full {
                state.borrow_mut().engine.skip_rest_of_word();
            }
            done
        }
        KeyAction::UndoMarks => {
            {
                let s = &mut *state.borrow_mut();
                if let Some(edit) = s.engine.undo_marks() {
                    edit.apply_to(&mut s.composed);
                }
            }
            update_or_give_up(state, ctx, false)
        }
        KeyAction::Capital(c) => {
            let typed = key_char(vk, lparam).unwrap_or(c);
            capital::type_out(state, ctx, c, typed)
        }
        KeyAction::Lower => capital::lower(state, ctx),
        KeyAction::Backspace if state.borrow().capitals.raised.is_some() => {
            if let Some((_, typed)) = capital::refuse(state) {
                let s = &mut *state.borrow_mut();
                s.engine.reset();
                s.composed.clear();
                s.engine.push_key(typed).apply_to(&mut s.composed);
                s.word.native.set(false);
            }
            update_or_give_up(state, ctx, false)
        }
        KeyAction::Backspace => {
            // Ô phá vùng ghép: để trang tự xoá. Trang nào điền sẵn gợi ý thì nhìn đúng phím này mà thôi điền; bộ gõ ghi
            // hộ thì nó lại điền tiếp, xoá mãi không hết.
            let word = state.borrow().word.clone();
            let bare = word.bare.get() && word.composition.borrow().is_none();
            if bare {
                let keys = state.borrow().engine.current_keys();
                word.erased.borrow_mut().get_or_insert(keys);
            }
            if bare && word.tip.take() {
                return false;
            }
            let (plain, empty) = {
                let s = &mut *state.borrow_mut();
                // Trang nhân đôi từ thì chữ trong ô khác từ đang gõ: phải ghi lại.
                let same = word.shown.borrow().to_lowercase() == s.composed.to_lowercase();
                let mut left = s.composed.clone();
                left.pop();
                match s.engine.backspace() {
                    Some(edit) => edit.apply_to(&mut s.composed),
                    None => {
                        s.composed.pop();
                    }
                }
                (same && s.composed == left, s.composed.is_empty())
            };
            if bare && plain {
                word.shown.replace(state.borrow().composed.clone());
                if empty {
                    let mut s = state.borrow_mut();
                    s.told = true;
                    let old = s.leave_word();
                    drop(s);
                    drop(old);
                }
                return false;
            }
            update_or_give_up(state, ctx, empty)
        }
    }
}

/// Từ sắp gõ dính liền một chữ số. Hỏi lại chữ đứng trước con trỏ: ứng dụng có thể đã xoá ô hay dời con trỏ từ lúc gõ
/// chữ số. Ô không cho đọc thì đành tin phím vừa gõ.
fn is_after_digit(state: &Shared, ctx: &ITfContext) -> bool {
    let typed = {
        let s = state.borrow();
        if !s.composed.is_empty() {
            return false;
        }
        let digit = s.last_char.is_some_and(|c| c.is_ascii_digit());
        digit && s.last_field == field_id(Some(ctx))
    };
    match char_before(state, ctx) {
        // Đang bận chèn chính chữ số đó.
        Err(_) => typed,
        // Kể cả khi vừa xoá lùi hay bấm chuột về ngay sau nó.
        Ok(Some(c)) => c.is_ascii_digit(),
        Ok(None) => typed && !state.borrow().reads_text,
    }
}

/// Ký tự ngay trước con trỏ, nếu ứng dụng cho đọc. `Err`: ứng dụng đang bận.
fn char_before(state: &Shared, ctx: &ITfContext) -> std::result::Result<Option<char>, Busy> {
    let tid = state.borrow().client_id;
    let before = Rc::new(Cell::new(None));
    let session: ITfEditSession = LookBack {
        inner: ThreadBound::new((ctx.clone(), before.clone())),
    }
    .into();
    let flags = TF_CONTEXT_EDIT_CONTEXT_FLAGS(TF_ES_SYNC.0 | TF_ES_READ.0);
    if is_busy(&unsafe { ctx.RequestEditSession(tid, &session, flags) }) {
        return Err(Busy);
    }
    Ok(before.get())
}

pub(crate) struct Busy;

/// Đọc ký tự đứng ngay trước con trỏ.
#[implement(ITfEditSession)]
struct LookBack {
    inner: ThreadBound<(ITfContext, Rc<Cell<Option<char>>>)>,
}

impl ITfEditSession_Impl for LookBack_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        guard(|| {
            let (ctx, before) = self.inner.get()?;
            let mut selection = [TF_SELECTION::default()];
            let mut fetched = 0u32;
            unsafe { ctx.GetSelection(ec, TF_DEFAULT_SELECTION, &mut selection, &mut fetched)? };
            let [first] = selection;
            if let Some(caret) = ManuallyDrop::into_inner(first.range) {
                before.set(text_before(&caret, ec).chars().next_back());
            }
            Ok(())
        })
    }
}

/// Giữ lì một phím chữ thì từ dài mãi, và mỗi phím lại phải ghi lại cả từ: chốt từng khúc.
const LONG_PIECE: usize = 2 * MAX_WORD_KEYS;

/// Kiểu gõ đang dùng.
pub(crate) fn input_method(state: &Shared) -> InputMethod {
    state.borrow().engine.options().input_method
}

/// Kiểu đặt dấu thanh đang dùng.
pub(crate) fn tone_style(state: &Shared) -> ToneStyle {
    state.borrow().engine.options().tone_style
}

/// Đọc lại cài đặt đã lưu và áp dụng nếu khác (chốt từ đang gõ trước khi đổi).
fn apply_settings(state: &Shared) {
    let saved = settings::Config::open_with(unsaved::list());
    use_options(state, |o| {
        o.input_method = saved.input_method();
        o.tone_style = saved.tone_style();
        o.spell_check = saved.spell_check();
        o.fix_spelling = saved.fix_spelling();
        o.bracket_vowels = saved.bracket_vowels();
        o.quick_consonants = saved.quick_consonants();
    });
    {
        let mut s = state.borrow_mut();
        s.vietnamese_in_password = saved.vietnamese_in_password();
        s.twice_rescues = saved.twice_rescues();
        s.show_mode = saved.show_mode_at_caret();
        s.esc_undoes_marks = saved.esc_undoes_marks();
    }
    let key = saved.toggle_key();
    if state.borrow().toggle_key != key {
        stop_poll(state);
        {
            let mut s = state.borrow_mut();
            s.toggle_key = key;
            s.toggle = ToggleChord::default();
        }
        langbar::notify(state);
    }
    altkey::register(state);
    load_macros(state, saved.use_macros());
    let output = settings::app_output();
    direct::turn(state, output == settings::Output::Direct);
    let excluded = || {
        let app = settings::mode_owner();
        output == settings::Output::Direct || app.is_some_and(|a| !settings::capitalizes_in(a))
    };
    state.borrow_mut().capitals.on = saved.capitalize() && !excluded();
    if coding::current() != output.charset() {
        // Từ đang gõ dở thì chốt theo bảng mã cũ.
        end_composition_async(state);
        let mut s = state.borrow_mut();
        s.recent = None;
        s.engine.reset();
        s.composed.clear();
        coding::choose(output.charset());
    }
    // Chưa lưu (hoặc sandbox không cho đọc) thì giữ chế độ hiện tại.
    let saved = launch::app_english();
    trace!(
        "đọc chế độ: đã lưu {saved:?}, đang {}",
        state.borrow().english
    );
    // Mượn `state` xong hẳn rồi mới vào trong: ở đó phải mượn để sửa.
    let now = state.borrow().english;
    if let Some(english) = saved.filter(|&e| e != now) {
        end_composition_async(state);
        state.borrow_mut().english = english;
        langbar::notify(state);
    }
}

/// Đọc bảng gõ tắt nếu nó đã khác lần trước; `on` là `false` thì bỏ trống.
fn load_macros(state: &Shared, on: bool) {
    state.borrow_mut().no_macros = !on;
    // Đang gõ trong chính cửa sổ cài đặt thì không gõ tắt, để còn sửa được bảng gõ tắt.
    let on = on && (settings::app_name() != Some(launch::SETTINGS_EXE) || launch::is_quick_box());
    // 0: chưa có mục nào.
    let stamp = if on { settings::macros_stamp() } else { 0 };
    if state.borrow().macros_stamp != stamp {
        let macros = if on {
            settings::macros()
        } else {
            Macros::default()
        };
        let mut s = state.borrow_mut();
        s.symbols = macros.symbols(s.engine.options());
        s.ahead.clear();
        s.macros = macros;
        s.macros_stamp = stamp;
    }
}

/// Đang dùng gõ tắt.
pub(crate) fn uses_macros(state: &Shared) -> bool {
    !state.borrow().no_macros
}

/// Người dùng bật/tắt gõ tắt (menu trên nút V/E): lưu lại cho mọi ứng dụng rồi dùng ngay.
pub(crate) fn choose_use_macros(state: &Shared, on: bool) {
    save(settings::use_macros_setting(on));
    load_macros(state, on);
}

fn use_options(state: &Shared, change: impl FnOnce(&mut Options)) {
    let current = state.borrow().engine.options().clone();
    let mut options = current.clone();
    change(&mut options);
    if options == current {
        return;
    }
    end_composition_async(state);
    let mut s = state.borrow_mut();
    s.recent = None;
    s.symbols = s.macros.symbols(&options);
    s.engine.set_options(options);
    s.composed.clear();
}

/// Lưu một cài đặt chung. Ứng dụng đóng gói (Notepad mới…) ghi registry vào bản sao riêng,
/// ứng dụng khác không thấy và về sau chính nó cũng không thấy thay đổi từ bên ngoài: nhờ
/// chương trình cài đặt chạy ngoài gói ghi giúp.
fn save(setting: settings::Setting) {
    if launch::is_packaged() {
        launch::save_outside(setting);
    } else {
        let done = settings::save(setting).is_ok();
        trace!("lưu cài đặt: {done}");
    }
}

/// Người dùng chọn kiểu gõ (menu trên nút V/E): lưu lại cho mọi ứng dụng rồi dùng ngay.
pub(crate) fn choose_input_method(state: &Shared, method: InputMethod) {
    save(settings::method_setting(method));
    use_options(state, |o| o.input_method = method);
}

/// Người dùng chọn kiểu đặt dấu thanh: lưu lại cho mọi ứng dụng rồi dùng ngay.
pub(crate) fn choose_tone_style(state: &Shared, style: ToneStyle) {
    save(settings::tone_setting(style));
    use_options(state, |o| o.tone_style = style);
}

/// Người dùng vừa bấm phím tắt hay nút đổi V/E.
pub(crate) fn toggle_by_hand(state: &Shared, ctx: Option<&ITfContext>) {
    let now = unsafe { GetTickCount64() };
    if !late::toggle_later(now) {
        toggle_now(state, ctx, now);
    }
}

/// Đổi V/E, bấm lúc `now`. Hai lần liền nhau, không gõ gì ở giữa, là nhờ chữa câu vừa gõ; không có gì để chữa thì
/// chỉ là đổi đi đổi lại.
pub(crate) fn toggle_now(state: &Shared, ctx: Option<&ITfContext>, now: u64) {
    /// Bấm một tổ hợp hai phím chậm hơn bấm chuột.
    const TWICE_MS: u32 = 600;
    let twice = {
        let wait = u64::from(unsafe { GetDoubleClickTime() }.max(TWICE_MS));
        let mut s = state.borrow_mut();
        s.rescue_asked = None;
        let last = s.toggled_at.replace(now).filter(|_| s.twice_rescues);
        let twice = last.is_some_and(|last| now.saturating_sub(last) <= wait);
        if twice {
            s.toggled_at = None;
        }
        twice
    };
    if !(twice && rescue::run(state, ctx)) {
        toggle_mode(state, ctx);
    }
    show_mode(state);
}

/// Phím mà bấm hai lần liền thì chữa câu vừa gõ, nếu đang bật.
pub(crate) fn rescue_key(state: &Shared) -> Option<ToggleKey> {
    let s = state.borrow();
    s.twice_rescues.then_some(s.toggle_key)
}

/// Cho người dùng thấy chế độ hiện tại ngay cạnh con trỏ.
pub(crate) fn show_mode(state: &Shared) {
    if state.borrow().show_mode {
        bubble::show(state);
    }
}

/// Chốt từ đang gõ rồi đổi chế độ Việt / Anh, nhớ cho ứng dụng này.
pub(crate) fn toggle_mode(state: &Shared, ctx: Option<&ITfContext>) {
    settle_word(state, ctx);
    let english = !state.borrow().english;
    set_english(state, english);
}

/// Chốt từ đang gõ, trước khi đổi chế độ.
pub(crate) fn settle_word(state: &Shared, ctx: Option<&ITfContext>) {
    follow_context(state, ctx);
    if let Some(ctx) = ctx {
        drop_if_caret_moved(state, ctx);
    }
    let composing = !state.borrow().composed.is_empty();
    if composing {
        match ctx {
            Some(ctx) => {
                update_or_give_up(state, ctx, true);
            }
            None => end_composition_async(state),
        }
    }
}

pub(crate) fn set_english(state: &Shared, english: bool) {
    {
        let mut s = state.borrow_mut();
        s.english = english;
        s.recent = None;
    }
    launch::save_app_english(english);
    trace!("đổi chế độ: tiếng Anh = {english}");
    langbar::notify(state);
}

/// Ô đang nhận phím, khi không có sự kiện phím nào cho biết.
pub(crate) fn focused_context(state: &Shared) -> Option<ITfContext> {
    let thread_mgr = state.borrow().thread_mgr.clone()?;
    unsafe { thread_mgr.GetFocus().ok()?.GetTop().ok() }
}

/// Chữ trong ô này là của người dùng, và bộ gõ được phép sửa.
pub(crate) fn takes_text(state: &Shared, ctx: &ITfContext) -> bool {
    let straight = !state.borrow().vietnamese_in_password;
    let hidden = straight && purpose_of(state, ctx) == Purpose::Hidden;
    !keyboard_disabled(ctx) && !is_read_only(ctx) && !hidden
}

impl ITfKeyEventSink_Impl for KeySink_Impl {
    fn OnSetFocus(&self, foreground: BOOL) -> Result<()> {
        trace!("KeySink focus {}", foreground.as_bool());
        guard(|| {
            if foreground.as_bool() {
                // Kiểu gõ có thể vừa được đổi ở ứng dụng khác.
                apply_settings(self.state.get()?);
            }
            Ok(())
        })
    }

    fn OnTestKeyDown(&self, pic: Ref<ITfContext>, wparam: WPARAM, lparam: LPARAM) -> Result<BOOL> {
        let answer = guard(|| {
            trace!("TestKeyDown {} {:?}", key_label(wparam), mods_now());
            direct::heard(wparam, true);
            let state = self.state.get()?;
            if chord::is_mask(wparam.0 as u32) {
                return Ok(false.into());
            }
            track_down(state, wparam, lparam, true);
            if !is_beside(wparam) {
                pause::stop();
            }
            if late::pull_apart(wparam, lparam, true) {
                return Ok(true.into());
            }
            let back = late::comes_back(wparam, true);
            let held = !back && overtakes(wparam);
            state.borrow_mut().asked_to_wait = held;
            if back {
                watch(state, pic.as_ref());
            }
            if back || held {
                return Ok(held.into());
            }
            // Phím có thể được chốt và thả qua ngay ở đây: con trỏ đã đi chỗ khác thì phải
            // biết trước, nếu không nó bị kéo về từ đang gõ dở.
            if let Some(ctx) = pic.as_ref() {
                follow_context(state, Some(ctx));
                drop_if_caret_moved(state, ctx);
                if state.borrow().word.doubled.borrow().is_some() && !is_beside(wparam) {
                    return Ok(true.into());
                }
            }
            if is_toggle_key(state, pic.as_ref(), wparam.0 as u32) {
                return Ok(true.into());
            }
            let action = classify(state, pic.as_ref(), wparam.0 as u32, lparam);
            stop_comparing(state, action, wparam.0 as u32, lparam);
            if let Some(ctx) = pic.as_ref().filter(|_| action == KeyAction::Pass) {
                expand_symbols_before(state, ctx, wparam.0 as u32, lparam);
            }
            if goes_along(state, action, wparam.0 as u32, lparam).is_some() {
                return Ok(true.into());
            }
            if action == KeyAction::CommitAndPass {
                // Ô IMM32: phải giữ phím lại để chốt cho đúng thứ tự (xem `commit_in_order`).
                if pic
                    .as_ref()
                    .is_some_and(|c| waits_in_queue(c, wparam.0 as u32))
                {
                    return Ok(true.into());
                }
                let filled = |c| may_be_filled(state, c, wparam.0 as u32, lparam);
                if pic.as_ref().is_some_and(filled) {
                    return Ok(true.into());
                }
                // Chốt từ ngay ở đây và báo "không nhận phím": ứng dụng tự hỏi
                // TestKeyDown (Word…) thấy TRUE sẽ coi phím đã được xử lý và không tự làm
                // nữa, nên mũi tên, Ctrl+A… bấm lúc đang gõ dở sẽ bị nuốt mất.
                if let Some(ctx) = pic.as_ref() {
                    finish_word(state, wparam.0 as u32, lparam);
                    let rewrites = must_rewrite(state, wparam.0 as u32, lparam);
                    let done = update_or_give_up(state, ctx, true);
                    watch(state, Some(ctx));
                    if rewrites && done {
                        state.borrow_mut().checking = Some((wparam.0 as u32, Instant::now()));
                        return Ok(true.into());
                    }
                }
                return Ok(false.into());
            }
            Ok((action != KeyAction::Pass).into())
        });
        let_through(wparam, &answer);
        answer
    }

    fn OnTestKeyUp(&self, pic: Ref<ITfContext>, wparam: WPARAM, _l: LPARAM) -> Result<BOOL> {
        trace!("TestKeyUp {}", key_label(wparam));
        direct::heard(wparam, false);
        if is_extra_up() {
            return Ok(true.into());
        }
        guard(|| key_released(self.state.get()?, pic.as_ref(), wparam, true))
    }

    fn OnKeyDown(&self, pic: Ref<ITfContext>, wparam: WPARAM, lparam: LPARAM) -> Result<BOOL> {
        let answer = guard(|| {
            trace!("KeyDown {} {:?}", key_label(wparam), mods_now());
            direct::heard(wparam, true);
            let state = self.state.get()?;
            if chord::is_mask(wparam.0 as u32) {
                return Ok(false.into());
            }
            track_down(state, wparam, lparam, false);
            if !is_beside(wparam) {
                pause::stop();
            }
            // Đã nhận phím lúc được hỏi thử thì phải giữ: ứng dụng không nhận nó nữa.
            let held = std::mem::take(&mut state.borrow_mut().asked_to_wait);
            if late::pull_apart(wparam, lparam, false) {
                return Ok(true.into());
            }
            if !held && late::comes_back(wparam, false) {
                watch(state, pic.as_ref());
                return Ok(false.into());
            }
            // Trước khi xếp hàng: phát lại thì nó thành phím của ứng dụng.
            if is_toggle_key(state, pic.as_ref(), wparam.0 as u32) {
                // Giữ phím lâu thì phím tự lặp: vẫn nuốt nhưng chỉ đổi một lần.
                if !is_repeat(lparam) {
                    toggle_by_key(state, pic.as_ref());
                }
                return Ok(true.into());
            }
            if held || overtakes(wparam) {
                return Ok(late::hold_behind_queue(state, wparam.0 as u32, lparam).into());
            }
            Ok(handle(state, pic.as_ref(), wparam.0 as u32, lparam).into())
        });
        let_through(wparam, &answer);
        answer
    }

    fn OnKeyUp(&self, pic: Ref<ITfContext>, wparam: WPARAM, _l: LPARAM) -> Result<BOOL> {
        trace!("KeyUp {}", key_label(wparam));
        direct::heard(wparam, false);
        if is_extra_up() {
            return Ok(true.into());
        }
        // Với phím bấm thật, TSF thường gọi thẳng OnKeyUp mà không qua OnTestKeyUp.
        guard(|| key_released(self.state.get()?, pic.as_ref(), wparam, false))
    }

    fn OnPreservedKey(&self, pic: Ref<ITfContext>, rguid: *const GUID) -> Result<BOOL> {
        guard(|| {
            let ours = unsafe { rguid.as_ref() } == Some(&altkey::TOGGLE);
            let state = self.state.get()?;
            // TSF coi Ctrl+Alt+Z cũng là phím đã đăng ký Alt+Z: phải tự xét đúng các phím đang giữ.
            let key = u32::from(state.borrow().toggle_key.key);
            if !ours || !is_toggle_key(state, pic.as_ref(), key) {
                return Ok(false.into());
            }
            trace!("phím tắt có Alt");
            toggle_by_key(state, pic.as_ref());
            Ok(true.into())
        })
    }
}

/// Phím tắt có kèm phím thường vừa được bấm. Ctrl+Alt+phím là phím thường nên có thể tới cả qua `OnKeyDown`
/// lẫn `OnPreservedKey`, và đang giữ thì `OnPreservedKey` tự lặp: chỉ đổi một lần, tới khi phím được thả.
fn toggle_by_key(state: &Shared, ctx: Option<&ITfContext>) {
    let (alt, registered) = {
        let s = state.borrow();
        if s.preserved_down {
            return;
        }
        (s.toggle_key.alt, s.preserved.is_some())
    };
    if alt {
        chord::mask_alt();
    }
    toggle_by_hand(state, ctx);
    if registered {
        start_poll(state);
        let mut s = state.borrow_mut();
        s.preserved_down = s.poll_timer != 0;
    }
}

/// Người dùng đang giữ đủ phím tắt đổi V/E chỉ gồm phím bổ trợ, và chưa bấm gì kèm.
pub(crate) fn holds_toggle(state: &Shared) -> bool {
    let s = state.borrow();
    let wanted = Mods::of(s.toggle_key);
    let down = |vk: u16| unsafe { GetAsyncKeyState(i32::from(vk)) } < 0;
    s.poll_timer != 0
        && !s.poll.spoiled
        && s.toggle_key.is_chord()
        && (!wanted.ctrl || down(VK_CONTROL.0))
        && (!wanted.alt || down(VK_MENU.0))
        && (!wanted.shift || down(VK_SHIFT.0))
}

/// Phím không được nhận thì ứng dụng xử lý (xem [`backlog`]).
fn let_through(wparam: WPARAM, answer: &Result<BOOL>) {
    let eaten = answer.as_ref().is_ok_and(|eaten| eaten.as_bool());
    if !eaten && !is_beside(wparam) && !chord::is_mask(wparam.0 as u32) {
        backlog::passed();
    }
}

/// Phím này tới khi còn phím đang chờ ([`late`], [`queue`]): nó phải đứng sau.
fn overtakes(wparam: WPARAM) -> bool {
    !is_beside(wparam) && (late::is_waiting() || queue::is_waiting())
}

/// Phím bổ trợ, hay phím không mang được ký tự của nó: không bao giờ phải xếp hàng.
pub(crate) fn is_beside(wparam: WPARAM) -> bool {
    let vk = VIRTUAL_KEY(wparam.0 as u16);
    [
        VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN, VK_PACKET, VK_CAPITAL,
    ]
    .contains(&vk)
}

/// Lần nhả thêm trước một phím phát lại (xem [`send_key`]): nhận luôn, để trang gửi tin lúc nhả Enter không gửi thừa.
fn is_extra_up() -> bool {
    unsafe { GetMessageExtraInfo() }.0 as usize == EXTRA_UP
}

/// Một phím được thả (từ OnTestKeyUp hoặc OnKeyUp; gọi cả hai cho cùng một lần thả thì
/// chỉ đổi chế độ một lần, vì `key_up` đã gỡ chốt). Giữ Ctrl rồi bấm Shift hai lần là đổi hai lần. Không bao giờ "ăn" phím thả: ứng
/// dụng vẫn phải biết Ctrl/Shift đã được nhả.
fn key_released(
    state: &Shared,
    ctx: Option<&ITfContext>,
    wparam: WPARAM,
    asking: bool,
) -> Result<BOOL> {
    let fire = {
        let mut s = state.borrow_mut();
        let (wanted, vk) = (s.toggle_key, wparam.0 as u32);
        let now = unsafe { GetTickCount64() };
        let users = !chord::is_mask(vk) && !late::is_ours(asking);
        let fire = users && s.toggle.key_up(vk, wanted, now);
        // Ctrl+Shift+click: chỉ bộ dò thứ hai biết có nút chuột.
        let fire = fire && !s.poll.refuses();
        if fire {
            s.poll.toggled();
        }
        s.behind.released();
        fire
    };
    // Ứng dụng bận thì nhịp hẹn giờ tới muộn: nghe cả sự kiện thả, để lần bấm kế tiếp không bị coi là tự lặp.
    let let_go = {
        let s = state.borrow();
        s.preserved_down && u32::from(s.toggle_key.key) == wparam.0 as u32
    };
    if let_go {
        stop_poll(state);
    }
    late::released();
    wheel::saw_input();
    trace!("  release {} fire={fire}", key_label(wparam));
    if fire {
        toggle_by_hand(state, ctx);
    }
    Ok(false.into())
}

/// Tên phím cho ghi vết: chỉ nêu phím bổ trợ, mọi phím khác gộp là "phím", để ghi vết
/// không bao giờ cho đoán được chữ người dùng gõ.
fn key_label(wparam: WPARAM) -> &'static str {
    let vk = wparam.0 as u32;
    let key = Mods::key(vk);
    if key.ctrl {
        "Ctrl"
    } else if key.shift {
        "Shift"
    } else if key.alt {
        "Alt"
    } else {
        "phím"
    }
}

/// Phím này là phím tắt đổi V/E có kèm phím thường (Ctrl+Space, Alt+Z…). Ô đang tắt bàn phím (game đang
/// điều khiển…) thì không phải: phím thuộc về ứng dụng.
fn is_toggle_key(state: &Shared, ctx: Option<&ITfContext>, vk: u32) -> bool {
    let wanted = state.borrow().toggle_key;
    wanted.key != 0
        && u32::from(wanted.key) == vk
        && mods_now() == Mods::of(wanted)
        && ctx.is_some_and(|c| !keyboard_disabled(c))
}

/// Cập nhật bộ theo dõi phím tắt chỉ gồm phím bổ trợ (gọi lại cho cùng một phím vẫn cho cùng kết quả).
fn track_down(state: &Shared, wparam: WPARAM, lparam: LPARAM, asking: bool) {
    let wanted = state.borrow().toggle_key;
    if !wanted.is_chord() {
        return;
    }
    wheel::saw_input();
    if late::is_ours(asking) {
        return;
    }
    let (vk, repeat) = (wparam.0 as u32, is_repeat(lparam));
    let mods = mods_now();
    let now = unsafe { GetTickCount64() };
    let (after, complete) = {
        let chord = &mut state.borrow_mut().toggle;
        let after = chord.is_complete();
        (after, chord.key_down(vk, repeat, mods, wanted, now))
    };
    if complete && wanted.alt {
        chord::mask_alt();
    }
    if !Mods::key(vk).and(Mods::of(wanted)).any() {
        other_key_pressed(state, vk, after, unsafe { GetMessageTime() } as u32);
    } else if !repeat {
        start_poll(state);
    }
}

struct SessionData {
    state: Shared,
    context: ITfContext,
    word: Rc<Word>,
    /// Lần sửa thứ mấy của từ.
    turn: u32,
    text: String,
    commit: bool,
    /// Chỉ mở vùng ghép trên chữ đã có (xem [`update`]).
    open_only: bool,
}

#[implement(ITfEditSession)]
struct EditSession {
    inner: ThreadBound<SessionData>,
}

impl ITfEditSession_Impl for EditSession_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        guard(|| {
            let d = self.inner.get()?;
            let mut wide = coding::wide(&d.text);
            let last = d.turn == d.word.asked.get();
            let commit = d.commit || (last && d.word.left.get());
            let mut composition = d.word.composition.borrow().clone();
            if composition.is_none() && d.word.bare.get() && !d.word.shown.borrow().is_empty() {
                let shown = d.word.shown.borrow().clone();
                if shown == d.text {
                    return Ok(());
                }
                let Some(range) = word_before_caret(&d.context, ec, &shown)? else {
                    return Err(E_FAIL.into());
                };
                let ctx_comp: ITfContextComposition = d.context.cast()?;
                let sink: ITfCompositionSink = CompositionSink {
                    state: ThreadBound::new(d.state.clone()),
                }
                .into();
                composition = Some(unsafe { ctx_comp.StartComposition(ec, &range, &sink)? });
                if d.open_only {
                    d.word.composition.replace(composition);
                    return Ok(());
                }
            } else if composition.is_none() && !wide.is_empty() {
                let insert: ITfInsertAtSelection = d.context.cast()?;
                let range = unsafe { insert.InsertTextAtSelection(ec, TF_IAS_QUERYONLY, &[])? };
                let ctx_comp: ITfContextComposition = d.context.cast()?;
                let sink: ITfCompositionSink = CompositionSink {
                    state: ThreadBound::new(d.state.clone()),
                }
                .into();
                let mut mended = false;
                let before = {
                    let mut before = text_before(&range, ec);
                    let settled = d.state.borrow_mut().settled.take();
                    let apart = !before.chars().next_back().is_some_and(glues_word);
                    if let Some(old) = settled.filter(|_| apart && is_chromium(&d.context))
                        && let Some((wrong, put)) = old.repeated(&before)
                    {
                        let back = -(coding::units(&wrong) as i32);
                        let mut moved = 0;
                        unsafe { range.ShiftStart(ec, back, &mut moved, std::ptr::null())? };
                        trace!("trang làm từ vừa chốt vào ô hai lần: sửa lại, lùi được {moved}");
                        if moved == back {
                            wide.splice(..0, coding::wide(&put));
                            before = old.before + &put;
                            d.state.borrow_mut().bare_word = Some(old.text);
                            mended = true;
                        }
                    }
                    d.word.before.replace(before.clone());
                    let mut s = d.state.borrow_mut();
                    s.reads_text |= !before.is_empty();
                    let same_box =
                        mended || (s.bare_word.as_ref()).is_some_and(|w| ends_near(&before, w));
                    d.word.bare.set(same_box);
                    if !same_box {
                        s.bare_word = None;
                    }
                    // Không đọc được chữ đứng trước thì cũng không quay lại sửa được.
                    s.engine.set_final(before.is_empty());
                    match s.last_char {
                        Some(c) if !s.reads_text => c.to_string(),
                        _ => before,
                    }
                };
                let native = d.word.bare.get() && d.word.native.get() && !d.commit && !mended;
                let started = if native {
                    None
                } else {
                    Some(unsafe { ctx_comp.StartComposition(ec, &range, &sink)? })
                };
                d.word.composition.replace(started.clone());
                d.word.tk.set(tk::focused());
                {
                    let mut s = d.state.borrow_mut();
                    s.glued = before.chars().next_back().is_some_and(glues_word);
                    s.remember_ahead(&before);
                    s.function_place = is_function_name(&before);
                    // Lần sửa xếp hàng có thể tới lượt khi người dùng đã sang từ khác.
                    if Rc::ptr_eq(&s.word, &d.word) {
                        if s.reads_text {
                            read_sentence(&mut s, &before);
                        } else if s.last_field != field_id(Some(&d.context)) {
                            // Excel mở ô để nhập ngay khi gõ dấu "=" của công thức.
                            let opener = if before == "=" { "=" } else { "" };
                            s.engine.read_before(opener, false, None);
                        }
                        if d.word.raised.get() {
                            s.engine.opens_text();
                        }
                    }
                }
                if native {
                    d.word.shown.replace(d.text.clone());
                    d.word.left_to_page.set(true);
                }
                composition = started;
            }
            let Some(composition) = composition else {
                return Ok(());
            };
            d.word.wrote.set(Some(Instant::now()));
            let range = unsafe { composition.GetRange()? };
            let tk = d.word.tk.get().filter(|_| commit);
            // Chốt đúng chữ đang hiện: ghi lại y như cũ chỉ bắt ứng dụng vẽ lại, chậm thêm vô ích.
            let settled = commit
                && tk.is_none()
                && *d.word.shown.borrow() == d.text
                && caret_is_at_end(&d.context, &range, ec).unwrap_or(false);
            if !settled {
                let kept = if tk.is_some() { &[] } else { &wide[..] };
                unsafe { range.SetText(ec, 0, kept)? };
                d.word.shown.replace(d.text.clone());
                d.word.forms.borrow_mut().push(d.text.clone());
                move_caret_to_end(&d.context, &range, ec)?;
            }
            if commit || wide.is_empty() || d.word.bare.get() {
                d.word.composition.take();
                unsafe { composition.EndComposition(ec)? };
            }
            if let Some(window) = tk {
                tk::type_out(window, &d.text);
            }
            Ok(())
        })
    }
}

/// `word` là từ ngay trước chỗ sắp gõ, chỉ cách vài dấu câu.
fn ends_near(before: &str, word: &str) -> bool {
    let before = before.trim_end_matches(|c: char| !c.is_alphanumeric());
    before.to_lowercase().ends_with(&word.to_lowercase())
}

/// Đoạn `shown` nằm ngay trước con trỏ, dù trang đã đổi chữ hoa, chữ thường; `None` nếu ở đó là chữ khác. Trang tự
/// điền tiếp gợi ý thì bôi đen phần nó thêm: đoạn trả về gồm cả phần ấy, vì phím sau thay nó.
fn word_before_caret(ctx: &ITfContext, ec: u32, shown: &str) -> Result<Option<ITfRange>> {
    let Some(caret) = selected(ctx, ec)? else {
        return Ok(None);
    };
    let before: Vec<char> = text_before(&caret, ec).chars().collect();
    let start = before.len().checked_sub(shown.chars().count());
    let Some(there) = start.and_then(|start| before.get(start..)) else {
        return Ok(None);
    };
    let there: String = there.iter().collect();
    if there.to_lowercase() != shown.to_lowercase() {
        return Ok(None);
    }
    let back = -(coding::units(&there) as i32);
    let mut moved = 0;
    unsafe { caret.ShiftStart(ec, back, &mut moved, std::ptr::null())? };
    Ok((moved == back).then_some(caret))
}

/// Chèn một ký tự, không qua vùng ghép.
#[implement(ITfEditSession)]
struct InsertSession {
    inner: ThreadBound<(ITfContext, char)>,
}

impl ITfEditSession_Impl for InsertSession_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        guard(|| {
            let (ctx, c) = self.inner.get()?;
            let text = coding::wide(&c.to_string());
            let at: ITfInsertAtSelection = ctx.cast()?;
            let none = INSERT_TEXT_AT_SELECTION_FLAGS(0);
            let range = unsafe { at.InsertTextAtSelection(ec, none, &text)? };
            move_caret_to_end(ctx, &range, ec)
        })
    }
}

/// Chỉ chốt một composition cụ thể (dùng khi nó thuộc ô nhập cũ).
#[implement(ITfEditSession)]
struct EndSession {
    /// `true`: từ đã bị nhân đôi, chốt bằng chữ hơi khác (xem [`torn`]).
    inner: ThreadBound<(ITfComposition, Rc<Word>, bool)>,
}

impl ITfEditSession_Impl for EndSession_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        guard(|| {
            let (composition, word, nudge) = self.inner.get()?;
            if *nudge && let Some([_, _, text]) = word.doubled.borrow().as_ref() {
                unsafe {
                    composition
                        .GetRange()?
                        .SetText(ec, 0, &coding::wide(text))?
                };
            }
            let tk = word.tk.get();
            if tk.is_some() {
                unsafe { composition.GetRange()?.SetText(ec, 0, &[])? };
            }
            unsafe { composition.EndComposition(ec)? };
            if let Some(window) = tk {
                tk::type_out(window, &word.shown.take());
            }
            Ok(())
        })
    }
}

/// Cho engine biết từ đang gõ đứng sau những chữ nào.
fn read_sentence(s: &mut State, before: &str) {
    let cut = coding::units(before) >= LOOK_BACK;
    s.engine.read_before(before, cut, s.recent.as_deref());
}

/// Đọc lại nhiều nhất bao nhiêu đơn vị UTF-16 trước con trỏ.
pub(crate) const LOOK_BACK: usize = 128;

/// Chữ đứng ngay trước vùng chọn (tối đa [`LOOK_BACK`]); đầu văn bản hoặc ứng dụng không cho đọc
/// thì rỗng.
fn text_before(range: &ITfRange, ec: u32) -> String {
    units_before(range, ec).map_or(String::new(), |(units, _)| coding::read(&units))
}

/// Như [`text_before`], khi chưa đổi từ bảng mã của ứng dụng, và số vị trí đã lùi: khác số đơn vị đọc được thì ở đó có
/// ảnh, đối tượng nhúng.
pub(crate) fn units_before(range: &ITfRange, ec: u32) -> Result<(Vec<u16>, usize)> {
    let mut buf = vec![0u16; LOOK_BACK];
    let (mut moved, mut read) = (0, 0);
    unsafe {
        let before = range.Clone()?;
        before.Collapse(ec, TF_ANCHOR_START)?;
        before.ShiftStart(ec, -(buf.len() as i32), &mut moved, std::ptr::null())?;
        before.GetText(ec, 0, &mut buf, &mut read)?;
    }
    buf.truncate(read as usize);
    Ok((buf, moved.unsigned_abs() as usize))
}

/// Con trỏ đã đứng sẵn ở cuối `range`, không có vùng bôi đen.
fn caret_is_at_end(ctx: &ITfContext, range: &ITfRange, ec: u32) -> Result<bool> {
    let Some(caret) = caret(ctx, ec)? else {
        return Ok(false);
    };
    Ok(unsafe { caret.CompareStart(ec, range, TF_ANCHOR_END)? } == 0)
}

fn move_caret_to_end(ctx: &ITfContext, range: &ITfRange, ec: u32) -> Result<()> {
    let caret = unsafe { range.Clone()? };
    unsafe { caret.Collapse(ec, TF_ANCHOR_END)? };
    let selection = TF_SELECTION {
        range: ManuallyDrop::new(Some(caret)),
        style: TF_SELECTIONSTYLE {
            ase: TF_AE_NONE,
            fInterimChar: false.into(),
        },
    };
    let result = unsafe { ctx.SetSelection(ec, std::slice::from_ref(&selection)) };
    // Trả lại tham chiếu của range đã bọc trong ManuallyDrop.
    drop(ManuallyDrop::into_inner(selection.range));
    result
}

#[implement(ITfCompositionSink)]
struct CompositionSink {
    state: ThreadBound<Shared>,
}

impl ITfCompositionSink_Impl for CompositionSink_Impl {
    fn OnCompositionTerminated(&self, _ec: u32, composition: Ref<ITfComposition>) -> Result<()> {
        guard(|| {
            // Ứng dụng tự chốt chữ (click chuột, mất focus…): bắt đầu từ mới.
            // Chỉ khi đúng là composition hiện tại: composition cũ đã được chốt riêng
            // thì không được xoá từ mới đang gõ.
            let mut s = self.state.get()?.borrow_mut();
            let current = match (s.composition(), composition.as_ref()) {
                (Some(ours), Some(ended)) => same_object(&ours, ended),
                (Some(_), None) => true,
                (None, _) => false,
            };
            trace!("ứng dụng tự kết thúc từ đang gõ: {current}");
            if current {
                // Người dùng có thể vẫn đang gõ dở từ này (ứng dụng tự lưu, mất focus thoáng
                // qua…): nhớ lại, không thì phím dấu tiếp theo ra chữ thô ("viêt" + "j").
                let keys = s.engine.current_keys();
                let whole = !keys.is_empty() && s.composed == s.engine.current_word();
                s.recent = whole.then_some(keys);
                s.cut_short = whole.then(Instant::now);
                // Gõ tiếp thì chữ đứng trước được đọc lại; đọc được thì không có gì phải quên.
                s.told |= whole && s.reads_text;
                let ended = s.leave_word();
                drop(s);
                drop(ended);
            }
            Ok(())
        })
    }
}

pub(crate) fn is_modifier(vk: u32) -> bool {
    [
        VK_SHIFT,
        VK_LSHIFT,
        VK_RSHIFT,
        VK_CONTROL,
        VK_LCONTROL,
        VK_RCONTROL,
        VK_MENU,
        VK_LMENU,
        VK_RMENU,
        VK_LWIN,
        VK_RWIN,
        VK_CAPITAL,
    ]
    .iter()
    .any(|k| u32::from(k.0) == vk)
}

/// Phím không liên quan tới ô đang gõ, bấm giữa từ thì gõ tiếp từ đó: âm lượng, chuyển bài, Num Lock, và các
/// mã không tên mà phím Fn của laptop, AutoHotkey, PowerToys gửi.
fn is_beside_text(vk: u32) -> bool {
    let media = u32::from(VK_VOLUME_MUTE.0)..=u32::from(VK_MEDIA_PLAY_PAUSE.0);
    media.contains(&vk)
        || [VK_NUMLOCK, VK_SCROLL].iter().any(|k| u32::from(k.0) == vk)
        || matches!(vk, 0x07 | 0xE8 | 0xFF)
}

/// Phím bổ trợ đang giữ: theo hàng đợi của luồng hoặc theo bàn phím thật (có ứng dụng
/// gọi bộ gõ trễ hơn hàng đợi phím, lúc đó `GetKeyState` của luồng chưa cập nhật).
fn modifier_down(vk: u16) -> bool {
    is_down(vk) || unsafe { GetAsyncKeyState(i32::from(vk)) } < 0
}

fn is_down(vk: u16) -> bool {
    unsafe { GetKeyState(i32::from(vk)) < 0 }
}

/// Ký tự của phím theo bố cục bàn phím hiện tại (có Shift, CapsLock).
fn key_char(vk: u32, lparam: LPARAM) -> Option<char> {
    let mut state = [0u8; 256];
    unsafe { GetKeyboardState(&mut state).ok()? };
    let scan = ((lparam.0 >> 16) & 0xff) as u32;
    let mut buf = [0u16; 4];
    // Cờ 0x4: không làm thay đổi trạng thái dead key của bàn phím.
    let n = unsafe { ToUnicode(vk, scan, Some(&state), &mut buf, 0x4) };
    if n == 1 {
        char::from_u32(u32::from(buf[0]))
    } else {
        None
    }
}

/// Phím bấm ở cửa sổ này tới thẳng ứng dụng vì ô tắt bộ gõ hay không biết nhận chữ đang ghép, và người dùng đang ở
/// chế độ V (xem [`direct`]). `repeat`: xem [`places_composition`].
pub(crate) fn types_alone(state: &Shared, window: HWND, repeat: bool) -> bool {
    {
        let s = state.borrow();
        if s.english || !s.composed.is_empty() {
            return false;
        }
    }
    let class = focused_class();
    let style = unsafe { GetWindowLongW(window, GWL_STYLE) };
    let hidden = style & ES_PASSWORD != 0 && class.to_ascii_lowercase().contains("edit");
    // Cửa sổ kiểu cũ (ANSI) nhận chữ theo bảng mã của Windows, không đủ chữ Việt.
    if hidden || is_list_or_button(&class) || !unsafe { IsWindowUnicode(window) }.as_bool() {
        return false;
    }
    let Some(ctx) = focused_context(state) else {
        return true;
    };
    // Ô mật khẩu, ô email: hỏi cả khi ô tắt bộ gõ, vì ứng dụng hay tắt nó ở đúng ô mật khẩu.
    let straight = !state.borrow().vietnamese_in_password;
    if straight && purpose_of(state, &ctx) != Purpose::Text {
        return false;
    }
    if keyboard_disabled(&ctx) {
        return true;
    }
    let off = composition_place(window).is_none();
    is_emulated(&ctx) && (off || focus_takes_no_text(&ctx, repeat))
}

/// Phím bấm không tới bộ gõ qua TSF (xem [`direct`]): xét nó có phải phím tắt đổi V/E không. `true`: đã nhận phím.
pub(crate) fn unheard_down(state: &Shared, wparam: WPARAM, lparam: LPARAM) -> bool {
    track_down(state, wparam, lparam, false);
    let wanted = state.borrow().toggle_key;
    let ours =
        wanted.key != 0 && usize::from(wanted.key) == wparam.0 && mods_now() == Mods::of(wanted);
    if ours && !is_repeat(lparam) {
        toggle_by_key(state, None);
    }
    ours
}

/// Phím thả không tới bộ gõ qua TSF.
pub(crate) fn unheard_up(state: &Shared, wparam: WPARAM) {
    let _ = key_released(state, None, wparam, false);
}

pub(crate) fn options_of(state: &Shared) -> Options {
    state.borrow().engine.options().clone()
}

/// Nội dung gõ tắt thay cho từ này, nếu có.
pub(crate) fn macro_for(state: &Shared, shown: &str, keys: &str) -> Option<String> {
    let text = state.borrow().macros.expand(shown, keys)?;
    Some(with_time(&text))
}

/// Ứng dụng tắt bàn phím cho ô này (game đang điều khiển, ô mật khẩu…) hoặc ô trống.
pub(crate) fn keyboard_disabled(ctx: &ITfContext) -> bool {
    compartment_on(ctx, &GUID_COMPARTMENT_KEYBOARD_DISABLED)
        || compartment_on(ctx, &GUID_COMPARTMENT_EMPTYCONTEXT)
}

fn compartment_on(ctx: &ITfContext, guid: &GUID) -> bool {
    let Ok(mgr) = ctx.cast::<ITfCompartmentMgr>() else {
        return false;
    };
    let Ok(compartment) = (unsafe { mgr.GetCompartment(guid) }) else {
        return false;
    };
    let Ok(value) = (unsafe { compartment.GetValue() }) else {
        return false;
    };
    // SAFETY: đọc trường của VARIANT theo đúng kiểu `vt` đã kiểm tra.
    unsafe {
        let inner = &value.Anonymous.Anonymous;
        inner.vt == VT_I4 && inner.Anonymous.lVal != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    impl Settled {
        /// Như [`Settled::repeated`], chỉ xem đoạn cần thay dài mấy đơn vị.
        fn found(&self, now: &str) -> Option<(usize, String)> {
            let (wrong, put) = self.repeated(now)?;
            Some((wrong.encode_utf16().count(), put))
        }
    }

    #[test]
    fn a_caret_in_a_destroyed_window_does_not_count() -> Result<()> {
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, GetDesktopWindow, HWND_MESSAGE,
        };
        let window = unsafe {
            let class = windows::core::w!("STATIC");
            let parent = Some(HWND_MESSAGE);
            CreateWindowExW(
                Default::default(),
                class,
                None,
                Default::default(),
                0,
                0,
                0,
                0,
                parent,
                None,
                None,
                None,
            )
        }?;
        assert!(belongs_here(window));
        unsafe { DestroyWindow(window) }?;
        assert!(!belongs_here(window));
        assert!(!belongs_here(HWND::default()));
        assert!(!belongs_here(unsafe { GetDesktopWindow() }));
        Ok(())
    }

    /// Số đo lấy từ Chrome: chỗ của từ và chữ của nó, qua từng phím.
    fn tears(steps: &[(i32, i32, &str)]) -> Option<[String; 3]> {
        tears_at(steps, |place| RECT {
            right: place.left + 4,
            ..place
        })
    }

    /// `first`: khung của chữ đầu, khi cả từ nằm ở khung đã cho.
    fn tears_at(steps: &[(i32, i32, &str)], first: fn(RECT) -> RECT) -> Option<[String; 3]> {
        let word = Word::default();
        for &(left, right, shown) in steps {
            word.shown.replace(shown.to_owned());
            let place = RECT {
                left,
                right,
                top: 100,
                bottom: 118,
            };
            if torn(&word, place, || Some(first(place))) {
                break;
            }
        }
        word.doubled.take()
    }

    #[test]
    fn a_page_that_reassigns_its_box_is_noticed() {
        let texts = |a: &str, b: &str, c: &str| Some([a, b, c].map(str::to_owned));
        assert_eq!(
            tears(&[(55, 59, "t"), (59, 69, "ti")]),
            texts("ttit", "tt", "t")
        );
        // Trang đổi chữ hoa thành chữ thường: "t" hẹp hơn "T" lúc đo.
        assert_eq!(
            tears(&[(55, 65, "T"), (59, 72, "Ti")]),
            texts("TTiT", "TT", "T")
        );
    }

    #[test]
    fn a_word_settled_twice_is_noticed() {
        let settled = |before: &str, forms: &str, text: &str| Settled {
            context: None,
            before: before.to_owned(),
            forms: forms.split(' ').map(str::to_owned).collect(),
            text: text.to_owned(),
            seen: None,
        };
        let put = |n: usize, text: &str| Some((n, text.to_owned()));
        assert_eq!(settled("", "the", "the").found("thethe "), put(7, "the "));
        // Dấu cách chốt cùng từ, từ được trả lại nguyên phím lúc chốt.
        assert_eq!(
            settled("a ", "ủe", "user ").found("a ủeuser "),
            put(7, "user ")
        );
        assert_eq!(settled("", "the", "the").found("the "), None);
        assert_eq!(settled("ha", "ha", "ha").found("haha "), None);
        assert_eq!(settled("", "the", "the").found("a thethe "), None);
        // Chốt bằng Enter, mũi tên: không có gì đứng sau.
        assert_eq!(settled("", "the", "the").found("thethe"), put(6, "the"));
        // Trang chậm mấy phím: nằm lại là dạng cũ hơn của từ, có khi hai lần.
        let forms = "t ti tie tiê tiên tiêng";
        for (now, n) in [("ttiếng", 6), ("tiêngtiếng", 10), ("titiêntiếng", 11)] {
            let word = settled("xin ", forms, "tiếng");
            assert_eq!(word.found(&format!("xin {now}")), put(n, "tiếng"));
        }
        // Ô tự viết hoa, hay ép chữ thường.
        let word = settled("XIN ", "v vi viê việ", "việt");
        assert_eq!(word.found("XIN VVIVIỆVIỆT "), put(11, "việt "));
        let forms = "t ti tie tiê tiên tiêng";
        let word = settled("", "T Ti Tiê", "Tiếng");
        assert_eq!(word.found("titiêtiếng"), put(10, "Tiếng"));
        // Không phải các dạng của từ, hay không đúng thứ tự: chữ có sẵn trong ô.
        for now in [
            "xin tiếng",
            "xin ntiếng",
            "xin tiêttiếng",
            "tiếng",
            "tiêtiếng",
        ] {
            assert_eq!(settled("xin ", forms, "tiếng").found(now), None);
        }
        assert_eq!(settled("ti", forms, "tiếng").found("titiếng "), None);
        // Một dãy dài cùng một chữ: không sót gì thì để yên.
        let long = "n".repeat(LOOK_BACK);
        assert_eq!(settled(&long, "n nn nnn", "nnn").found(&long), None);
        // Trang phá vùng ghép ở phím cuối, chữ ghi tạm đứng sau phần còn sót.
        let forms: Vec<String> = ["x", "xi", "xin"].map(str::to_owned).into();
        assert_eq!(left_behind("a xxi", "a ", &forms, "xi"), Some("xxi"));
        assert_eq!(left_behind("a xi", "a ", &forms, "xi"), None);
        assert_eq!(left_behind("a bxi", "a ", &forms, "xi"), None);
        // Mới thấy lần đầu thì chưa sửa, trang còn có thể điền lại.
        let mut word = settled("", "the", "the");
        assert_eq!(word.repeated_still("thethe".to_owned()), None);
        assert!(word.seen.is_some());
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(
            word.repeated_still("thethe".to_owned()),
            Some(("thethe".to_owned(), "the".to_owned()))
        );
        assert_eq!(word.repeated_still("the-list".to_owned()), None);
        assert!(word.seen.is_none());
        // Chỉ đọc lại được một đoạn dài có hạn.
        let long = "x".repeat(LOOK_BACK);
        let now = format!("{}hihi ", &long[5..]);
        assert_eq!(settled(&long, "hi", "hi").found(&now), put(5, "hi "));
    }

    #[test]
    fn a_nudged_word_always_differs() {
        assert_eq!(nudged("tiengv"), "tieng");
        assert_eq!(nudged("â"), "ââ");
        assert_eq!(nudged(""), "");
    }

    #[test]
    fn an_ordinary_box_is_not_taken_for_one() {
        // Gõ bình thường, bỏ dấu, xoá lùi; hỏi hai lần cho cùng một phím.
        let plain = [
            (92, 108, "Q"),
            (92, 119, "Qu"),
            (92, 119, "Qu"),
            (92, 130, "Quy"),
            (92, 119, "Qu"),
        ];
        assert_eq!(tears(&plain), None);
        // Chữ canh giữa, canh phải: từ dài ra thì lùi sang trái.
        assert_eq!(tears(&[(100, 109, "v"), (96, 113, "vi")]), None);
        // Xuống dòng, và ô tự điền phần còn lại của gợi ý.
        assert_eq!(tears(&[(300, 316, "ng"), (55, 80, "ngh")]), None);
        assert_eq!(tears(&[(64, 80, "iê"), (81, 133, "iệ")]), None);
        // Phần gợi ý còn lại rộng gần bằng từ đang gõ: hỏi chữ nào cũng ra khung của phần gợi ý.
        let suggested = [(55, 76, "viê"), (76, 107, "việ")];
        assert_eq!(tears_at(&suggested, |place| place), None);
        assert_eq!(tears(&[(55, 63, "a"), (63, 84, "â")]), None);
    }

    #[test]
    fn the_last_word_tells_whether_it_is_still_the_same_box() {
        assert!(ends_near("tiếng ", "Tiếng"));
        assert!(ends_near("tiếng, ", "tiếng"));
        assert!(!ends_near("", "tiếng"));
        assert!(!ends_near("tiếng việt ", "tiếng"));
    }

    #[test]
    fn lists_are_told_apart_from_text_boxes() {
        for class in [
            "DirectUIHWND",
            "SysListView32",
            "WindowsForms10.SysTreeView32.app.0.141b42a_r6_ad1",
            "TListBox",
            "Button",
        ] {
            assert!(is_list_or_button(class), "{class}");
        }
        for class in [
            "Edit",
            "RichEdit50W",
            "Scintilla",
            "Window Class",
            "Notepad",
            "",
        ] {
            assert!(!is_list_or_button(class), "{class}");
        }
    }
}
