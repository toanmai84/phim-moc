//! Chọn Phím Mộc ngay khi vừa đăng nhập, và mỗi lần mở khoá màn hình.
//!
//! Windows tự đăng nhập sẵn rồi khoá màn hình. Các ứng dụng chạy trong lúc khoá nhận đúng bàn
//! phím đầu danh sách, nhưng người dùng vừa mở khoá thì cả phiên bị đổi sang bàn phím kia: chỗ
//! đang hiện "VIE" thành "ENG". Khoá bằng Win+L rồi mở lại cũng vậy. Danh sách nạp (`Preload`)
//! không ngăn được, nên phải có chương trình chọn lại. Làm xong thì thoát, không chạy ngầm.

use std::time::{Duration, Instant};

use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::System::RemoteDesktop::{
    WTS_CURRENT_SESSION, WTSFreeMemory, WTSINFOEXW, WTSQuerySessionInformationW, WTSSessionInfoEx,
};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::CreateMutexW;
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
use windows::core::{PWSTR, w};

use phimmoc_tsf::{CLSID_PHIMMOC, LANGID_VIETNAMESE, PROFILE_PHIMMOC, diagnose};

use phimmoc_config::registry::{get_string, set_string};

use crate::{Problem, SETTINGS, find_problems, is_vietnamese, startup_layout};

/// Tham số để tác vụ đăng nhập của Windows gọi [`choose_at_sign_in`].
pub const SIGN_IN_ARG: &str = "--sign-in";

/// Nhật ký của lần đăng nhập gần nhất, để biết vì sao Phím Mộc không được chọn. Chỉ có giờ và mã bàn
/// phím, không có chữ người dùng gõ.
pub(crate) const LOG: &str = "LastSignIn";
/// Như [`LOG`], cho lần mở khoá gần nhất.
pub(crate) const UNLOCK_LOG: &str = "LastUnlock";
const LOG_LINES: usize = 60;

const TICK: Duration = Duration::from_millis(250);
/// Máy khoá lâu (để qua đêm) thì hỏi thưa đi cho đỡ tốn điện.
const SLOW_TICK: Duration = Duration::from_secs(1);
const LONG_LOCK: Duration = Duration::from_secs(300);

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

/// Có chọn Phím Mộc ở nhịp thứ `tick` sau khi mở khoá không. `late`: số lần đã sửa sau `settled`.
fn should_choose(w: Watch, tick: u32, vietnamese: bool, late: u32, recent_input: bool) -> bool {
    if vietnamese {
        // Lúc bật máy, `ctfmon` có thể mới chạy xong: chọn lại cho nó nối bộ gõ vào ứng dụng, nhưng
        // không chen ngang khi người dùng đang gõ.
        let again = w.insist && (tick == 8 || tick == w.settled) && !recent_input;
        return tick == 0 || again;
    }
    tick <= w.settled || (w.insist && late == 0) || (late < MOST_LATE && !recent_input)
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
fn is_first() -> bool {
    unsafe {
        let made = CreateMutexW(None, false, w!("Local\\PhimMocSignIn"));
        made.is_err() || GetLastError() != ERROR_ALREADY_EXISTS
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
    name: &'static str,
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
            &self.lines.join("; "),
        );
    }
}

/// Nhật ký của lần đăng nhập và lần mở khoá gần nhất, nếu có.
pub fn last_sign_in() -> [Option<String>; 2] {
    [LOG, UNLOCK_LOG].map(|name| get_string(HKEY_CURRENT_USER, SETTINGS, name))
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
    if !is_first() {
        return;
    }
    let Session {
        mut locked,
        just_signed_in,
    } = session();
    let (name, mut watch) = if just_signed_in {
        (LOG, SIGN_IN)
    } else {
        (UNLOCK_LOG, UNLOCK)
    };
    let mut log = Log {
        name,
        started: Instant::now(),
        lines: Vec::new(),
    };
    let wanted = is_wanted();
    log.add(format_args!("bắt đầu, cần={wanted}, khoá={locked}"));
    if !wanted {
        return;
    }
    if unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_err() {
        return;
    }
    let mut profiles: Option<ITfInputProcessorProfileMgr> = None;
    let (mut tick, mut late, mut focused, mut seen) = (0, 0, false, None);
    while tick <= watch.last {
        let now_locked = session().locked;
        if now_locked != locked {
            locked = now_locked;
            log.add(format_args!("khoá={locked}"));
            if locked && tick > 0 {
                // Đã dùng máy rồi mới khoá lại.
                watch = UNLOCK;
            }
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
        if front.is_none() && !focused && tick >= watch.focus_at {
            focused = true;
            let done = unsafe { SetForegroundWindow(GetShellWindow()) }.as_bool();
            log.add(format_args!("đưa màn hình nền ra trước: {done}"));
        }
        let vietnamese =
            session == LANGID_VIETNAMESE && front.is_none_or(|l| l == LANGID_VIETNAMESE);
        if should_choose(watch, tick, vietnamese, late, has_recent_input()) {
            late += u32::from(tick > watch.settled);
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
        for w in [SIGN_IN, UNLOCK] {
            // Vừa mở khoá: chọn ngay, dù đang hiện VIE (có thể chưa nối bộ gõ).
            assert!(should_choose(w, 0, true, 0, false) && should_choose(w, 0, false, 0, true));
            // Mấy giây đầu bị đổi sang ENG thì luôn đổi lại; đang đúng thì để yên.
            assert!((1..=w.settled).all(|t| should_choose(w, t, false, 0, true)));
            assert!(!should_choose(w, 3, true, 0, false) && !should_choose(w, 30, true, 0, false));
            // Sau đó chỉ khi không ai đụng tới máy, và không thử mãi.
            assert!(!should_choose(w, 30, false, 1, true) && should_choose(w, 30, false, 1, false));
            assert!(!should_choose(w, 30, false, MOST_LATE, false));
        }
        // Đang đúng mà người dùng đang gõ thì không đụng tới.
        assert!((1..240).all(|t| !should_choose(SIGN_IN, t, true, 0, true)));
        assert!((1..40).all(|t| !should_choose(UNLOCK, t, true, 0, false)));
        assert!(should_choose(SIGN_IN, 8, true, 0, false));
        // Lúc bật máy thì giành lại thêm một lần.
        assert!(should_choose(SIGN_IN, 100, false, 0, true));
        assert!(!should_choose(UNLOCK, 30, false, 0, true));
    }

    #[test]
    fn only_one_watcher_at_a_time() {
        assert!(is_first());
        assert!(!is_first());
    }

    #[test]
    fn a_new_thread_tells_the_session_language() {
        assert_ne!(session_language(), 0);
    }

    #[test]
    fn asking_about_the_lock_is_safe_to_repeat() {
        // Chỉ cần hỏi được mà không hỏng bộ nhớ: máy build có thể đang khoá hay không.
        for _ in 0..100 {
            let _ = session();
        }
    }
}
