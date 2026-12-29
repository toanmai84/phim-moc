//! Nhập và xuất bảng gõ tắt ra file chữ (`chữ tắt:nội dung`, như file của UniKey).

use std::path::PathBuf;

use phimmoc_config as config;
use phimmoc_engine::{MAX_MACRO_NAME, MAX_MACRO_TEXT, Macros, Refused};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, GetSaveFileNameW, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR,
    OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    IDNO, IDYES, MB_ICONINFORMATION, MB_ICONQUESTION, MB_YESNOCANCEL, MESSAGEBOX_RESULT,
    MESSAGEBOX_STYLE, MessageBoxW,
};
use windows::core::{HSTRING, PWSTR, w};

use crate::{TITLE, load_macros, saved, warn};

/// Bảng đầy nhất cũng chỉ vài trăm KB: file lớn hơn thế này là chọn nhầm.
const MAX_FILE: u64 = 4 << 20;

fn choose_file(window: HWND, save: bool) -> Option<PathBuf> {
    let mut path = vec![0u16; 1024];
    if save {
        for (to, from) in path.iter_mut().zip("go-tat.txt".encode_utf16()) {
            *to = from;
        }
    }
    let mut ask = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: window,
        lpstrFilter: w!("File chữ (*.txt)\0*.txt\0Mọi file\0*.*\0"),
        lpstrFile: PWSTR(path.as_mut_ptr()),
        nMaxFile: path.len() as u32,
        lpstrDefExt: w!("txt"),
        Flags: OFN_HIDEREADONLY
            | OFN_NOCHANGEDIR
            | if save {
                OFN_PATHMUSTEXIST | OFN_OVERWRITEPROMPT
            } else {
                OFN_FILEMUSTEXIST
            },
        ..Default::default()
    };
    let chosen = unsafe {
        if save {
            GetSaveFileNameW(&mut ask)
        } else {
            GetOpenFileNameW(&mut ask)
        }
    };
    if !chosen.as_bool() {
        return None;
    }
    let path = path.split(|&c| c == 0).next()?;
    Some(PathBuf::from(String::from_utf16(path).ok()?))
}

fn say(window: HWND, text: &str, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    unsafe { MessageBoxW(Some(window), &HSTRING::from(text), TITLE, style) }
}

/// File chữ UTF-8 hoặc UTF-16 (Notepad cũ gọi là "Unicode"); không phải thì `None`.
fn decode(bytes: &[u8]) -> Option<String> {
    let text = if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_le_bytes(*b))
            .collect();
        String::from_utf16(&units).ok()?
    } else {
        String::from_utf8(bytes.to_vec()).ok()?
    };
    (!text.contains('\0')).then_some(text)
}

fn read(path: &PathBuf) -> Result<String, String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > MAX_FILE {
        return Err("File quá lớn, không phải bảng gõ tắt.".into());
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    decode(&bytes).ok_or_else(|| "File không phải chữ Unicode (UTF-8).".into())
}

/// Bao nhiêu dòng bị bỏ và vì sao; không bỏ dòng nào thì rỗng.
fn why_refused(refused: &Refused) -> String {
    if refused.total() == 0 {
        return String::new();
    }
    let reasons = [
        (refused.no_colon, "thiếu dấu hai chấm sau chữ tắt".into()),
        (
            refused.name,
            format!(
                "chữ tắt không dùng được: phải viết liền, không quá {MAX_MACRO_NAME} ký tự, không có dấu hai chấm"
            ),
        ),
        (refused.no_text, "chưa có nội dung".into()),
        (
            refused.long_text,
            format!("nội dung quá {MAX_MACRO_TEXT} ký tự"),
        ),
        (
            refused.control_text,
            String::from("nội dung có phím Tab hay ký tự điều khiển"),
        ),
    ];
    let mut text = format!("\n\nBỏ qua {} dòng:", refused.total());
    for (count, reason) in reasons.iter().filter(|r| r.0 > 0) {
        text += &format!("\n• {count} dòng {reason}");
    }
    text + "."
}

