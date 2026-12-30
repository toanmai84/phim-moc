//! Chữa câu ở ô nhập kiểu cũ: TSF không đọc được chữ trong đó, nhưng chính ô nhập thì trả lời được.
//!
//! - Ô "Edit" của Windows và họ hàng (WinForms, Delphi, RichEdit cũ).
//! - Scintilla: Notepad++ và nhiều trình soạn thảo khác.

use std::ffi::c_void;

use phimmoc_engine::Extent;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    ES_MULTILINE, ES_READONLY, GWL_STYLE, GetWindowLongW, IsWindowUnicode, SendMessageW, WM_CHAR,
    WM_GETTEXTLENGTH,
};

use crate::coding;
use crate::rescue::{is_break, tail};
use crate::service::{Shared, focused_class};

const SCI_SETTARGETSTART: u32 = 2190;
const SCI_GETTARGETSTART: u32 = 2191;
const SCI_SETTARGETEND: u32 = 2192;
const SCI_GETTARGETEND: u32 = 2193;

/// Đọc nhiều nhất chừng này trước con trỏ (đơn vị UTF-16 ở ô Edit, byte ở Scintilla).
const READ: usize = 1000;

/// Chữa xong thì nên để chế độ tiếng Việt hay không; `None` nếu không có gì để chữa.
pub(crate) fn rescue(state: &Shared) -> Option<bool> {
    let window = unsafe { GetFocus() };
    // Ô kiểu cũ (ANSI) không chứa được chữ Việt.
    if window.is_invalid() || !unsafe { IsWindowUnicode(window) }.as_bool() {
        return None;
    }
    let field = Field::of(window, &focused_class())?;
    let rescue = state.borrow_mut().rescue(&field.text, field.extent)?;
    field.replace(tail(&field.text, rescue.delete), &rescue.insert);
    state.borrow_mut().rescued(&rescue);
    Some(rescue.vietnamese)
}

/// Lấy `text` ra khỏi ô đang nhận phím, nếu cả ô chỉ có đúng chừng ấy và con trỏ đứng ở cuối.
pub(crate) fn take_back(text: &str) -> bool {
    let window = unsafe { GetFocus() };
    let Some(field) = Field::of(window, &focused_class()) else {
        return false;
    };
    let whole = matches!(field.kind, Kind::Edit)
        && field.text == text
        && field.end == text.len()
        && ask(window, WM_GETTEXTLENGTH, 0) == field.end;
    if whole {
        field.replace(text, "");
    }
    whole
}

/// Chữ từ đầu dòng tới con trỏ, trong ô nhập nhiều dòng. Ô một dòng thường là để nhập tên, đường dẫn: `None`.
pub(crate) fn before_caret() -> Option<String> {
    let field = lines()?;
    (field.extent == Extent::Line).then_some(field.text)
}

/// Gõ `c` vào ô nhập nhiều dòng, y như người dùng vừa gõ nó.
pub(crate) fn type_char(c: char) -> bool {
    let Some(field) = lines() else {
        return false;
    };
    let once = LPARAM(1);
    unsafe { SendMessageW(field.window, WM_CHAR, Some(WPARAM(c as usize)), Some(once)) };
    true
}

/// Thay `old` ngay trước con trỏ bằng `new`, trong ô nhập nhiều dòng.
pub(crate) fn replace_last(old: &str, new: &str) -> bool {
    let field = lines().filter(|f| f.text.ends_with(old) && !matches!(f.extent, Extent::Selection));
    field.inspect(|f| f.replace(old, new)).is_some()
}

/// Ô nhập nhiều dòng đang nhận phím.
fn lines() -> Option<Field> {
    let window = unsafe { GetFocus() };
    let many = unsafe { GetWindowLongW(window, GWL_STYLE) } & ES_MULTILINE != 0;
    let field = Field::of(window, &focused_class()).filter(|_| many)?;
    matches!(field.kind, Kind::Edit).then_some(field)
}

#[derive(Clone, Copy)]
enum Kind {
    Edit,
    Scintilla,
}

