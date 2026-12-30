//! Ứng dụng Qt, GTK cất phím nhận được vào hàng đợi riêng, tới lúc rảnh mới xử lý, còn chữ bộ gõ ghi thì vào ô
//! ngay. Ứng dụng đang khựng thì từ mới vượt lên trước dấu cách, Enter hay mũi tên bấm trước nó: "đỗ, thể" thành
//! "đỗ,thể ".
//!
//! Không hỏi được ứng dụng đã xử lý xong chưa. Nhưng Windows chỉ đưa nhịp hẹn giờ cho một luồng khi nó không còn
//! thông điệp nào khác, và Qt cũng chờ đúng loại nhịp ấy để xử lý phím. Nên sau mỗi phím thả cho ứng dụng ta đếm
//! vài nhịp: đủ nhịp rồi thì phím đã tới ô nhập.

use std::cell::Cell;

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

use crate::guard;
use crate::service::{focused_class, is_gtk_class};

/// Khoảng cách ngắn nhất Windows cho giữa hai nhịp.
const BEAT_MS: u32 = 10;
/// Nhịp của Qt được đặt trước nhịp đầu của ta, nhưng tới cùng lúc thì Windows đưa cái nào trước cũng được.
const BEATS: u32 = 3;

thread_local! {
    /// Nhịp đang chạy, và còn phải đếm bao nhiêu.
    static PENDING: Cell<(usize, u32)> = const { Cell::new((0, 0)) };
}

/// Vừa thả một phím cho ứng dụng xử lý.
pub(crate) fn passed() {
    let class = focused_class();
    if !is_qt_class(&class) && !is_gtk_class(&class) {
        return;
    }
    stop();
    let timer = unsafe { SetTimer(None, 0, BEAT_MS, Some(beat)) };
    PENDING.set((timer, BEATS));
}

/// Còn phím ứng dụng có thể chưa xử lý.
pub(crate) fn is_pending() -> bool {
    PENDING.get().0 != 0
}

pub(crate) fn stop() {
    let (timer, _) = PENDING.take();
    if timer != 0 {
        let _ = unsafe { KillTimer(None, timer) };
    }
}

unsafe extern "system" fn beat(_hwnd: HWND, _msg: u32, id: usize, _time: u32) {
    let _ = guard(|| {
        let (timer, left) = PENDING.get();
        if timer != id {
            let _ = unsafe { KillTimer(None, id) };
        } else if left > 1 {
            PENDING.set((timer, left - 1));
        } else {
            stop();
        }
        Ok(())
    });
}

/// Cửa sổ của Qt 5, Qt 6: "Qt5QWindowIcon", "Qt683QWindowOwnDCIcon"…
fn is_qt_class(class: &str) -> bool {
    class.strip_prefix("Qt").is_some_and(|rest| {
        rest.starts_with(|c: char| c.is_ascii_digit()) && rest.contains("QWindow")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_qt_windows_look_like_qt() {
        for class in [
            "Qt5QWindowIcon",
            "Qt51517QWindowIcon",
            "Qt683QWindowOwnDCIcon",
        ] {
            assert!(is_qt_class(class), "{class}");
        }
        for class in [
            "",
            "Qt",
            "QtQWindow",
            "Edit",
            "gdkWindowToplevel",
            "Qt5Clipboard",
        ] {
            assert!(!is_qt_class(class), "{class}");
        }
    }
}
