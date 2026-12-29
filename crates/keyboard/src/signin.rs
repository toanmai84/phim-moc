//! Chọn lại Phím Mộc sau khi đăng nhập và sau mỗi lần mở khoá màn hình.
//!
//! Windows tự đăng nhập sẵn rồi khoá màn hình. Các ứng dụng chạy trong lúc khoá nhận đúng bàn
//! phím đầu danh sách, nhưng người dùng vừa mở khoá thì cả phiên bị đổi sang bàn phím kia: chỗ
//! đang hiện "VIE" thành "ENG". Khoá bằng Win+L rồi mở lại cũng vậy. Danh sách nạp (`Preload`)
//! không ngăn được, nên phải có chương trình chọn lại. Tác vụ của Windows chạy nó đúng hai lúc ấy; xong việc
//! thì nó thoát.
//!
//! Các bản tới 2.1.0 ở lại suốt phiên để nhớ người dùng đang dùng VIE hay ENG. Windows cũng tự đổi bàn phím lúc
//! người dùng đang ngồi máy (hộp thoại xin quyền quản trị…) nên có lần nhớ nhầm ENG, rồi mở khoá nào cũng trả
//! lại ENG. Vì vậy không nhớ gì nữa.

use std::cell::Cell;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, WPARAM,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize,
};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::System::RemoteDesktop::{
    WTS_CURRENT_SESSION, WTSFreeMemory, WTSINFOEXW, WTSQuerySessionInformationW, WTSSessionInfoEx,
};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, GetLastInputInfo, HKL, LASTINPUTINFO,
};
use windows::Win32::UI::TextServices::{
    CLSID_TF_InputProcessorProfiles, GUID_TFCAT_TIP_KEYBOARD, ITfInputProcessorProfileMgr,
    TF_INPUTPROCESSORPROFILE, TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE, TF_IPPMF_FORSESSION,
    TF_PROFILETYPE_INPUTPROCESSOR,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, FindWindowW, GetForegroundWindow,
    GetShellWindow, GetWindowThreadProcessId, IsGUIThread, MSG, MWMO_INPUTAVAILABLE,
    MsgWaitForMultipleObjectsEx, PM_REMOVE, PeekMessageW, PostMessageW, QS_ALLINPUT,
    RegisterClassW, SPI_GETTHREADLOCALINPUTSETTINGS, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    SetForegroundWindow, SystemParametersInfoW, WM_CLOSE, WM_ENDSESSION, WM_QUERYENDSESSION,
    WNDCLASSW,
};
use windows::core::{BOOL, PCWSTR, PWSTR, w};

use phimmoc_config::registry::delete_value;
use phimmoc_tsf::{CLSID_PHIMMOC, LANGID_VIETNAMESE, PROFILE_PHIMMOC, diagnose};

use crate::{Problem, SETTINGS, find_problems, is_vietnamese, session_layouts, startup_layout};

/// Tham số để tác vụ của Windows gọi [`select`].
pub const SIGN_IN_ARG: &str = "--sign-in";
/// Bộ cài gọi ngay sau khi cài xong ([`select_after_install`]).
pub const KEEP_ARG: &str = "--keep-choice";

/// Những gì các bản tới 2.1.0 ghi vào registry để nhớ bàn phím. Bản debug dùng tên riêng, để bài thử
/// `scripts/nho-ban-phim.ps1` chạy được cạnh bản đã cài.
const OLD_VALUES: [&str; 3] = if cfg!(debug_assertions) {
    ["LastSignInDev", "LastUnlockDev", "LastKeyboardDev"]
} else {
    ["LastSignIn", "LastUnlock", "LastKeyboard"]
};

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
/// Đang khoá thì đợi chừng này. Lâu hơn thì thoát: tác vụ của Windows chạy lại khi mở khoá.
const LONGEST_LOCK: Duration = Duration::from_secs(60);
/// Nhịp xem cửa sổ đầu tiên đã lên chưa. Chưa có cửa sổ nào thì chọn bàn phím không ăn, nên nó vừa lên
/// là phải chọn ngay, không thì người dùng thấy ENG chớp qua.
const FRONT: Duration = Duration::from_millis(25);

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
/// Vừa chọn lại mà Windows chưa kịp đổi: trong chừng này nhịp thì bàn phím khác chưa phải do người dùng.
const TAKES_EFFECT: u32 = 4;
/// Vừa bấm phím hay chuột trong khoảng này thì có thể chính người dùng đổi bàn phím.
const RECENT_INPUT: Duration = Duration::from_millis(1500);