/// Chữ trước con trỏ (hoặc chữ đang bôi đen) trên một dòng, kết thúc ở vị trí `end`.
struct Field {
    window: HWND,
    kind: Kind,
    text: String,
    extent: Extent,
    end: usize,
}

fn send(window: HWND, message: u32, wparam: usize, lparam: *const c_void) -> isize {
    let lparam = LPARAM(lparam as isize);
    unsafe { SendMessageW(window, message, Some(WPARAM(wparam)), Some(lparam)) }.0
}

fn ask(window: HWND, message: u32, wparam: usize) -> usize {
    usize::try_from(send(window, message, wparam, std::ptr::null())).unwrap_or(0)
}

impl Field {
    fn of(window: HWND, class: &str) -> Option<Self> {
        let class = class.to_ascii_lowercase();
        if class == "scintilla" {
            Self::scintilla(window)
        } else if class.contains("edit") || class.contains("memo") {
            Self::edit(window)
        } else {
            None
        }
    }

    fn edit(window: HWND) -> Option<Self> {
        const EM_GETSEL: u32 = 0xB0;
        const EM_GETPASSWORDCHAR: u32 = 0xD2;
        let style = unsafe { GetWindowLongW(window, GWL_STYLE) };
        if style & ES_READONLY != 0 || ask(window, EM_GETPASSWORDCHAR, 0) != 0 {
            return None;
        }
        let (mut start, mut end) = (0u32, 0u32);
        let from = &raw mut start as usize;
        send(window, EM_GETSEL, from, (&raw mut end).cast());
        let (start, end) = (start as usize, end as usize);
        let (mut text, cut) = edit_line(window, end);
        let mut extent = if cut { Extent::Cut } else { Extent::Line };
        if start != end {
            // Vùng bôi đen phải nằm gọn trong phần vừa đọc của một dòng.
            let skipped = text.len().checked_sub(end - start)?;
            text = text.split_off(skipped);
            extent = Extent::Selection;
        }
        Self::new(window, Kind::Edit, coding::read(&text), extent, end)
    }

    fn scintilla(window: HWND) -> Option<Self> {
        const SCI_GETSELECTIONSTART: u32 = 2143;
        const SCI_GETSELECTIONEND: u32 = 2145;
        const SCI_GETSELECTIONS: u32 = 2570;
        const SCI_GETCODEPAGE: u32 = 2137;
        const SCI_GETREADONLY: u32 = 2140;
        const SCI_LINEFROMPOSITION: u32 = 2166;
        const SCI_POSITIONFROMLINE: u32 = 2167;
        const UTF8: usize = 65001;
        if ask(window, SCI_GETCODEPAGE, 0) != UTF8
            || ask(window, SCI_GETREADONLY, 0) != 0
            || ask(window, SCI_GETSELECTIONS, 0) > 1
        {
            return None;
        }
        let selected = ask(window, SCI_GETSELECTIONSTART, 0);
        let end = ask(window, SCI_GETSELECTIONEND, 0);
        let line = ask(window, SCI_LINEFROMPOSITION, end);
        let line = ask(window, SCI_POSITIONFROMLINE, line);
        let start = if selected == end { line } else { selected };
        let from = start.max(end.saturating_sub(READ));
        if start < line || end < start || selected != end && from != start {
            return None;
        }
        // Không dùng SCI_GETTEXTRANGE: vị trí trong struct của nó là 32 hay 64 bit thì tuỳ bản Scintilla, đoán
        // sai là ứng dụng sập (Notepad++ 8.9.9 dùng 64 bit).
        const SCI_GETTARGETTEXT: u32 = 2687;
        ask(window, SCI_SETTARGETSTART, from);
        ask(window, SCI_SETTARGETEND, end);
        if ask(window, SCI_GETTARGETSTART, 0) != from || ask(window, SCI_GETTARGETEND, 0) != end {
            return None;
        }
        // Chừa một số 0 ở cuối; bản Scintilla cũ không biết tin này thì trả về 0.
        let mut bytes = vec![0u8; end - from + 1];
        let read = send(window, SCI_GETTARGETTEXT, 0, bytes.as_mut_ptr().cast());
        if usize::try_from(read) != Ok(end - from) {
            return None;
        }
        bytes.pop();
        // Bỏ cả chữ đầu tiên nếu nó bị cắt giữa chừng.
        let whole = bytes.iter().position(|b| b & 0xC0 != 0x80).unwrap_or(0);
        let text = String::from_utf8(bytes.split_off(whole)).ok()?;
        let extent = match (selected != end, from > start) {
            (true, _) => Extent::Selection,
            (_, true) => Extent::Cut,
            _ => Extent::Line,
        };
        Self::new(window, Kind::Scintilla, text, extent, end)
    }

