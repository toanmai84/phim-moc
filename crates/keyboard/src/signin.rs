//! Chọn Phím Mộc ngay khi vừa đăng nhập.
//!
//! Windows tự đăng nhập sẵn rồi khoá màn hình. Các ứng dụng chạy trong lúc khoá nhận đúng bàn
//! phím đầu danh sách, nhưng người dùng vừa mở khoá thì cả phiên bị đổi sang bàn phím kia: chỗ
//! đang hiện "VIE" thành "ENG". Danh sách nạp (`Preload`) không ngăn được việc đó, nên phải có
//! chương trình chờ tới lúc mở khoá rồi chọn lại. Làm xong thì thoát, không chạy ngầm.

use std::time::{Duration, Instant};

use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::System::RemoteDesktop::{
    WTS_CURRENT_SESSION, WTSFreeMemory, WTSINFOEXW, WTSQuerySessionInformationW, WTSSessionInfoEx,
};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, GetLastInputInfo, LASTINPUTINFO,
};
use windows::Win32::UI::TextServices::{
    CLSID_TF_InputProcessorProfiles, ITfInputProcessorProfileMgr,
    TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE, TF_IPPMF_FORSESSION, TF_PROFILETYPE_INPUTPROCESSOR,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetForegroundWindow, GetShellWindow, GetWindowThreadProcessId, IsGUIThread,
    MSG, PM_REMOVE, PeekMessageW, SetForegroundWindow,
};
use windows::core::PWSTR;

use phimmoc_tsf::{CLSID_PHIMMOC, LANGID_VIETNAMESE, PROFILE_PHIMMOC, diagnose};

use phimmoc_config::registry::{get_string, set_string};

use crate::{Problem, SETTINGS, find_problems, is_vietnamese, startup_layout};

/// Tham số để tác vụ đăng nhập của Windows gọi [`choose_at_sign_in`].
pub const SIGN_IN_ARG: &str = "--sign-in";

/// Nhật ký của lần đăng nhập gần nhất, để biết vì sao Phím Mộc không được chọn. Chỉ có giờ và mã bàn
/// phím, không có chữ người dùng gõ.
pub(crate) const LOG: &str = "LastSignIn";
const LOG_LINES: usize = 60;

const TICK: Duration = Duration::from_millis(250);
/// Máy khoá lâu (để qua đêm) thì hỏi thưa đi cho đỡ tốn điện.
const SLOW_TICK: Duration = Duration::from_secs(1);
const LONG_LOCK: Duration = Duration::from_secs(300);
/// Tới nhịp này (5 giây sau khi mở khoá) mà thấy bàn phím khác thì chắc chắn là do Windows.
const SETTLED: u32 = 20;
/// Canh tới hết 60 giây: các chương trình tự chạy còn mở dồn dập trong lúc này.
const LAST: u32 = 240;
/// Cửa sổ chạy quyền quản trị không nhận lệnh đổi bàn phím từ đây: thử vài lần rồi thôi.
const MOST_LATE: u32 = 8;
/// Vừa bấm phím hay chuột trong khoảng này thì có thể chính người dùng đổi bàn phím.
const RECENT_INPUT: Duration = Duration::from_millis(1500);

/// Có chọn Phím Mộc ở nhịp thứ `tick` sau khi mở khoá không. `late`: số lần đã sửa sau [`SETTLED`].
fn should_choose(tick: u32, vietnamese: bool, late: u32, recent_input: bool) -> bool {
    match (tick, vietnamese) {
        (0, _) => true,
        // `ctfmon` có thể mới chạy xong: chọn lại cho nó nối bộ gõ vào ứng dụng.
        (8 | SETTLED, true) => true,
        (_, true) => false,
        (..=SETTLED, false) => true,
        // Giành lại một lần; sau đó mà người dùng vẫn đổi thì theo ý họ.
        _ => late == 0 || (late < MOST_LATE && !recent_input),
    }
}

/// Màn hình đang khoá. Không hỏi được thì coi như đang mở.
fn is_locked() -> bool {
    /// `WTS_SESSIONSTATE_LOCK` theo tài liệu của Microsoft.
    const LOCKED: i32 = 0;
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
            return false;
        }
        let locked = size as usize >= size_of::<WTSINFOEXW>() && {
            // SAFETY: Windows trả về một WTSINFOEXW, đã kiểm tra đủ cỡ; đọc không cần căn lề.
            let info = data.0.cast::<WTSINFOEXW>().read_unaligned();
            info.Level == 1 && info.Data.WTSInfoExLevel1.SessionFlags == LOCKED
        };
        WTSFreeMemory(data.0.cast());
        locked
    }
}

/// Ngôn ngữ bàn phím của một luồng (0: luồng đang chạy).
fn language_of(thread: u32) -> u16 {
    unsafe { GetKeyboardLayout(thread) }.0 as usize as u16
}

/// Bàn phím mà chương trình mở ra lúc này sẽ nhận: đúng bằng của một luồng mới. Không hỏi luồng của
/// mình được, vì nó giữ bàn phím mình vừa chọn dù cả phiên đã bị đổi.
fn session_language() -> u16 {
    std::thread::spawn(|| {
        // Luồng chỉ được gán bàn phím khi thành luồng có giao diện.
        let _ = unsafe { IsGUIThread(true) };
        language_of(0)
    })
    .join()
    .unwrap_or(0)
}

/// Bàn phím của cửa sổ đang ở trước; vừa mở khoá thì thường chưa có cửa sổ nào.
fn foreground_language() -> Option<u16> {
    let thread = unsafe { GetWindowThreadProcessId(GetForegroundWindow(), None) };
    (thread != 0).then(|| language_of(thread))
}

