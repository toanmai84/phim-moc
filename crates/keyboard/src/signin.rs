//! Giữ bàn phím người dùng đang chọn (Phím Mộc hay tiếng Anh) qua khoá màn hình và khởi động lại.
//!
//! Windows tự đăng nhập sẵn rồi khoá màn hình. Các ứng dụng chạy trong lúc khoá nhận đúng bàn
//! phím đầu danh sách, nhưng người dùng vừa mở khoá thì cả phiên bị đổi sang bàn phím kia: chỗ
//! đang hiện "VIE" thành "ENG". Khoá bằng Win+L rồi mở lại cũng vậy. Danh sách nạp (`Preload`)
//! không ngăn được, nên phải có chương trình chọn lại.
//!
//! Windows cũng không nhớ người dùng đang dùng bàn phím nào, và không báo khi họ đổi bằng
//! Win+Space. Vì thế chương trình ở lại suốt phiên: ghi lựa chọn mỗi khi đổi, mở khoá thì trả lại.

use std::cell::Cell;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, WPARAM,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::System::RemoteDesktop::{
    NOTIFY_FOR_THIS_SESSION, WTS_CURRENT_SESSION, WTSFreeMemory, WTSINFOEXW,
    WTSQuerySessionInformationW, WTSRegisterSessionNotification, WTSSessionInfoEx,
};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyboardLayout, GetLastInputInfo, HKL, LASTINPUTINFO, VIRTUAL_KEY,
    VK_LBUTTON, VK_LWIN, VK_MENU, VK_RWIN,
};
use windows::Win32::UI::TextServices::{
    CLSID_TF_InputProcessorProfiles, ITfInputProcessorProfileMgr,
    TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE, TF_IPPMF_FORSESSION, TF_PROFILETYPE_INPUTPROCESSOR,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, FindWindowW, GetForegroundWindow,
    GetShellWindow, GetWindowThreadProcessId, IsGUIThread, MSG, MWMO_INPUTAVAILABLE,
    MsgWaitForMultipleObjectsEx, PM_REMOVE, PeekMessageW, PostMessageW, QS_ALLINPUT,
    RegisterClassW, SPI_GETTHREADLOCALINPUTSETTINGS, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    SetForegroundWindow, SystemParametersInfoW, WM_CLOSE, WM_ENDSESSION, WM_INPUTLANGCHANGEREQUEST,
    WM_QUERYENDSESSION, WM_WTSSESSION_CHANGE, WNDCLASSW, WTS_SESSION_LOCK,
};
use windows::core::{BOOL, PCWSTR, PWSTR, w};

use phimmoc_tsf::{CLSID_PHIMMOC, LANGID_VIETNAMESE, PROFILE_PHIMMOC, diagnose};

use phimmoc_config::now;
use phimmoc_config::registry::{get_string, set_string};

use crate::{Problem, SETTINGS, find_problems, is_vietnamese, session_layouts, startup_layout};

/// Bản debug dùng tên riêng, để bài thử `scripts/nho-ban-phim.ps1` chạy được cạnh bản đã cài.
macro_rules! own_name {
    ($name:literal) => {
        if cfg!(debug_assertions) {
            concat!($name, "Dev")
        } else {
            $name
        }
    };
}

/// Tham số để tác vụ đăng nhập của Windows gọi [`keep_choice`].
pub const SIGN_IN_ARG: &str = "--sign-in";
/// Như [`SIGN_IN_ARG`], nhưng giữ bàn phím hiện tại: bộ cài dùng ngay sau khi cài xong.
pub const KEEP_ARG: &str = "--keep-choice";

/// Nhật ký của lần đăng nhập gần nhất, để biết vì sao Phím Mộc không được chọn. Chỉ có giờ và mã bàn
/// phím, không có chữ người dùng gõ.
pub(crate) const LOG: &str = own_name!("LastSignIn");
/// Như [`LOG`], cho lần mở khoá gần nhất.
pub(crate) const UNLOCK_LOG: &str = own_name!("LastUnlock");
const LOG_LINES: usize = 60;
/// Bàn phím người dùng chọn gần nhất, dạng `04090409`.
pub(crate) const CHOICE: &str = own_name!("LastKeyboard");
const KEEPER: PCWSTR = if cfg!(debug_assertions) {
    w!("PhimMocKeeperDev")
} else {
    w!("PhimMocKeeper")
};
const ONLY_ONE: PCWSTR = if cfg!(debug_assertions) {
    w!("Local\\PhimMocSignInDev")
} else {
    w!("Local\\PhimMocSignIn")
};

