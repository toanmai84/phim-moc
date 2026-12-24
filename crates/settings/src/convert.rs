//! Cửa sổ chuyển mã văn bản cũ (`phimmoc-settings.exe --convert`, mở từ menu của nút V/E).
//!
//! Mở lên là có sẵn đoạn vừa chép; sửa đoạn nguồn hay đổi bảng mã thì kết quả hiện ngay.
//! Mọi thứ chỉ nằm trong cửa sổ này: không lưu, không gửi đi đâu.

use phimmoc_engine::{Charset, LetterStyle, convert_charset, detect_charset, restyle};
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::UI::Controls::EM_SETLIMITTEXT;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Result, w};

use crate::{Builder, ID_CLOSE, View, focus, item, send, set_text, text_of, warn};

const ID_FROM: i32 = 200;
const ID_TO: i32 = 201;
const ID_SOURCE: i32 = 202;
const ID_RESULT: i32 = 203;
const ID_NOTE: i32 = 204;
const ID_PASTE: i32 = 205;
const ID_COPY: i32 = 206;
const ID_STYLE: i32 = 207;
/// Bộ đếm giờ: đoạn dài thì ngừng gõ một chút mới tính lại, để phím gõ không bị khựng.
const LATER: usize = 1;
const LONG: isize = 20_000;

/// Theo đúng thứ tự trong hộp chọn "Sang"; hộp "Từ" có thêm "Tự nhận" ở đầu.
const CHARSETS: [(Charset, &str); 3] = [
    (Charset::Unicode, "Unicode"),
    (Charset::Tcvn3, "TCVN3 (font .VnTime)"),
    (Charset::Vni, "VNI (font VNI-Times)"),
];

/// Theo đúng thứ tự trong hộp chọn "Kiểu chữ".
const STYLES: [(LetterStyle, &str); 5] = [
    (LetterStyle::Keep, "Giữ nguyên"),
    (LetterStyle::NoMarks, "Bỏ dấu"),
    (LetterStyle::Upper, "CHỮ HOA"),
    (LetterStyle::Lower, "chữ thường"),
    (LetterStyle::Title, "Hoa Đầu Mỗi Từ"),
];

const CF_UNICODETEXT: u32 = 13;

pub(crate) const VIEW: View = View {
    class: w!("PhimMocConvert"),
    title: w!("Chuyển mã văn bản – Phím Mộc"),
    size: (640, 500),
    icon: 1,
    proc: wndproc,
    build,
    ready,
};