    fn new(window: HWND, kind: Kind, text: String, extent: Extent, end: usize) -> Option<Self> {
        (!text.contains(is_break)).then_some(Self {
            window,
            kind,
            text,
            extent,
            end,
        })
    }

    /// Thay đoạn cuối `old` bằng `new`, hoàn tác được bằng Ctrl+Z, con trỏ đứng ngay sau.
    fn replace(&self, old: &str, new: &str) {
        let window = self.window;
        match self.kind {
            Kind::Edit => {
                const EM_SETSEL: u32 = 0xB1;
                const EM_REPLACESEL: u32 = 0xC2;
                let start = self.end.saturating_sub(coding::units(old));
                let mut new = coding::wide(new);
                new.push(0);
                send(window, EM_SETSEL, start, self.end as *const c_void);
                send(window, EM_REPLACESEL, 1, new.as_ptr().cast());
            }
            Kind::Scintilla => {
                const SCI_REPLACETARGET: u32 = 2194;
                const SCI_SETEMPTYSELECTION: u32 = 2556;
                let new = coding::encode(new);
                let start = self.end.saturating_sub(coding::encode(old).len());
                ask(window, SCI_SETTARGETSTART, start);
                ask(window, SCI_SETTARGETEND, self.end);
                send(window, SCI_REPLACETARGET, new.len(), new.as_ptr().cast());
                ask(window, SCI_SETEMPTYSELECTION, start + new.len());
            }
        }
    }
}

/// Chữ từ đầu dòng thật tới vị trí `end`, và có bị cắt bớt ở đầu không. Dòng dài được ô nhập gập thành nhiều
/// dòng trên màn hình: ghép chúng lại.
fn edit_line(window: HWND, end: usize) -> (Vec<u16>, bool) {
    const EM_LINEINDEX: u32 = 0xBB;
    const EM_LINEFROMCHAR: u32 = 0xC9;
    let mut line = ask(window, EM_LINEFROMCHAR, end);
    let mut start = ask(window, EM_LINEINDEX, line);
    let mut text = read_line(window, line, start);
    text.drain(end.saturating_sub(start).min(text.len())..);
    while line > 0 && text.len() < READ {
        let above = ask(window, EM_LINEINDEX, line - 1);
        let mut part = read_line(window, line - 1, above);
        // Hụt đi vài vị trí là ký tự xuống dòng: dòng trên kết thúc thật ở đó.
        if part.is_empty() || above + part.len() != start {
            return (text, false);
        }
        part.append(&mut text);
        text = part;
        (line, start) = (line - 1, above);
    }
    (text, line > 0)
}