const TICK: Duration = Duration::from_millis(250);
/// Máy khoá lâu (để qua đêm) thì hỏi thưa đi cho đỡ tốn điện.
const SLOW_TICK: Duration = Duration::from_secs(1);
const LONG_LOCK: Duration = Duration::from_secs(300);
/// Nhịp xem cửa sổ đầu tiên đã lên chưa. Chưa có cửa sổ nào thì chọn bàn phím không ăn, nên nó vừa lên
/// là phải chọn ngay, không thì người dùng thấy ENG chớp qua.
const FRONT: Duration = Duration::from_millis(25);
/// Nhịp hỏi bàn phím khi đang dùng máy, và khi không ai đụng tới máy.
const BUSY: Duration = Duration::from_millis(250);
const IDLE: Duration = Duration::from_secs(1);
/// Đang dùng máy liên tục thì cứ chừng này nhịp [`BUSY`] lại hỏi cả phiên một lần.
const FULL_LOOK: u32 = 16;

/// Canh thế nào sau khi mở khoá, tính bằng nhịp [`TICK`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Watch {
    /// Trước nhịp này mà thấy bàn phím khác thì chắc chắn là do Windows.
    settled: u32,
    last: u32,
    /// Sau `settled` vẫn được giành lại một lần dù người dùng đang bấm phím.
    insist: bool,
    /// Nhịp đưa màn hình nền ra trước nếu chưa cửa sổ nào nhận phím.
    focus_at: u32,
}

/// Vừa bật máy: các chương trình tự chạy còn mở dồn dập trong một phút đầu.
const SIGN_IN: Watch = Watch {
    settled: 20,
    last: 240,
    insist: true,
    focus_at: 1,
};
/// Mở khoá lại (Win+L): cửa sổ cũ vẫn còn, Windows sẽ tự đưa nó ra trước.
const UNLOCK: Watch = Watch {
    settled: 12,
    last: 40,
    insist: false,
    focus_at: 8,
};
/// Đăng nhập chưa lâu hơn chừng này thì là vừa bật máy.
const JUST_SIGNED_IN_SECONDS: i64 = 120;

/// Cửa sổ chạy quyền quản trị không nhận lệnh đổi bàn phím từ đây: thử vài lần rồi thôi.
const MOST_LATE: u32 = 8;
/// Vừa bấm phím hay chuột trong khoảng này thì có thể chính người dùng đổi bàn phím.
const RECENT_INPUT: Duration = Duration::from_millis(1500);

/// Vừa bấm Win, Alt hay chuột trong chừng này nhịp thì chính người dùng đổi bàn phím.
const HAND_TICKS: u32 = 8;

/// Mã bàn phím của Windows (HKL); nửa dưới là ngôn ngữ.
type Layout = u32;

fn is_ours(layout: Layout) -> bool {
    layout & 0xffff == u32::from(LANGID_VIETNAMESE)
}

/// Nửa trên của Tiếng Việt là bàn phím nền, khác nhau tuỳ máy, nên chỉ so ngôn ngữ.
fn same(a: Layout, b: Layout) -> bool {
    a == b || (is_ours(a) && is_ours(b))
}

/// Những gì thấy ở một nhịp canh sau khi mở khoá.
#[derive(Debug, Clone, Copy, Default)]
struct Seen {
    /// Đang đúng bàn phím người dùng chọn.
    right: bool,
    /// Bàn phím cần giữ là Phím Mộc.
    ours: bool,
    /// Vừa bấm phím hay nút dùng để đổi bàn phím.
    by_hand: bool,
    recent_input: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Stay,
    /// Windows đổi: chọn lại bàn phím của người dùng.
    Restore,
    /// Người dùng đổi: từ giờ giữ bàn phím này.
    Follow,
}

/// Làm gì ở nhịp thứ `tick` sau khi mở khoá. `late`: số lần đã sửa sau `settled`.
fn step(w: Watch, tick: u32, seen: Seen, late: u32) -> Step {
    if seen.right {
        // Lúc bật máy, `ctfmon` có thể mới chạy xong: chọn lại cho nó nối bộ gõ vào ứng dụng, nhưng
        // không chen ngang khi người dùng đang gõ.
        let again = w.insist && (tick == 8 || tick == w.settled) && !seen.recent_input;
        return if seen.ours && (tick == 0 || again) {
            Step::Restore
        } else {
            Step::Stay
        };
    }
    if tick <= w.settled {
        Step::Restore
    } else if seen.by_hand {
        Step::Follow
    } else if seen.recent_input {
        // Đang gõ mật khẩu hay gõ chữ mà bàn phím đổi: lúc bật máy thì ngờ Windows trước.
        if w.insist && late == 0 {
            Step::Restore
        } else {
            Step::Follow
        }
    } else if late < MOST_LATE {
        Step::Restore
    } else {
        Step::Stay
    }
}