/// Mã bàn phím của Windows (HKL); nửa dưới là ngôn ngữ.
type Layout = u32;

fn speaks_vietnamese(layout: Layout) -> bool {
    layout & 0xffff == u32::from(LANGID_VIETNAMESE)
}

/// Những gì thấy ở một nhịp canh sau khi mở khoá.
#[derive(Debug, Clone, Copy, Default)]
struct Seen {
    /// Phím Mộc đang được chọn.
    right: bool,
    /// Đang có cửa sổ nhận phím.
    front: bool,
    recent_input: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Stay,
    /// Windows đổi: chọn lại Phím Mộc.
    Restore,
    /// Người dùng đổi: xong việc.
    Leave,
}

/// Những lần đã chọn lại sau `settled`.
#[derive(Debug, Clone, Copy, Default)]
struct Late {
    count: u32,
    /// Nhịp của lần gần nhất.
    at: Option<u32>,
}

/// Làm gì ở nhịp thứ `tick` sau khi mở khoá.
fn step(w: Watch, tick: u32, seen: Seen, late: Late) -> Step {
    if seen.right {
        // Lúc bật máy, `ctfmon` có thể mới chạy xong: chọn lại cho nó nối bộ gõ vào ứng dụng, nhưng
        // không chen ngang khi người dùng đang gõ.
        let again = w.insist && (tick == 8 || tick == w.settled) && !seen.recent_input;
        return if tick == 0 || again {
            Step::Restore
        } else {
            Step::Stay
        };
    }
    let waiting = late.at.is_some_and(|at| tick - at <= TAKES_EFFECT);
    // Chưa cửa sổ nào nhận phím (hộp thoại xin quyền quản trị…) thì người dùng không đổi bàn phím được.
    if tick <= w.settled || !seen.front || waiting {
        Step::Restore
    } else if seen.recent_input {
        // Đang gõ mật khẩu hay gõ chữ mà bàn phím đổi: lúc bật máy thì ngờ Windows trước.
        if w.insist && late.count == 0 {
            Step::Restore
        } else {
            Step::Leave
        }
    } else if late.count < MOST_LATE {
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

/// Bàn phím mà chương trình mở ra lúc này sẽ nhận, và Phím Mộc có đang bật thật không: Tiếng Việt có thể đang
/// dùng bộ gõ khác, hay hiện "VIE" mà không có bộ gõ nào. Đúng bằng của một luồng mới. Không hỏi luồng của mình
/// được, vì nó giữ bàn phím mình vừa chọn dù cả phiên đã bị đổi.
fn session_keyboard() -> (Layout, bool) {
    std::thread::spawn(|| {
        // Luồng chỉ được gán bàn phím khi thành luồng có giao diện.
        let _ = unsafe { IsGUIThread(true) };
        let layout = layout_of(0);
        if !speaks_vietnamese(layout) {
            return (layout, false);
        }
        if unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_err() {
            return (layout, true);
        }
        let mut active = TF_INPUTPROCESSORPROFILE::default();
        let asked = open_profiles().map(|profiles| unsafe {
            profiles.GetActiveProfile(&GUID_TFCAT_TIP_KEYBOARD, &mut active)
        });
        unsafe { CoUninitialize() };
        // Không hỏi được thì tin theo ngôn ngữ, như trước.
        let ours = !matches!(asked, Some(Ok(()))) || active.clsid == CLSID_PHIMMOC;
        (layout, ours)
    })
    .join()
    .unwrap_or((0, false))
}

/// Bàn phím của cửa sổ đang ở trước; vừa mở khoá thì thường chưa có cửa sổ nào.
fn foreground_layout() -> Option<Layout> {
    let thread = unsafe { GetWindowThreadProcessId(GetForegroundWindow(), None) };
    (thread != 0).then(|| layout_of(thread))
}

/// Có ai vừa chạm vào bàn phím hay chuột không. Windows chỉ cho biết lúc nào, không cho biết phím nào.
fn had_recent_input() -> bool {
    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    let known = unsafe { GetLastInputInfo(&mut info) }.as_bool();
    let ago = unsafe { GetTickCount() }.wrapping_sub(info.dwTime);
    known && u128::from(ago) < RECENT_INPUT.as_millis()
}

thread_local! {
    /// Windows đang tắt máy hay đăng xuất.
    static ENDING: Cell<bool> = const { Cell::new(false) };
    static STOPPED: Cell<bool> = const { Cell::new(false) };
}

extern "system" fn keeper_proc(window: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_QUERYENDSESSION => {
            ENDING.set(true);
            return LRESULT(1);
        }
        // `w` bằng 0: có ứng dụng xin dừng việc tắt máy.
        WM_ENDSESSION => ENDING.set(w.0 != 0),
        WM_CLOSE => STOPPED.set(true),
        _ => return unsafe { DefWindowProcW(window, msg, w, l) },
    }
    LRESULT(0)
}

/// Cửa sổ ẩn để Windows báo tắt máy, và để [`stop_keeping`] tìm thấy.
fn open_window() {
    let class = WNDCLASSW {
        lpfnWndProc: Some(keeper_proc),
        lpszClassName: KEEPER,
        ..Default::default()
    };
    unsafe {
        RegisterClassW(&class);
        let _ = CreateWindowExW(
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
/// sớm khi phải thoát.
fn wait(time: Duration) {
    let start = Instant::now();
    let mut msg = MSG::default();
    loop {
        while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe { DispatchMessageW(&msg) };
        }
        let left = time.saturating_sub(start.elapsed());
        if left.is_zero() || STOPPED.get() {
            return;
        }
        let left = left.as_millis() as u32 + 1;
        unsafe { MsgWaitForMultipleObjectsEx(None, left, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
    }
}

/// Như [`wait`] một nhịp [`TICK`], nhưng dừng ngay khi có cửa sổ nhận phím.
fn wait_for_front() {
    let start = Instant::now();
    while !STOPPED.get() && start.elapsed() < TICK && foreground_layout().is_none() {
        wait(FRONT);
    }
}

/// Bật (`on`) hay tắt Phím Mộc cho cả phiên. Tắt thì Windows về bàn phím dùng trước đó; máy chỉ có Phím Mộc
/// thì còn lại "VIE" mà không có bộ gõ, tới khi bật lại.
fn switch(profiles: &ITfInputProcessorProfileMgr, on: bool) -> windows::core::Result<()> {
    let (kind, nothing) = (TF_PROFILETYPE_INPUTPROCESSOR, HKL::default());
    let (language, ours, profile) = (LANGID_VIETNAMESE, &CLSID_PHIMMOC, &PROFILE_PHIMMOC);
    let session = TF_IPPMF_FORSESSION;
    unsafe {
        if on {
            let flags = session | TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE;
            profiles.ActivateProfile(kind, language, ours, profile, nothing, flags)
        } else {
            profiles.DeactivateProfile(kind, language, ours, profile, nothing, session)
        }
    }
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

/// Tắt Phím Mộc rồi bật lại, như bấm Win+Space hai lần. Vừa nâng cấp xong có khi Windows vẫn hiện
/// "VIE" mà ứng dụng mở sau đó gõ không ra dấu, tới khi đổi qua lại như vậy. Đang ở bàn phím khác thì để yên.
fn select_again() {
    if is_per_window() || !session_keyboard().1 {
        return;
    }
    let Some(profiles) = open_profiles() else {
        return;
    };
    let became = |on: bool, tries: u32| {
        (0..tries).any(|_| {
            wait(Duration::from_millis(50));
            session_keyboard().1 == on
        })
    };
    let away = switch(&profiles, false).is_ok() && became(false, 20);
    let back = (0..20).any(|_| switch(&profiles, true).is_ok() && became(true, 2));
    diagnose(format_args!("chọn lại sau khi cài: đi={away}, về={back}"));
}

/// Đăng nhập hay mở khoá thì có chọn Phím Mộc không; không thì vì sao.
fn wants_us() -> Result<(), &'static str> {
    if is_per_window() {
        return Err("mỗi cửa sổ có bàn phím riêng");
    }
    if !startup_layout().as_deref().is_some_and(is_vietnamese) {
        return Err("Tiếng Việt không đứng đầu danh sách");
    }
    let elsewhere = [
        Problem::NotInstalled,
        Problem::NotListed,
        Problem::NotDefault,
    ];
    if find_problems().iter().any(|p| elsewhere.contains(p)) {
        return Err("Phím Mộc không phải bàn phím Tiếng Việt mặc định");
    }
    Ok(())
}

/// Tình trạng bàn phím lúc này, để kèm khi báo lỗi. Không lưu gì.
pub fn describe() -> String {
    let (layout, ours) = session_keyboard();
    let now = match (speaks_vietnamese(layout), ours) {
        (true, true) => "Phím Mộc",
        (true, false) => "Tiếng Việt, nhưng không phải Phím Mộc",
        _ => "bàn phím khác",
    };
    let problems = find_problems();
    let is = |found: bool| if found { "không" } else { "có" };
    let missing =
        problems.contains(&Problem::NotListed) || problems.contains(&Problem::NotInstalled);
    let layouts: Vec<String> = session_layouts()
        .iter()
        .map(|l| format!("{:08x}", l.0 as usize as Layout))
        .collect();
    format!(
        "Bàn phím đang bật: {now} ({layout:08x})\r\nPhím Mộc có trong danh sách: {}, là mặc định của Tiếng Việt: {}\r\nCác bàn phím của phiên: {}\r\nĐăng nhập, mở khoá sẽ chọn: {}",
        is(missing),
        is(missing || problems.contains(&Problem::NotDefault)),
        layouts.join(", "),
        match wants_us() {
            Ok(()) => "Phím Mộc".to_owned(),
            Err(why) => format!("để yên, vì {why}"),
        }
    )
}

/// Xoá những gì các bản trước đã ghi để nhớ bàn phím.
pub(crate) fn forget_old_values() {
    for name in OLD_VALUES {
        let _ = delete_value(HKEY_CURRENT_USER, SETTINGS, name);
    }
}

/// Sẵn sàng làm việc: là tiến trình duy nhất, đã có COM và cửa sổ ẩn.
fn begin() -> bool {
    // Tiến trình của lần trước có thể sắp thoát: chờ nó một chút.
    let first = (0..20).any(|i| {
        if i > 0 {
            std::thread::sleep(Duration::from_millis(100));
        }
        is_first(ONLY_ONE)
    });
    if !first || unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_err() {
        return false;
    }
    open_window();
    true
}

/// Vừa cài xong: nối bộ gõ vào các ứng dụng mở sau đó. Phải là tiến trình riêng.
pub fn select_after_install() {
    if begin() {
        select_again();
    }
}

/// Vừa đăng nhập hay mở khoá: chọn Phím Mộc, canh cho tới khi Windows thôi đổi (dưới một phút) rồi thoát. Phải
/// là tiến trình riêng.
pub fn select() {
    forget_old_values();
    if !begin() {
        return;
    }
    if let Err(why) = wants_us() {
        diagnose(format_args!("đăng nhập: để yên, vì {why}"));
        return;
    }
    let start = session();
    let mut watch = if start.just_signed_in {
        SIGN_IN
    } else {
        UNLOCK
    };
    let mut locked = Some(Instant::now());
    let mut profiles: Option<ITfInputProcessorProfileMgr> = None;
    let (mut tick, mut late, mut focused, mut seen) = (0, Late::default(), false, None);
    while tick <= watch.last && !STOPPED.get() && !ENDING.get() {
        if session().locked {
            let since = *locked.get_or_insert_with(Instant::now);
            if since.elapsed() > LONGEST_LOCK {
                break;
            }
            if tick > 0 {
                // Đã dùng máy rồi mới khoá lại.
                watch = UNLOCK;
            }
            (tick, late, focused) = (0, Late::default(), false);
            wait(TICK);
            continue;
        }
        locked = None;
        let ((session, ours), front) = (session_keyboard(), foreground_layout());
        if seen != Some((session, ours, front)) {
            seen = Some((session, ours, front));
            diagnose(format_args!(
                "đăng nhập: nhịp {tick}, phiên={session:08x} {ours}, trước={front:08x?}"
            ));
        }
        // Chưa cửa sổ nào nhận phím thì Windows hiện VIE mà không có biểu tượng Phím Mộc: đưa màn
        // hình nền ra trước, như khi người dùng bấm vào nó.
        if front.is_none() && !focused && tick >= watch.focus_at {
            focused = true;
            let _ = unsafe { SetForegroundWindow(GetShellWindow()) };
        }
        let now = Seen {
            right: ours && front.is_none_or(speaks_vietnamese),
            front: front.is_some(),
            recent_input: had_recent_input(),
        };
        match step(watch, tick, now, late) {
            Step::Stay => {}
            // Mới chỉ cửa sổ đang ở trước đổi: đợi nhịp sau xem cả phiên có đổi không.
            Step::Leave if ours => {}
            Step::Leave => {
                diagnose(format_args!("đăng nhập: nhịp {tick}, người dùng đã đổi"));
                break;
            }
            Step::Restore => {
                if tick > watch.settled {
                    let waiting = late.at.is_some_and(|at| tick - at <= TAKES_EFFECT);
                    if !waiting {
                        late.at = Some(tick);
                        late.count += u32::from(now.front);
                    }
                }
                if profiles.is_none() {
                    profiles = open_profiles();
                }
                let done = profiles.as_ref().map(|p| switch(p, true));
                diagnose(format_args!("đăng nhập: nhịp {tick}, chọn: {done:?}"));
            }
        }
        if front.is_none() {
            wait_for_front();
        } else {
            wait(TICK);
        }
        tick += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WRONG: Seen = Seen {
        right: false,
        front: true,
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
    const NONE: Late = Late { count: 0, at: None };

    fn late(count: u32) -> Late {
        Late { count, at: Some(0) }
    }

    #[test]
    fn corrects_windows_but_not_forever() {
        for w in [SIGN_IN, UNLOCK] {
            // Mấy giây đầu bị Windows đổi thì luôn đổi lại; đang đúng thì để yên.
            for tick in 0..=w.settled {
                assert_eq!(step(w, tick, WRONG, NONE), Step::Restore);
                assert_eq!(step(w, tick, TYPING, NONE), Step::Restore);
            }
            assert_eq!(step(w, 3, RIGHT, NONE), Step::Stay);
            assert_eq!(step(w, 30, RIGHT, NONE), Step::Stay);
            // Sau đó không ai đụng tới máy mà đổi thì cũng là Windows, nhưng không thử mãi.
            assert_eq!(step(w, 30, WRONG, late(1)), Step::Restore);
            assert_eq!(step(w, 30, WRONG, late(MOST_LATE)), Step::Stay);
            // Vừa mở khoá, Phím Mộc đang hiện có thể chưa nối vào ứng dụng.
            assert_eq!(step(w, 0, RIGHT, NONE), Step::Restore);
        }
        assert_eq!(step(SIGN_IN, 8, RIGHT, NONE), Step::Restore);
        let typing = Seen {
            right: true,
            ..TYPING
        };
        assert!((1..240).all(|t| step(SIGN_IN, t, typing, NONE) == Step::Stay));
    }

    #[test]
    fn gives_way_to_the_user() {
        // Bản 0.2.10: đổi sang ENG ngay sau khi mở khoá thì hơn một giây sau bị đổi ngược lại.
        assert!((13..=40).all(|t| step(UNLOCK, t, TYPING, NONE) == Step::Leave));
        // Lúc bật máy, đang gõ mà bị đổi thì giành lại một lần.
        assert_eq!(step(SIGN_IN, 100, TYPING, NONE), Step::Restore);
        assert_eq!(step(SIGN_IN, 100, TYPING, late(1)), Step::Leave);
    }

    /// Nhật ký có thật: Windows đổi sang ENG lúc không cửa sổ nào nhận phím, người dùng vừa bấm chuột. Bản 2.1.0
    /// chọn lại, nhưng 0,3 giây sau bàn phím chưa kịp đổi thì tưởng là người dùng đổi và nhớ luôn ENG.
    #[test]
    fn a_change_while_no_window_has_the_keyboard_is_not_the_user() {
        let hidden = Seen {
            front: false,
            ..TYPING
        };
        assert_eq!(step(SIGN_IN, 182, hidden, late(3)), Step::Restore);
        let just_now = Late {
            count: 0,
            at: Some(182),
        };
        for t in 183..=182 + TAKES_EFFECT {
            assert_eq!(step(SIGN_IN, t, hidden, just_now), Step::Restore);
            assert_eq!(step(UNLOCK, t, TYPING, just_now), Step::Restore);
        }
    }

    #[test]
    fn only_one_watcher_at_a_time() {
        // Khoá riêng: máy đang cài Phím Mộc thì tiến trình canh thật đã giữ khoá kia.
        let name = w!("Local\\PhimMocSignInTest");
        assert!(is_first(name));
        assert!(!is_first(name));
    }

    #[test]
    fn the_session_keyboard_can_be_read_without_changing_it() {
        let first = session_keyboard();
        assert_ne!(first.0, 0);
        assert_eq!(session_keyboard(), first);
        let text = describe();
        assert_eq!(text.lines().count(), 4, "{text}");
        assert!(text.contains(&format!("{:08x}", first.0)), "{text}");
    }

    #[test]
    fn asking_about_the_lock_is_safe_to_repeat() {
        // Chỉ cần hỏi được mà không hỏng bộ nhớ: máy build có thể đang khoá hay không.
        for _ in 0..100 {
            let _ = session();
        }
    }
}