/// Một dòng trên màn hình, không kèm ký tự xuống dòng; `start`: vị trí đầu dòng.
fn read_line(window: HWND, line: usize, start: usize) -> Vec<u16> {
    const EM_LINELENGTH: u32 = 0xC1;
    const EM_GETLINE: u32 = 0xC4;
    let length = ask(window, EM_LINELENGTH, start).min(0xFFF0);
    // Phần tử đầu cho ô nhập biết chỗ chứa dài bao nhiêu.
    let mut buf = vec![0u16; length + 2];
    buf[0] = length as u16 + 1;
    let read = send(window, EM_GETLINE, line, buf.as_mut_ptr().cast());
    let read = usize::try_from(read).unwrap_or(0).min(length);
    buf.into_iter().take(read).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, ES_AUTOVSCROLL, ES_MULTILINE, ES_PASSWORD, WINDOW_STYLE,
        WM_GETTEXT, WS_POPUP,
    };
    use windows::core::{HSTRING, w};

    struct Edit(HWND);

    impl Edit {
        /// Ô rộng `width` điểm ảnh, con trỏ ở vị trí `to`, bôi đen từ `from`.
        fn new(text: &str, style: i32, width: i32, from: usize, to: usize) -> Self {
            let style = WS_POPUP | WINDOW_STYLE((style | ES_AUTOVSCROLL) as u32);
            let window = unsafe {
                CreateWindowExW(
                    Default::default(),
                    w!("Edit"),
                    &HSTRING::from(text),
                    style,
                    0,
                    0,
                    width,
                    200,
                    None,
                    None,
                    None,
                    None,
                )
            };
            let window = window.unwrap_or_else(|e| panic!("không tạo được ô nhập: {e}"));
            send(window, 0xB1, from, to as *const c_void);
            Self(window)
        }

        fn text(&self) -> String {
            let mut buf = [0u16; 4000];
            let n = send(self.0, WM_GETTEXT, buf.len(), buf.as_mut_ptr().cast());
            String::from_utf16_lossy(&buf[..n as usize])
        }
    }

    impl Drop for Edit {
        fn drop(&mut self) {
            let _ = unsafe { DestroyWindow(self.0) };
        }
    }

    fn read(edit: &Edit) -> Option<(String, Extent)> {
        Field::of(edit.0, "WindowsForms10.EDIT.app.0").map(|f| (f.text, f.extent))
    }

    #[test]
    fn a_line_is_read_up_to_the_caret_and_replaced() {
        let edit = Edit::new("một\r\nxin chaof em", ES_MULTILINE, 900, 14, 14);
        assert_eq!(read(&edit), Some(("xin chaof".into(), Extent::Line)));
        if let Some(field) = Field::of(edit.0, "Edit") {
            field.replace("chaof", "chào");
        }
        assert_eq!(edit.text(), "một\r\nxin chào em");
        // Con trỏ đứng ngay sau chữ vừa thay.
        assert_eq!(read(&edit), Some(("xin chào".into(), Extent::Line)));
        // Hoàn tác được.
        const EM_UNDO: u32 = 0xC7;
        send(edit.0, EM_UNDO, 0, std::ptr::null());
        assert_eq!(edit.text(), "một\r\nxin chaof em");
    }

    #[test]
    fn a_wrapped_line_is_put_together_again() {
        let line = "chữ dài ".repeat(20);
        let text = format!("dòng trên\r\n{line}");
        let end = text.encode_utf16().count();
        let edit = Edit::new(&text, ES_MULTILINE, 150, end, end);
        assert_eq!(read(&edit), Some((line, Extent::Line)));
        // Dài quá thì chỉ đọc phần cuối.
        let line = "chữ dài ".repeat(400);
        let end = line.encode_utf16().count();
        let edit = Edit::new(&line, ES_MULTILINE, 150, end, end);
        let (text, extent) = read(&edit).unwrap_or((String::new(), Extent::Line));
        assert_eq!(extent, Extent::Cut);
        assert!(line.ends_with(&text) && text.encode_utf16().count() >= READ);
    }

    #[test]
    fn a_selection_within_one_line_is_read_alone() {
        let edit = Edit::new("một\r\nhai ba", ES_MULTILINE, 900, 5, 8);
        assert_eq!(read(&edit), Some(("hai".into(), Extent::Selection)));
        let edit = Edit::new("một\r\nhai ba", ES_MULTILINE, 900, 1, 8);
        assert_eq!(read(&edit), None);
    }

    #[test]
    fn hidden_and_locked_boxes_are_left_alone() {
        for style in [ES_PASSWORD, ES_READONLY] {
            assert_eq!(read(&Edit::new("chaof", style, 900, 5, 5)), None);
        }
        let edit = Edit::new("chaof", 0, 900, 5, 5);
        assert!(Field::of(edit.0, "Button").is_none());
        assert_eq!(read(&edit), Some(("chaof".into(), Extent::Line)));
    }
}