struct Session {
    locked: bool,
    just_signed_in: bool,
}

/// Không hỏi được thì coi như đang mở, và vừa đăng nhập.
fn session() -> Session {
    /// `WTS_SESSIONSTATE_LOCK` theo tài liệu của Microsoft.
    const LOCKED: i32 = 0;
    let mut found = Session {
        locked: false,
        just_signed_in: true,
    };
    let mut data = PWSTR::null();
    let mut size = 0u32;
    unsafe {
        let asked = WTSQuerySessionInformationW(
            None,
            WTS_CURRENT_SESSION,
            WTSSessionInfoEx,
            &mut data,
            &mut size,
        );
        if asked.is_err() || data.is_null() {
            return found;
        }
        if size as usize >= size_of::<WTSINFOEXW>() {
            // SAFETY: Windows trả về một WTSINFOEXW, đã kiểm tra đủ cỡ; đọc không cần căn lề.
            let info = data.0.cast::<WTSINFOEXW>().read_unaligned();
            if info.Level == 1 {
                let info = info.Data.WTSInfoExLevel1;
                // Giờ của Windows tính bằng 100 nano giây.
                let age = info.CurrentTime.saturating_sub(info.LogonTime) / 10_000_000;
                found.locked = info.SessionFlags == LOCKED;
                found.just_signed_in = info.LogonTime == 0 || age < JUST_SIGNED_IN_SECONDS;
            }
        }
        WTSFreeMemory(data.0.cast());
    }
    found
}

/// Chỉ một tiến trình canh mỗi lúc: tác vụ đăng nhập còn đang chờ thì lượt mở khoá đầu tiên là của
/// nó. Windows tự trả khoá này khi tiến trình thoát.
fn is_first(name: PCWSTR) -> bool {
    unsafe {
        let Ok(made) = CreateMutexW(None, false, name) else {
            return true;
        };
        let first = GetLastError() != ERROR_ALREADY_EXISTS;
        if !first {
            // Giữ lại thì chính mình làm khoá còn mãi.
            let _ = CloseHandle(made);
        }
        first
    }
}

/// Bàn phím của một luồng (0: luồng đang chạy).
fn layout_of(thread: u32) -> Layout {
    unsafe { GetKeyboardLayout(thread) }.0 as usize as Layout
}

/// Bàn phím mà chương trình mở ra lúc này sẽ nhận: đúng bằng của một luồng mới. Không hỏi luồng của
/// mình được, vì nó giữ bàn phím mình vừa chọn dù cả phiên đã bị đổi.
fn session_layout() -> Layout {
    std::thread::spawn(|| {
        // Luồng chỉ được gán bàn phím khi thành luồng có giao diện.
        let _ = unsafe { IsGUIThread(true) };
        layout_of(0)
    })
    .join()
    .unwrap_or(0)
}

/// Bàn phím của cửa sổ đang ở trước; vừa mở khoá thì thường chưa có cửa sổ nào.
fn foreground_layout() -> Option<Layout> {
    let thread = unsafe { GetWindowThreadProcessId(GetForegroundWindow(), None) };
    (thread != 0).then(|| layout_of(thread))
}

/// Lúc bấm phím hay chuột gần nhất (theo `GetTickCount`), không biết là phím nào.
fn last_input() -> Option<u32> {
    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    let known = unsafe { GetLastInputInfo(&mut info) }.as_bool();
    known.then_some(info.dwTime)
}

fn is_recent(input: Option<u32>) -> bool {
    let now = unsafe { GetTickCount() };
    input.is_some_and(|at| u128::from(now.wrapping_sub(at)) < RECENT_INPUT.as_millis())
}

struct Log {
    name: &'static str,
    /// Ngày giờ bắt đầu: nhật ký cũ nằm lại tới lần sau, không có ngày thì dễ đọc nhầm.
    date: String,
    started: Instant,
    lines: Vec<String>,
}

