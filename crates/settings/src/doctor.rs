//! Nút "Kiểm tra bộ gõ…": tìm những chỗ cài đặt của Windows làm Phím Mộc không gõ được, hỏi rồi
//! mới sửa.

use phimmoc_keyboard::{Problem, find_problems};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    IDC_WAIT, IDYES, LoadCursorW, MB_ICONINFORMATION, MB_ICONWARNING, MB_YESNO, MESSAGEBOX_STYLE,
    MessageBoxW, SetCursor,
};
use windows::core::HSTRING;

use crate::TITLE;

const FINE: &str = "Phím Mộc đã sẵn sàng: bộ gõ đã cài, có trong danh sách bàn phím, và phím đổi \
                    V/E không bị Windows giành.\n\nNếu vẫn không gõ được, bấm Win+Space để chọn \
                    Phím Mộc và xem nút trên thanh tác vụ đang là V hay E.";

fn list(problems: &[Problem]) -> String {
    let lines: Vec<String> = problems.iter().map(|p| format!("• {}", p.text())).collect();
    lines.join("\n\n")
}

pub(crate) fn run(window: HWND) {
    let show = |text: &str, style: MESSAGEBOX_STYLE| unsafe {
        MessageBoxW(Some(window), &HSTRING::from(text), TITLE, style)
    };
    let found = find_problems();
    if found.is_empty() {
        show(FINE, MB_ICONINFORMATION);
        return;
    }
    let fixable: Vec<Problem> = found.iter().copied().filter(|p| p.can_fix()).collect();
    if fixable.is_empty() {
        show(&list(&found), MB_ICONWARNING);
        return;
    }
    let question = format!("{}\n\nSửa giúp bạn bây giờ?", list(&found));
    if show(&question, MB_ICONWARNING | MB_YESNO) != IDYES {
        return;
    }
    // Chờ Windows nhận bàn phím có thể mất vài giây.
    unsafe { SetCursor(LoadCursorW(None, IDC_WAIT).ok()) };
    let errors: Vec<String> = fixable.iter().filter_map(|p| p.fix().err()).collect();
    let left = find_problems();
    if left.is_empty() && errors.is_empty() {
        show(
            "Đã sửa xong. Bấm Win+Space hoặc Alt+Shift để chọn Phím Mộc.",
            MB_ICONINFORMATION,
        );
    } else {
        let mut text = String::from("Chưa sửa được hết.\n\n");
        text.push_str(&list(&left));
        for e in errors {
            text.push_str("\n\n");
            text.push_str(&e);
        }
        show(&text, MB_ICONWARNING);
    }
}