fn has_recent_input() -> bool {
    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    let now = unsafe { GetTickCount() };
    unsafe { GetLastInputInfo(&mut info) }.as_bool()
        && u128::from(now.wrapping_sub(info.dwTime)) < RECENT_INPUT.as_millis()
}

struct Log {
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
        let _ = set_string(HKEY_CURRENT_USER, SETTINGS, LOG, &self.lines.join("; "));
    }
}

/// Nhật ký của lần đăng nhập gần nhất, nếu có.
pub fn last_sign_in() -> Option<String> {
    get_string(HKEY_CURRENT_USER, SETTINGS, LOG)
}

/// Chờ mà vẫn nhận tin nhắn: TSF báo đổi bàn phím cho các ứng dụng qua cửa sổ của luồng này.
fn wait(time: Duration) {
    let start = Instant::now();
    let mut msg = MSG::default();
    while start.elapsed() < time {
        while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe { DispatchMessageW(&msg) };
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn choose(profiles: &ITfInputProcessorProfileMgr) -> windows::core::Result<()> {
    unsafe {
        profiles.ActivateProfile(
            TF_PROFILETYPE_INPUTPROCESSOR,
            LANGID_VIETNAMESE,
            &CLSID_PHIMMOC,
            &PROFILE_PHIMMOC,
            Default::default(),
            TF_IPPMF_FORSESSION | TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE,
        )
    }
}

/// Người dùng muốn bắt đầu bằng Phím Mộc: Tiếng Việt đứng đầu, và Phím Mộc là bàn phím của nó.
fn is_wanted() -> bool {
    let elsewhere = [
        Problem::NotInstalled,
        Problem::NotListed,
        Problem::NotDefault,
    ];
    startup_layout().as_deref().is_some_and(is_vietnamese)
        && !find_problems().iter().any(|p| elsewhere.contains(p))
}

/// Chờ mở khoá rồi chọn Phím Mộc cho cả phiên. Không làm gì nếu người dùng để bàn phím khác đứng
/// đầu. Phải là tiến trình riêng (dùng COM của luồng này tới khi thoát).
pub fn choose_at_sign_in() {
    let mut log = Log {
        started: Instant::now(),
        lines: Vec::new(),
    };
    let wanted = is_wanted();
    let mut locked = is_locked();
    log.add(format_args!("bắt đầu, cần={wanted}, khoá={locked}"));
    if !wanted {
        return;
    }
    if unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_err() {
        return;
    }
    let mut profiles: Option<ITfInputProcessorProfileMgr> = None;
    let (mut tick, mut late, mut focused, mut seen) = (0, 0, false, None);
    while tick <= LAST {
        let now_locked = is_locked();
        if now_locked != locked {
            locked = now_locked;
            log.add(format_args!("khoá={locked}"));
        }
        if locked {
            (tick, late, focused) = (0, 0, false);
            let long = log.started.elapsed() > LONG_LOCK;
            std::thread::sleep(if long { SLOW_TICK } else { TICK });
            continue;
        }
        let (session, front) = (session_language(), foreground_language());
        if seen != Some((session, front)) {
            seen = Some((session, front));
            log.add(format_args!("phiên={session:04x}, trước={front:04x?}"));
        }
        // Chưa cửa sổ nào nhận phím thì Windows hiện VIE mà không có biểu tượng Phím Mộc: đưa màn
        // hình nền ra trước, như khi người dùng bấm vào nó.
        if front.is_none() && !focused && tick >= 4 {
            focused = true;
            let done = unsafe { SetForegroundWindow(GetShellWindow()) }.as_bool();
            log.add(format_args!("đưa màn hình nền ra trước: {done}"));
        }
        let vietnamese =
            session == LANGID_VIETNAMESE && front.is_none_or(|l| l == LANGID_VIETNAMESE);
        if should_choose(tick, vietnamese, late, has_recent_input()) {
            late += u32::from(tick > SETTLED);
            if profiles.is_none() {
                profiles = unsafe {
                    CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)
                }
                .ok();
            }
            let result = match profiles.as_ref().map(choose) {
                Some(Ok(())) => "được".to_owned(),
                Some(Err(e)) => format!("lỗi {:08x}", e.code().0),
                None => "không có TSF".to_owned(),
            };
            log.add(format_args!("nhịp {tick} chọn: {result}"));
        }
        wait(TICK);
        tick += 1;
    }
    log.add(format_args!("xong"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corrects_windows_but_not_the_user() {
        // Vừa mở khoá: chọn ngay, dù đang hiện VIE (có thể chưa nối bộ gõ).
        assert!(should_choose(0, true, 0, false) && should_choose(0, false, 0, true));
        // Mấy giây đầu bị đổi sang ENG thì luôn đổi lại; đang đúng thì để yên.
        assert!((1..=SETTLED).all(|t| should_choose(t, false, 0, true)));
        assert!(!should_choose(3, true, 0, false) && !should_choose(100, true, 0, false));
        // Sau đó giành lại một lần, rồi chỉ khi không ai đụng tới máy.
        assert!(should_choose(100, false, 0, true));
        assert!(!should_choose(100, false, 1, true) && should_choose(100, false, 1, false));
        assert!(!should_choose(100, false, MOST_LATE, false));
    }

    #[test]
    fn a_new_thread_tells_the_session_language() {
        assert_ne!(session_language(), 0);
    }

    #[test]
    fn asking_about_the_lock_is_safe_to_repeat() {
        // Chỉ cần hỏi được mà không hỏng bộ nhớ: máy build có thể đang khoá hay không.
        for _ in 0..100 {
            let _ = is_locked();
        }
    }
}