impl Log {
    fn add(&mut self, args: std::fmt::Arguments<'_>) {
        diagnose(format_args!("đăng nhập: {args}"));
        if self.lines.len() >= LOG_LINES {
            return;
        }
        let seconds = self.started.elapsed().as_secs_f32();
        self.lines.push(format!("{seconds:.1}s {args}"));
        // Ghi ngay từng dòng: tắt máy giữa chừng vẫn còn.
        let _ = set_string(
            HKEY_CURRENT_USER,
            SETTINGS,
            self.name,
            &format!("{}: {}", self.date, self.lines.join("; ")),
        );
    }
}

/// Nhật ký của lần đăng nhập và lần mở khoá gần nhất, nếu có.
pub fn last_sign_in() -> [Option<String>; 2] {
    [LOG, UNLOCK_LOG].map(|name| get_string(HKEY_CURRENT_USER, SETTINGS, name))
}

/// Đã bấm Win, Alt hay chuột trái từ lần hỏi trước chưa: các cách đổi bàn phím đều cần một trong số
/// đó. Không hỏi phím chữ nào.
fn pressed_a_switch_key() -> bool {
    // Hỏi đủ cả bốn để xoá dấu "đã bấm" của từng phím.
    [VK_LWIN, VK_RWIN, VK_MENU, VK_LBUTTON]
        .map(|VIRTUAL_KEY(key)| unsafe { GetAsyncKeyState(i32::from(key)) } != 0)
        .contains(&true)
}

thread_local! {
    /// Vừa khoá hay mở khoá: đừng chờ hết nhịp.
    static WOKEN: Cell<bool> = const { Cell::new(false) };
    /// Windows nhận báo khoá máy cho cửa sổ này; không thì phải tự hỏi đều.
    static TOLD: Cell<bool> = const { Cell::new(false) };
    /// Đã khoá, kể cả khi tới lúc đọc tin thì máy đã mở lại (máy vừa ngủ dậy).
    static WAS_LOCKED: Cell<bool> = const { Cell::new(false) };
    /// Windows đang tắt máy hay đăng xuất: bàn phím đổi lúc này không phải do người dùng.
    static ENDING: Cell<bool> = const { Cell::new(false) };
    static STOPPED: Cell<bool> = const { Cell::new(false) };
}

extern "system" fn keeper_proc(window: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_WTSSESSION_CHANGE => {
            WOKEN.set(true);
            if w.0 == WTS_SESSION_LOCK as usize {
                WAS_LOCKED.set(true);
            }
        }
        WM_QUERYENDSESSION => {
            ENDING.set(true);
            return LRESULT(1);
        }
        WM_ENDSESSION => {
            // `w` bằng 0: có ứng dụng xin dừng việc tắt máy.
            ENDING.set(w.0 != 0);
            STOPPED.set(w.0 != 0);
        }
        WM_CLOSE => STOPPED.set(true),
        _ => return unsafe { DefWindowProcW(window, msg, w, l) },
    }
    LRESULT(0)
}

/// Cửa sổ ẩn để Windows báo khoá, mở khoá, tắt máy, và để [`stop_keeping`] tìm thấy.
fn open_window() {
    let class = WNDCLASSW {
        lpfnWndProc: Some(keeper_proc),
        lpszClassName: KEEPER,
        ..Default::default()
    };
    unsafe {
        RegisterClassW(&class);
        let window = CreateWindowExW(
            Default::default(),
            KEEPER,
            PCWSTR::null(),
            Default::default(),
            0,
            0,
            0,
            0,
            None,
            None,
            None,
            None,
        );
        if let Ok(window) = window {
            TOLD.set(WTSRegisterSessionNotification(window, NOTIFY_FOR_THIS_SESSION).is_ok());
        }
    }
}

/// Bảo chương trình đang canh thoát (bộ cài gọi trước khi thay hay gỡ file), chờ nó tối đa 2 giây.
/// Trả về: có chương trình nào đang canh không.
pub fn stop_keeping() -> bool {
    for i in 0..20 {
        let Ok(window) = (unsafe { FindWindowW(KEEPER, None) }) else {
            return i > 0;
        };
        let _ = unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        std::thread::sleep(Duration::from_millis(100));
    }
    true
}

