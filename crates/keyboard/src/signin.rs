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
use windows::Win32::System::RemoteDesktop::{
    WTS_CURRENT_SESSION, WTSFreeMemory, WTSINFOEXW, WTSQuerySessionInformationW, WTSSessionInfoEx,
};
use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout;
use windows::Win32::UI::TextServices::{
    CLSID_TF_InputProcessorProfiles, ITfInputProcessorProfileMgr,
    TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE, TF_IPPMF_FORSESSION, TF_PROFILETYPE_INPUTPROCESSOR,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetForegroundWindow, GetWindowThreadProcessId, MSG, PM_REMOVE, PeekMessageW,
};
use windows::core::PWSTR;

use phimmoc_tsf::{CLSID_PHIMMOC, LANGID_VIETNAMESE, PROFILE_PHIMMOC, diagnose};

use crate::{Problem, find_problems, is_vietnamese, startup_layout};

/// Tham số để tác vụ đăng nhập của Windows gọi [`choose_at_sign_in`].
pub const SIGN_IN_ARG: &str = "--sign-in";

const TICK: Duration = Duration::from_millis(250);
/// Máy khoá lâu (để qua đêm) thì hỏi thưa đi cho đỡ tốn điện.
const SLOW_TICK: Duration = Duration::from_secs(1);
const LONG_LOCK: Duration = Duration::from_secs(300);
/// Windows chỉ đổi bàn phím quanh lúc mở khoá; sau 3 giây mà thấy bàn phím khác thì là người dùng
/// chọn, không giành lại.
const LAST_CORRECTION: u32 = 12;
/// `ctfmon` (chạy sau vài giây) mới là nơi nối bộ gõ vào ứng dụng: chọn lại một lần cho chắc.
const LAST: u32 = 24;

/// Có chọn Phím Mộc ở nhịp thứ `tick` sau khi mở khoá không.
fn should_choose(tick: u32, vietnamese: bool) -> bool {
    match tick {
        0 => true,
        1..=LAST_CORRECTION => !vietnamese,
        LAST => vietnamese,
        _ => false,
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

/// Ứng dụng đang ở trước dùng bàn phím tiếng Việt.
fn foreground_is_vietnamese() -> bool {
    let layout = unsafe {
        let thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
        GetKeyboardLayout(thread)
    };
    layout.0 as usize as u16 == LANGID_VIETNAMESE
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
    if !is_wanted() {
        return;
    }
    let started = Instant::now();
    if unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_err() {
        return;
    }
    let mut profiles: Option<ITfInputProcessorProfileMgr> = None;
    let mut tick = 0;
    diagnose(format_args!("đăng nhập: bắt đầu, khoá={}", is_locked()));
    while tick <= LAST {
        if is_locked() {
            tick = 0;
            let long = started.elapsed() > LONG_LOCK;
            std::thread::sleep(if long { SLOW_TICK } else { TICK });
            continue;
        }
        let vietnamese = foreground_is_vietnamese();
        if should_choose(tick, vietnamese) {
            if profiles.is_none() {
                profiles = unsafe {
                    CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)
                }
                .ok();
            }
            let result = profiles.as_ref().map(choose);
            diagnose(format_args!(
                "đăng nhập: nhịp {tick}, đang tiếng Việt={vietnamese}, chọn: {result:?}"
            ));
        }
        wait(TICK);
        tick += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corrects_windows_but_not_the_user() {
        // Vừa mở khoá: chọn ngay, dù đang hiện VIE (có thể chưa nối bộ gõ).
        assert!(should_choose(0, true) && should_choose(0, false));
        // Windows đổi sang ENG trong 3 giây đầu thì đổi lại; đang đúng thì để yên.
        assert!(should_choose(3, false) && !should_choose(3, true));
        // Sau đó mà là ENG thì do người dùng chọn.
        assert!((LAST_CORRECTION + 1..=LAST).all(|t| !should_choose(t, false)));
        assert!(should_choose(LAST, true));
    }

    #[test]
    fn asking_about_the_lock_is_safe_to_repeat() {
        // Chỉ cần hỏi được mà không hỏng bộ nhớ: máy build có thể đang khoá hay không.
        for _ in 0..100 {
            let _ = is_locked();
        }
    }
}