pub(crate) fn import(window: HWND) {
    let Some(path) = choose_file(window, false) else {
        return;
    };
    let text = match read(&path) {
        Ok(text) => text,
        Err(e) => return warn(window, &format!("Không đọc được file.\n\n{e}")),
    };
    let (new, refused) = Macros::from_lines(&text);
    if new.is_empty() {
        let text = format!(
            "Không thấy mục gõ tắt nào dùng được trong file. Mỗi dòng cần có dạng chữ tắt:nội dung, ví dụ ko:không.{}",
            why_refused(&refused)
        );
        return warn(window, &text);
    }
    let old = config::macros();
    let clashes = new
        .iter()
        .filter(|(name, text)| old.get(name).is_some_and(|t| t != *text))
        .count();
    let mut replace = false;
    if clashes > 0 {
        let ask = format!(
            "{clashes} chữ tắt đã có sẵn với nội dung khác. Thay bằng nội dung trong file?\n\n\
             Yes: thay. No: giữ nội dung đang có, chỉ thêm mục mới."
        );
        match say(window, &ask, MB_YESNOCANCEL | MB_ICONQUESTION) {
            IDYES => replace = true,
            IDNO => {}
            _ => return,
        }
    }
    let (mut added, mut changed) = (0, 0);
    for (name, text) in new.iter() {
        let count = match old.get(name) {
            None => &mut added,
            Some(t) if t != text && replace => &mut changed,
            Some(_) => continue,
        };
        if !saved(window, config::save_macro(name, text)) {
            break;
        }
        *count += 1;
    }
    load_macros(window);
    let mut report = format!("Đã thêm {added} mục, thay {changed} mục.");
    report += &why_refused(&refused);
    say(window, &report, MB_ICONINFORMATION);
}

pub(crate) fn export(window: HWND) {
    let table = config::macros();
    if table.is_empty() {
        return warn(window, "Bảng gõ tắt đang trống, chưa có gì để xuất.");
    }
    let Some(path) = choose_file(window, true) else {
        return;
    };
    // Có dấu BOM để UniKey và Notepad cũ nhận đúng là UTF-8.
    match std::fs::write(&path, format!("\u{feff}{}", table.to_lines())) {
        Ok(()) => {
            let count = table.iter().count();
            let text = format!("Đã xuất {count} mục ra file:\n{}", path.display());
            say(window, &text, MB_ICONINFORMATION);
        }
        Err(e) => warn(window, &format!("Không ghi được file.\n\n{e}")),
    }
}

#[cfg(test)]
mod tests {
    use phimmoc_engine::{MAX_MACRO_TEXT, Macros};

    use super::{decode, why_refused};

    #[test]
    fn every_refused_line_is_explained() {
        let long = "a".repeat(MAX_MACRO_TEXT + 1);
        let file = format!("ko:không\nmột hai:số\ndài:{long}\ntab:a\tb\nkhông có\nrỗng:\n");
        let (table, refused) = Macros::from_lines(&file);
        assert_eq!((table.iter().count(), refused.total()), (1, 5));
        let text = why_refused(&refused);
        for reason in [
            "viết liền",
            "500 ký tự",
            "Tab",
            "hai chấm sau",
            "chưa có nội dung",
        ] {
            assert!(text.contains(reason), "{reason}: {text}");
        }
        assert_eq!(why_refused(&Macros::from_lines("ko:không").1), "");
    }

    #[test]
    fn reads_utf8_and_utf16_only() {
        assert_eq!(decode("ko:không".as_bytes()).as_deref(), Some("ko:không"));
        let wide: Vec<u8> = "\u{feff}ko:không"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(decode(&wide).as_deref(), Some("ko:không"));
        assert_eq!(decode(&[0x6B, 0x6F, 0x3A, 0xE8, 0x20]), None);
        assert_eq!(decode(b"PK\0\0"), None);
    }
}