/// Chờ mà vẫn nhận tin nhắn: TSF báo đổi bàn phím cho các ứng dụng qua cửa sổ của luồng này. Dừng
/// sớm khi vừa khoá, vừa mở khoá hay phải thoát. Trả về: Windows có vừa báo khoá hay mở khoá không.
fn wait(time: Duration) -> bool {
    let start = Instant::now();
    let mut msg = MSG::default();
    loop {
        while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe { DispatchMessageW(&msg) };
        }
        let left = time.saturating_sub(start.elapsed());
        let woken = WOKEN.take();
        if left.is_zero() || woken || STOPPED.get() {
            return woken;
        }
        let left = left.as_millis() as u32 + 1;
        unsafe { MsgWaitForMultipleObjectsEx(None, left, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
    }
}

/// Như [`wait`] một nhịp [`TICK`], nhưng dừng ngay khi có cửa sổ nhận phím.
fn wait_for_front() -> bool {
    let start = Instant::now();
    loop {
        let woken = wait(FRONT);
        if woken || STOPPED.get() || start.elapsed() >= TICK || foreground_layout().is_some() {
            return woken;
        }
    }
}

/// Chuyển cả phiên sang `layout`. `tick` để lần sau thử cách khác nếu lần này không ăn.
fn choose(
    profiles: &ITfInputProcessorProfileMgr,
    layout: Layout,
    now: Layout,
    tick: u32,
) -> windows::core::Result<()> {
    let flags = TF_IPPMF_FORSESSION | TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE;
    let nothing = HKL::default();
    unsafe {
        if is_ours(layout) {
            return profiles.ActivateProfile(
                TF_PROFILETYPE_INPUTPROCESSOR,
                LANGID_VIETNAMESE,
                &CLSID_PHIMMOC,
                &PROFILE_PHIMMOC,
                nothing,
                flags,
            );
        }
        // `ActivateProfile` với bàn phím thường luôn báo được mà không đổi gì. Tắt bộ gõ thì cả phiên
        // về bàn phím dùng trước đó; còn muốn đúng một bàn phím thì phải nhờ cửa sổ đang ở trước.
        if is_ours(now) && tick % 2 == 0 {
            return profiles.DeactivateProfile(
                TF_PROFILETYPE_INPUTPROCESSOR,
                LANGID_VIETNAMESE,
                &CLSID_PHIMMOC,
                &PROFILE_PHIMMOC,
                nothing,
                TF_IPPMF_FORSESSION,
            );
        }
        let front = GetForegroundWindow();
        let window = if front.is_invalid() {
            GetShellWindow()
        } else {
            front
        };
        let layout = LPARAM(to_hkl(layout).0 as isize);
        PostMessageW(Some(window), WM_INPUTLANGCHANGEREQUEST, WPARAM(0), layout)
    }
}

/// Windows mở rộng dấu khi giữ mã 32 bit trong con trỏ 64 bit.
fn to_hkl(layout: Layout) -> HKL {
    HKL(layout as i32 as isize as _)
}

fn has_layout(layout: Layout) -> bool {
    session_layouts().contains(&to_hkl(layout))
}

fn parse_choice(text: &str) -> Option<Layout> {
    u32::from_str_radix(text, 16).ok().filter(|&l| l != 0)
}

fn remember(layout: Layout) {
    let _ = set_string(
        HKEY_CURRENT_USER,
        SETTINGS,
        CHOICE,
        &format!("{layout:08x}"),
    );
}

/// Người dùng đã bật "mỗi cửa sổ một bàn phím" của Windows: khi đó bàn phím của phiên đứng yên, chỉ
/// từng cửa sổ đổi, nên không có gì chung để nhớ hay trả lại.
pub fn is_per_window() -> bool {
    let mut on = BOOL(0);
    let asked = unsafe {
        SystemParametersInfoW(
            SPI_GETTHREADLOCALINPUTSETTINGS,
            0,
            Some((&raw mut on).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    asked.is_ok() && on.as_bool()
}

fn open_profiles() -> Option<ITfInputProcessorProfileMgr> {
    unsafe { CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER) }.ok()
}

/// Đổi khỏi Phím Mộc rồi đổi lại, như bấm Win+Space hai lần. Vừa nâng cấp xong có khi Windows vẫn hiện
/// "VIE" mà ứng dụng mở sau đó gõ không ra dấu, tới khi đổi qua lại như vậy.
fn select_again(log: &mut Log) {
    let ours = session_layout();
    if !is_ours(ours) || is_per_window() {
        return;
    }
    let Some(profiles) = open_profiles() else {
        return;
    };
    let away = choose(&profiles, 0, ours, 0).is_ok();
    // Chưa đổi khỏi thì chọn lại không có tác dụng gì. Đổi đi rồi thì phải đổi về cho bằng được.
    let left = away && (0..20).any(|_| wait_a_little() && !is_ours(session_layout()));
    let back = (0..40).any(|_| {
        let _ = choose(&profiles, ours, 0, 0);
        wait_a_little() && is_ours(session_layout())
    });
    log.add(format_args!("chọn lại sau khi cài: đi={left}, về={back}"));
}

fn wait_a_little() -> bool {
    wait(Duration::from_millis(50));
    true
}

/// Bàn phím cần trả lại: cái người dùng chọn gần nhất. Chưa ghi lần nào thì là Phím Mộc nếu Tiếng
/// Việt đứng đầu danh sách. `None`: để yên cho Windows, vì bàn phím ấy không còn, Tiếng Việt đang dùng
/// bộ gõ khác, hay mỗi cửa sổ có bàn phím riêng.
fn wanted() -> Option<Layout> {
    if is_per_window() {
        return None;
    }
    let saved = get_string(HKEY_CURRENT_USER, SETTINGS, CHOICE)
        .as_deref()
        .and_then(parse_choice);
    let first = || {
        startup_layout()
            .as_deref()
            .is_some_and(is_vietnamese)
            .then_some(u32::from(LANGID_VIETNAMESE))
    };
    let layout = saved.or_else(first)?;
    let usable = if is_ours(layout) {
        let elsewhere = [
            Problem::NotInstalled,
            Problem::NotListed,
            Problem::NotDefault,
        ];
        !find_problems().iter().any(|p| elsewhere.contains(p))
    } else {
        has_layout(layout)
    };
    usable.then_some(layout)
}

/// Chạy suốt phiên đăng nhập: nhớ bàn phím người dùng chọn, trả lại sau mỗi lần mở khoá. Phải là tiến
/// trình riêng (dùng COM của luồng này tới khi thoát). `restore`: trả lại ngay lúc bắt đầu.
pub fn keep_choice(restore: bool) {
    // Bộ cài vừa bảo tiến trình cũ thoát thì chờ nó một chút.
    let tries = if restore { 1 } else { 20 };
    let first = (0..tries).any(|i| {
        if i > 0 {
            std::thread::sleep(Duration::from_millis(100));
        }
        is_first(ONLY_ONE)
    });
    if !first || unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_err() {
        return;
    }
    open_window();
    let start = session();
    let (mut name, mut watch) = if start.just_signed_in && restore {
        (LOG, SIGN_IN)
    } else {
        (UNLOCK_LOG, UNLOCK)
    };
    let mut skip = !restore && !start.locked;
    while !STOPPED.get() {
        let mut log = Log {
            name,
            date: now(),
            started: Instant::now(),
            lines: Vec::new(),
        };
        let last = if skip {
            select_again(&mut log);
            None
        } else {
            restore_after_unlock(&mut log, watch)
        };
        skip = false;
        follow_until_locked(&mut log, last);
        (name, watch) = (UNLOCK_LOG, UNLOCK);
    }
}

/// Chờ mở khoá (nếu đang khoá), trả lại bàn phím của người dùng rồi canh một lúc. Trả về bàn phím
/// của phiên thấy ở nhịp cuối.
fn restore_after_unlock(log: &mut Log, mut watch: Watch) -> Option<Layout> {
    let mut locked = session().locked;
    let mut target = wanted();
    log.add(format_args!("bắt đầu, cần={target:08x?}, khoá={locked}"));
    let mut profiles: Option<ITfInputProcessorProfileMgr> = None;
    let (mut tick, mut late, mut focused, mut seen, mut hand) = (0, 0, false, None, HAND_TICKS);
    let mut woken = false;
    while tick <= watch.last && !STOPPED.get() && !ENDING.get() {
        let now_locked = session().locked;
        if now_locked != locked {
            locked = now_locked;
            log.add(format_args!("khoá={locked}, được báo={woken}"));
            if locked && tick > 0 {
                // Đã dùng máy rồi mới khoá lại.
                watch = UNLOCK;
            }
        }
        if locked {
            (tick, late, focused, hand) = (0, 0, false, HAND_TICKS);
            let long = log.started.elapsed() > LONG_LOCK;
            woken = wait(if long { SLOW_TICK } else { TICK });
            continue;
        }
        let layout = target?;
        let (session, front) = (session_layout(), foreground_layout());
        if seen != Some((session, front)) {
            seen = Some((session, front));
            log.add(format_args!("phiên={session:08x}, trước={front:08x?}"));
        }
        // Chưa cửa sổ nào nhận phím thì Windows hiện VIE mà không có biểu tượng Phím Mộc: đưa màn
        // hình nền ra trước, như khi người dùng bấm vào nó.
        if front.is_none() && !focused && tick >= watch.focus_at {
            focused = true;
            let done = unsafe { SetForegroundWindow(GetShellWindow()) }.as_bool();
            log.add(format_args!("đưa màn hình nền ra trước: {done}"));
        }
        hand = if pressed_a_switch_key() { 0 } else { hand + 1 };
        let now = Seen {
            right: same(session, layout) && front.is_none_or(|l| same(l, layout)),
            ours: is_ours(layout),
            by_hand: hand < HAND_TICKS,
            recent_input: is_recent(last_input()),
        };
        match step(watch, tick, now, late) {
            Step::Stay => {}
            // Mới chỉ cửa sổ đang ở trước đổi: đợi nhịp sau xem cả phiên có đổi không.
            Step::Follow if same(session, layout) => {}
            Step::Follow => {
                log.add(format_args!("nhịp {tick} theo người dùng: {session:08x}"));
                remember(session);
                target = Some(session);
            }
            Step::Restore => {
                late += u32::from(tick > watch.settled);
                if profiles.is_none() {
                    profiles = open_profiles();
                }
                let result = match profiles.as_ref().map(|p| choose(p, layout, session, tick)) {
                    Some(Ok(())) => "được".to_owned(),
                    Some(Err(e)) => format!("lỗi {:08x}", e.code().0),
                    None => "không có TSF".to_owned(),
                };
                log.add(format_args!("nhịp {tick} chọn {layout:08x}: {result}"));
            }
        }
        woken = if front.is_none() {
            wait_for_front()
        } else {
            wait(TICK)
        };
        tick += 1;
    }
    log.add(format_args!("xong"));
    // Lần khoá này đã lo xong; nếu đang khoá lại thì `follow_until_locked` hỏi ngay từ đầu.
    WAS_LOCKED.set(false);
    seen.map(|(session, _)| session)
}

/// Ghi lại mỗi lần người dùng đổi bàn phím, tới khi khoá màn hình. `last`: bàn phím thấy lần cuối, để
/// không sót lần đổi xảy ra ngay trước khi vào đây.
///
/// Hỏi bàn phím của phiên phải mở một luồng, còn hỏi của cửa sổ đang ở trước thì rẻ hơn trăm lần. Nên không
/// ai bấm gì thì thôi, có người bấm thì xem cửa sổ trước, thấy khác mới hỏi cả phiên. Có cửa sổ trả lời
/// sai (treo, hay cửa sổ dòng lệnh kiểu cũ), nên họ ngừng tay vẫn hỏi cả phiên thêm một lần.
fn follow_until_locked(log: &mut Log, last: Option<Layout>) {
    let mut settled = last.unwrap_or_else(session_layout);
    // Chưa ghi lần nào thì bàn phím hiện tại là lựa chọn của họ.
    if get_string(HKEY_CURRENT_USER, SETTINGS, CHOICE).is_none() && !session().locked {
        remember(settled);
    }
    let mut candidate = settled;
    let mut looked_at = None;
    // Số nhịp đã tin cửa sổ đang ở trước mà chưa hỏi cả phiên.
    let mut trusted = 0;
    while !STOPPED.get() {
        // Vừa thấy đổi thì xem lại sớm: người dùng có thể khởi động lại máy ngay sau đó.
        let pending = !same(candidate, settled);
        let woken = wait(if pending || is_recent(last_input()) {
            BUSY
        } else {
            IDLE
        });
        if ENDING.get() {
            continue;
        }
        let input = last_input();
        let touched = input.is_none() || input != looked_at || is_recent(input);
        looked_at = input;
        if !(pending || woken) && TOLD.get() {
            let unchanged = || foreground_layout().is_some_and(|l| same(l, settled));
            if touched && trusted < FULL_LOOK && unchanged() {
                trusted += 1;
                continue;
            }
            if !touched && trusted == 0 {
                continue;
            }
        }
        trusted = 0;
        if WAS_LOCKED.take() || session().locked {
            log.add(format_args!("khoá, đang nhớ {settled:08x}"));
            return;
        }
        let now = session_layout();
        // Phải thấy hai nhịp liền: Windows đổi ngay lúc khoá thì chưa kịp tính là người dùng.
        if now != 0 && !same(now, settled) && now == candidate {
            settled = now;
            remember(now);
            log.add(format_args!("người dùng đổi sang {now:08x}"));
        }
        candidate = now;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WRONG: Seen = Seen {
        right: false,
        ours: true,
        by_hand: false,
        recent_input: false,
    };
    const RIGHT: Seen = Seen {
        right: true,
        ..WRONG
    };
    const TYPING: Seen = Seen {
        recent_input: true,
        ..WRONG
    };
    const BY_HAND: Seen = Seen {
        by_hand: true,
        ..TYPING
    };

    #[test]
    fn corrects_windows_whichever_keyboard_was_chosen() {
        for w in [SIGN_IN, UNLOCK] {
            for ours in [true, false] {
                let with = |seen| Seen { ours, ..seen };
                // Mấy giây đầu bị Windows đổi thì luôn đổi lại; đang đúng thì để yên.
                for tick in 0..=w.settled {
                    assert_eq!(step(w, tick, with(WRONG), 0), Step::Restore);
                    assert_eq!(step(w, tick, with(TYPING), 0), Step::Restore);
                }
                assert_eq!(step(w, 3, with(RIGHT), 0), Step::Stay);
                assert_eq!(step(w, 30, with(RIGHT), 0), Step::Stay);
                // Sau đó không ai đụng tới máy mà đổi thì cũng là Windows, nhưng không thử mãi.
                assert_eq!(step(w, 30, with(WRONG), 1), Step::Restore);
                assert_eq!(step(w, 30, with(WRONG), MOST_LATE), Step::Stay);
            }
            // Vừa mở khoá, Phím Mộc đang hiện có thể chưa nối vào ứng dụng; tiếng Anh thì không cần.
            assert_eq!(step(w, 0, RIGHT, 0), Step::Restore);
            let english = Seen {
                ours: false,
                ..RIGHT
            };
            assert!((0..=w.last).all(|t| step(w, t, english, 0) == Step::Stay));
        }
        assert_eq!(step(SIGN_IN, 8, RIGHT, 0), Step::Restore);
        let typing = Seen {
            right: true,
            ..TYPING
        };
        assert!((1..240).all(|t| step(SIGN_IN, t, typing, 0) == Step::Stay));
        // Lúc bật máy, đang gõ mà bị đổi thì giành lại một lần.
        assert_eq!(step(SIGN_IN, 100, TYPING, 0), Step::Restore);
        assert_eq!(step(SIGN_IN, 100, TYPING, 1), Step::Follow);
    }

    #[test]
    fn follows_the_user_instead_of_fighting() {
        // Bản 0.2.10: đổi sang ENG ngay sau khi mở khoá thì hơn một giây sau bị đổi ngược lại.
        for w in [SIGN_IN, UNLOCK] {
            for late in [0, 1, MOST_LATE] {
                assert!(
                    (w.settled + 1..=w.last).all(|t| step(w, t, BY_HAND, late) == Step::Follow)
                );
            }
        }
        assert_eq!(step(UNLOCK, 19, TYPING, 0), Step::Follow);
    }

    #[test]
    fn a_choice_is_kept_as_the_layout_code() {
        assert_eq!(parse_choice("04090409"), Some(0x0409_0409));
        assert_eq!(parse_choice("f0c10409"), Some(0xf0c1_0409));
        for bad in ["", "0", "xyz", "104090409"] {
            assert_eq!(parse_choice(bad), None);
        }
        assert!(same(0x0409_042a, 0x042a) && !same(0x0409_042a, 0x0409_0409));
        assert!(!same(0x0409_0409, 0xf0c1_0409));
        assert!(has_layout(session_layout()) && !has_layout(0x1234_5678));
    }

    #[test]
    fn only_one_watcher_at_a_time() {
        // Khoá riêng: máy đang cài Phím Mộc thì tiến trình canh thật đã giữ khoá kia.
        let name = w!("Local\\PhimMocSignInTest");
        assert!(is_first(name));
        assert!(!is_first(name));
    }

    #[test]
    fn a_new_thread_tells_the_session_layout() {
        assert_ne!(session_layout(), 0);
    }

    #[test]
    fn asking_about_the_lock_is_safe_to_repeat() {
        // Chỉ cần hỏi được mà không hỏng bộ nhớ: máy build có thể đang khoá hay không.
        for _ in 0..100 {
            let _ = session();
        }
    }
}