fn build(b: &Builder) -> Result<()> {
    let tab = WS_TABSTOP.0;
    let (button, label, edit, combo) = (w!("BUTTON"), w!("STATIC"), w!("EDIT"), w!("COMBOBOX"));
    let pick = CBS_DROPDOWNLIST as u32 | WS_VSCROLL.0 | tab;
    let text = (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32 | WS_VSCROLL.0 | tab;

    b.add(label, "&Từ:", 0, -1, (16, 18, 30, 18))?;
    let from = b.add(combo, "", pick, ID_FROM, (48, 14, 160, 200))?;
    b.add(label, "&Sang:", 0, -1, (220, 18, 38, 18))?;
    let to = b.add(combo, "", pick, ID_TO, (260, 14, 160, 200))?;
    b.add(label, "K&iểu chữ:", 0, -1, (432, 18, 58, 18))?;
    let style = b.add(combo, "", pick, ID_STYLE, (492, 14, 132, 200))?;
    let choices = |list: HWND, names: &[&str]| {
        for &name in names {
            let name = HSTRING::from(name);
            send(list, CB_ADDSTRING, 0, name.as_ptr() as isize);
        }
        send(list, CB_SETCURSEL, 0, 0);
    };
    let charsets = CHARSETS.map(|(_, name)| name);
    choices(from, &["Tự nhận"]);
    choices(from, &charsets);
    choices(to, &charsets);
    choices(style, &STYLES.map(|(_, name)| name));

    b.add(label, "Đoạn &nguồn:", 0, -1, (16, 50, 300, 18))?;
    let source = b.add(edit, "", text, ID_SOURCE, (16, 70, 608, 160))?;
    b.add(label, "&Kết quả:", 0, -1, (16, 240, 300, 18))?;
    let readonly = text | ES_READONLY as u32;
    let result = b.add(edit, "", readonly, ID_RESULT, (16, 260, 608, 160))?;
    for field in [source, result] {
        // 0: dài tối đa có thể (mặc định chỉ dán được khoảng 30 nghìn chữ).
        send(field, EM_SETLIMITTEXT, 0, 0);
    }
    b.add(label, "", 0, ID_NOTE, (16, 428, 608, 18))?;
    b.add(
        button,
        "&Dán đoạn vừa chép",
        tab,
        ID_PASTE,
        (16, 456, 150, 28),
    )?;
    let copy = BS_DEFPUSHBUTTON as u32 | tab;
    b.add(button, "&Chép kết quả", copy, ID_COPY, (174, 456, 120, 28))?;
    b.add(button, "Đó&ng", tab, ID_CLOSE, (534, 456, 90, 28))?;
    Ok(())
}

fn ready(window: HWND) {
    paste(window);
    focus(window, ID_SOURCE);
}

fn picked(window: HWND, id: i32) -> usize {
    usize::try_from(send(item(window, id), CB_GETCURSEL, 0, 0)).unwrap_or(0)
}

/// Đoạn nguồn vừa đổi.
fn edited(window: HWND) {
    let length = send(item(window, ID_SOURCE), WM_GETTEXTLENGTH, 0, 0);
    if length < LONG || unsafe { SetTimer(Some(window), LATER, 300, None) } == 0 {
        refresh(window);
    }
}

/// Tính lại kết quả theo đoạn nguồn và hai hộp chọn.
fn refresh(window: HWND) {
    let _ = unsafe { KillTimer(Some(window), LATER) };
    let source = text_of(item(window, ID_SOURCE));
    let chosen = picked(window, ID_FROM).checked_sub(1);
    let from = chosen
        .and_then(|i| CHARSETS.get(i))
        .map_or_else(|| detect_charset(&source), |c| c.0);
    let to = CHARSETS
        .get(picked(window, ID_TO))
        .map_or(Charset::Unicode, |c| c.0);
    let style = STYLES
        .get(picked(window, ID_STYLE))
        .map_or(LetterStyle::Keep, |s| s.0);
    let result = if style == LetterStyle::Keep {
        convert_charset(&source, from, to)
    } else {
        let unicode = convert_charset(&source, from, Charset::Unicode);
        convert_charset(&restyle(&unicode, style), Charset::Unicode, to)
    };
    set_text(item(window, ID_RESULT), &result);
    let name = CHARSETS.iter().find(|c| c.0 == from).map_or("", |c| c.1);
    let found = if source.trim().is_empty() || chosen.is_some() {
        String::new()
    } else {
        format!("Nhận ra: {name}. ")
    };
    let hint = match to {
        Charset::Unicode => "",
        Charset::Tcvn3 => "Dán xong chọn font .VnTime; đoạn viết hoa thì .VnTimeH.",
        Charset::Vni => "Dán xong chọn font VNI-Times.",
    };
    set_text(item(window, ID_NOTE), &format!("{found}{hint}"));
}

fn paste(window: HWND) {
    if let Some(text) = clipboard(window) {
        set_text(item(window, ID_SOURCE), &windows_lines(&text));
        refresh(window);
    }
}

/// Ô nhập của Windows chỉ xuống dòng với `\r\n`.
fn windows_lines(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\n', "\r\n")
}

fn copy(window: HWND) {
    // Còn chờ tính lại thì tính ngay: không chép kết quả cũ.
    if unsafe { KillTimer(Some(window), LATER) }.is_ok() {
        refresh(window);
    }
    let text = text_of(item(window, ID_RESULT));
    if text.is_empty() {
        return;
    }
    if set_clipboard(window, &text) {
        set_text(
            item(window, ID_NOTE),
            "Đã chép kết quả. Giờ dán vào nơi bạn cần.",
        );
    } else {
        warn(window, "Ứng dụng khác đang giữ khay nhớ tạm. Hãy thử lại.");
    }
}

/// Mở khay nhớ tạm, chạy `work`, rồi đóng. Ứng dụng khác có thể đang giữ nó một thoáng.
fn with_clipboard<T>(window: HWND, work: impl FnOnce() -> Option<T>) -> Option<T> {
    for _ in 0..10 {
        if unsafe { OpenClipboard(Some(window)) }.is_ok() {
            let result = work();
            let _ = unsafe { CloseClipboard() };
            return result;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    None
}

/// Chữ trong khay nhớ tạm; không có chữ thì `None`.
fn clipboard(window: HWND) -> Option<String> {
    with_clipboard(window, || unsafe {
        let memory = HGLOBAL(GetClipboardData(CF_UNICODETEXT).ok()?.0);
        let start = GlobalLock(memory).cast::<u16>();
        if start.is_null() {
            return None;
        }
        // SAFETY: vùng nhớ dài đúng `GlobalSize` byte; ứng dụng chép có thể quên ký tự kết thúc.
        let all = std::slice::from_raw_parts(start, GlobalSize(memory) / 2);
        let text = all.split(|&c| c == 0).next().map(String::from_utf16_lossy);
        let _ = GlobalUnlock(memory);
        text
    })
}

pub(crate) fn set_clipboard(window: HWND, text: &str) -> bool {
    let data: Vec<u16> = text.encode_utf16().chain([0]).collect();
    with_clipboard(window, || unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, data.len() * 2).ok()?;
        let start = GlobalLock(memory).cast::<u16>();
        if start.is_null() {
            let _ = GlobalFree(Some(memory));
            return None;
        }
        // SAFETY: vừa cấp đúng `data.len()` đơn vị UTF-16.
        std::ptr::copy_nonoverlapping(data.as_ptr(), start, data.len());
        let _ = GlobalUnlock(memory);
        // Nhận xong thì vùng nhớ thuộc về Windows; không nhận thì tự giải phóng.
        let given = EmptyClipboard()
            .and_then(|()| SetClipboardData(CF_UNICODETEXT, Some(HANDLE(memory.0))));
        if given.is_err() {
            let _ = GlobalFree(Some(memory));
        }
        given.ok()
    })
    .is_some()
}

extern "system" fn wndproc(window: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == WM_COMMAND {
        match ((w.0 & 0xffff) as i32, (w.0 >> 16) as u32) {
            (ID_SOURCE, EN_CHANGE) => edited(window),
            (ID_FROM | ID_TO | ID_STYLE, CBN_SELCHANGE) => refresh(window),
            (ID_PASTE, BN_CLICKED) => paste(window),
            (ID_COPY, BN_CLICKED) => copy(window),
            (ID_CLOSE, BN_CLICKED) => {
                let _ = unsafe { DestroyWindow(window) };
            }
            _ => {}
        }
        return LRESULT(0);
    }
    if msg == WM_TIMER && w.0 == LATER {
        refresh(window);
        return LRESULT(0);
    }
    crate::common_proc(window, msg, w, l)
}

#[cfg(test)]
mod tests {
    use super::windows_lines;

    #[test]
    fn every_kind_of_line_break_becomes_crlf() {
        assert_eq!(windows_lines("a\nb\r\nc\rd"), "a\r\nb\r\nc\r\nd");
    }
}
