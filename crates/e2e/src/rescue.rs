//! Bấm phím đổi V/E hai lần liền để chữa câu gõ sai chế độ, và phím gỗ V/E hiện cạnh con trỏ.

use super::*;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumThreadWindows, GWL_EXSTYLE, GetWindowLongW, IsWindowVisible, WS_EX_LAYERED,
};

pub(crate) fn mode(host: &Host) -> &'static str {
    let text = indicator(host).and_then(|button| unsafe { button.GetText() });
    match text.map(|text| String::from_utf16_lossy(&text)).as_deref() {
        Ok("E") => "E",
        Ok("V") => "V",
        _ => "?",
    }
}

/// Đặt chữ có sẵn vào ô (như chữ gõ từ trước), con trỏ hoặc vùng bôi đen ở `at`.
pub(crate) fn fill(host: &mut Host, text: &str, at: Option<(usize, usize)>) {
    host.reset();
    // `reset` có thể vừa đổi V/E: một phím khác ở giữa để lần đó không tính vào hai lần liền.
    const VK_F13: u16 = 0x7C;
    host.key_event(VK_F13, false, &[VK_F13]);
    host.key_event(VK_F13, true, &[]);
    let edit = host.edits[host.focus];
    let _ = unsafe { SetWindowTextW(edit, &HSTRING::from(text)) };
    let end = text.replace("\r\n", "\r").encode_utf16().count();
    let (from, to) = at.unwrap_or((end, end));
    let (from, to) = (WPARAM(from), LPARAM(to as isize));
    unsafe { SendMessageW(edit, EM_SETSEL, Some(from), Some(to)) };
    pump();
}

pub(crate) fn twice(host: &mut Host) {
    host.press(Key::Toggle);
    host.press(Key::Toggle);
}

pub(crate) fn run(host: &mut Host, report: &mut Report) {
    use phimmoc_config::{rescue_setting, save};
    host.reset();
    let on = save(rescue_setting(true));
    report.check("chữa câu: bật", &[], "Ok(())", &format!("{on:?}"));
    if !reload_settings(host, report) {
        return;
    }

    // Quên bật V: gõ cả câu ở chế độ E, chữa, rồi gõ tiếp luôn.
    host.reset();
    host.press(Key::Toggle);
    for k in keys_of("hoom nay toi ddi hocj tieengs Vieetj") {
        host.press(k);
    }
    let raw = host.text(0);
    twice(host);
    let got = format!("{} {}", mode(host), host.text(0));
    let right = "hôm nay toi đi học tiếng Việt";
    report.check("chữa câu gõ lúc để E", &[], &format!("V {right}"), &got);
    // Bấm thêm hai lần thì trả lại như cũ, hai lần nữa thì lại chữa.
    twice(host);
    let got = format!("{} {}", mode(host), host.text(0));
    report.check("chữa rồi trả lại", &[], &format!("E {raw}"), &got);
    twice(host);
    for k in keys_of(" nhes, ddepj") {
        host.press(k);
    }
    let want = format!("{right} nhé, đẹp");
    report.check("chữa xong gõ tiếp", &[], &want, &host.text(0));
    host.english = mode(host) == "E";

    // Chữ có sẵn trong ô: (chữ, vùng chọn, sau khi chữa, chế độ sau đó).
    for (text, at, right, after) in [
        // Quên tắt V.
        ("Thí í the bét ", None, "This is the best ", "E"),
        // Một từ tiếng Anh ở cuối câu Việt.
        ("gửi em cái lít", None, "gửi em cái list", "V"),
        // Đã đúng thì chỉ là đổi hai lần.
        ("Anh ở bên em", None, "Anh ở bên em", "V"),
        ("", None, "", "V"),
        // Chỉ dòng đang gõ.
        ("ddi\r\nxin chaof", None, "ddi\r\nxin chào", "V"),
        // Câu Anh sai đứng sau câu Việt đúng: câu Việt để yên.
        (
            "Hôm nay anh đi học. Thí í the bét ",
            None,
            "Hôm nay anh đi học. This is the best ",
            "E",
        ),
        // Con trỏ ở giữa câu: chỉ phần đứng trước.
        ("xin chaof car nhaf", Some((9, 9)), "xin chào car nhaf", "V"),
        // Bôi đen: đúng phần đó.
        ("ddi ddaau ddaays", Some((4, 9)), "ddi đâu ddaays", "V"),
        ("ddi\r\nddaau", Some((0, 9)), "ddi\r\nddaau", "V"),
    ] {
        fill(host, text, at);
        twice(host);
        let got = format!("{} {}", mode(host), host.text(0));
        report.check(
            &format!("chữa {text:?} {at:?}"),
            &[],
            &format!("{after} {right}"),
            &got,
        );
        host.english = mode(host) == "E";
    }

    // Từ tiếng Anh vừa chữa thì nhớ luôn; trả lại thì quên.
    fill(host, "gửi em cái lít", None);
    twice(host);
    for k in keys_of(" roofi, cais list ") {
        host.press(k);
    }
    let want = "gửi em cái list rồi, cái list ";
    report.check("chữa xong thì nhớ từ đó", &[], want, &host.text(0));

    // Chữ dài: chỉ thay phần sai, phần đầu còn nguyên.
    let long = "Đây là câu đã đúng từ trước. ".repeat(12);
    fill(host, &format!("{long}hoom nay ddi hocj"), None);
    twice(host);
    let want = format!("{long}hôm nay đi học");
    report.check("chữa cuối đoạn dài", &[], &want, &host.text(0));

    // Ứng dụng đang giữ văn bản, không cho sửa ngay: rảnh thì chữa, trừ khi đã có phím khác.
    for (text, during, right, after) in [
        ("xin chaof", "", "xin chào", "V"),
        ("Thí í the bét ", "", "This is the best ", "E"),
        ("Anh ở bên em", "", "Anh ở bên em", "V"),
        ("xin chaof", "x", "xin chaofx", "V"),
        ("xin chaof", "⇄", "xin chaof", "E"),
    ] {
        fill(host, text, None);
        let ptr: *mut Host = host;
        // SAFETY: mọi lời gọi ở cùng luồng, lần lượt; `while_busy` chỉ đọc hai trường mà `press` không đụng tới.
        let held = while_busy(unsafe { &*ptr }, || {
            twice(unsafe { &mut *ptr });
            for k in parse_keys(during) {
                unsafe { (*ptr).press(k) };
            }
        });
        let got = format!("{} {} {}", held.is_ok(), mode(host), host.text(0));
        let want = format!("true {after} {right}");
        let name = format!("ứng dụng đang bận: chữa {text:?} rồi {during:?}");
        report.check(&name, &[], &want, &got);
        host.english = mode(host) == "E";
    }
    // Chữa xong lúc bận thì vẫn trả lại được.
    fill(host, "xin chaof", None);
    let ptr: *mut Host = host;
    // SAFETY: như trên.
    let held = while_busy(unsafe { &*ptr }, || twice(unsafe { &mut *ptr }));
    twice(host);
    let got = format!("{} {} {}", held.is_ok(), mode(host), host.text(0));
    let want = "true E xin chaof";
    report.check("chữa lúc bận rồi trả lại", &[], want, &got);
    host.english = mode(host) == "E";

    // Có phím khác ở giữa thì không phải bấm hai lần liền.
    fill(host, "xin chaof ", None);
    host.press(Key::Toggle);
    host.press(Key::Char('a'));
    host.press(Key::Toggle);
    let got = format!("{} {}", mode(host), host.text(0));
    report.check("đổi, gõ, đổi: không chữa", &[], "V xin chaof a", &got);

    // Giữ Ctrl, bấm Shift hai lần cũng là hai lần liền.
    fill(host, "xin chaof", None);
    let (ctrl, shift) = (VK_CONTROL.0, VK_SHIFT.0);
    host.key_event(ctrl, false, &[ctrl]);
    for _ in 0..2 {
        host.key_event(shift, false, &[ctrl, shift]);
        host.key_event(shift, true, &[ctrl]);
    }
    host.key_event(ctrl, true, &[]);
    let got = format!("{} {}", mode(host), host.text(0));
    report.check("giữ Ctrl, bấm Shift hai lần", &[], "V xin chào", &got);

    // Đang gõ dở một từ.
    fill(host, "", None);
    for k in keys_of("guwri lisst") {
        host.press(k);
    }
    twice(host);
    let got = format!("{} {}", mode(host), host.text(0));
    report.check("đang gõ dở rồi bấm hai lần", &[], "V gửi list", &got);
    host.reset();

    // Ô mật khẩu, ô chỉ đọc: không đụng tới chữ của người dùng.
    let edit = host.edits[0];
    fill(host, "xin chaof", None);
    let hidden = unsafe { set_input_scope(edit, IS_PASSWORD) };
    twice(host);
    let got = format!("{} {}", hidden.is_ok(), host.text(0));
    report.check("ô mật khẩu: không chữa", &[], "true xin chaof", &got);
    let _ = unsafe { set_input_scope(edit, IS_DEFAULT) };
    unsafe { SendMessageW(edit, EM_SETREADONLY, Some(WPARAM(1)), None) };
    twice(host);
    report.check("ô chỉ đọc: không chữa", &[], "xin chaof", &host.text(0));
    unsafe { SendMessageW(edit, EM_SETREADONLY, Some(WPARAM(0)), None) };

    // Tắt trong cài đặt.
    let off = save(rescue_setting(false));
    if off.is_ok() && reload_settings(host, report) {
        fill(host, "xin chaof", None);
        twice(host);
        let got = format!("{} {}", mode(host), host.text(0));
        report.check("tắt chữa câu", &[], "V xin chaof", &got);
    }
}

/// Phím gỗ đang hiện: (cửa sổ, vị trí trên màn hình).
pub(crate) fn bubble() -> Option<(HWND, RECT)> {
    unsafe extern "system" fn look(window: HWND, found: LPARAM) -> windows::core::BOOL {
        let mut class = [0u16; 16];
        let n = unsafe { GetClassNameW(window, &mut class) }.max(0) as usize;
        let layered = unsafe { GetWindowLongW(window, GWL_EXSTYLE) } as u32 & WS_EX_LAYERED.0 != 0;
        let shown = unsafe { IsWindowVisible(window) }.as_bool();
        if String::from_utf16_lossy(&class[..n]) == "Static" && layered && shown {
            // SAFETY: `found` trỏ tới biến của hàm gọi, còn sống trong lúc liệt kê.
            unsafe { *(found.0 as *mut HWND) = window };
        }
        true.into()
    }
    let mut found = HWND::default();
    let place = LPARAM(&raw mut found as isize);
    let mut rect = RECT::default();
    unsafe {
        let _ = EnumThreadWindows(GetCurrentThreadId(), Some(look), place);
        GetWindowRect(found, &mut rect).ok()?;
    }
    Some((found, rect))
}

/// Màu mặt phím ở mép trái, ngoài phạm vi chữ V hay E.
fn wood(window: HWND) -> String {
    // Chụp màn hình theo điểm ảnh thật, nên cũng phải hỏi vị trí theo điểm ảnh thật.
    let mut rect = RECT::default();
    unsafe {
        let units = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = GetWindowRect(window, &mut rect);
        SetThreadDpiAwarenessContext(units);
    }
    let (side, at) = (rect.right - rect.left, (rect.left, rect.top));
    let place = (side / 2 * side + side * 13 / 100) as usize;
    let picture = capture(at, (side, side));
    let color = picture.get(place).copied().unwrap_or_default() & 0xFF_FFFF;
    // Muốn nhìn tận mắt: đặt PHIMMOC_SHOT là thư mục để ảnh.
    if let Ok(folder) = std::env::var("PHIMMOC_SHOT") {
        let (left, top, w, h) = (rect.left - 100, rect.top - 40, 220, 110);
        let path = format!(r"{folder}\phim-go-{color:06x}.bmp");
        let _ = save_bmp(&path, &capture((left, top), (w, h)), w, h);
    }
    if is_v_wood(color) {
        "V".into()
    } else if is_e_wood(color) {
        "E".into()
    } else {
        format!("màu {color:06x}")
    }
}

pub(crate) fn run_bubble(host: &mut Host, report: &mut Report) {
    use phimmoc_config::{save, show_mode_setting};
    /// Sau chừng này thì phím gỗ đã hiện, và sau chừng này thì đã mất.
    const SHOWN_MS: u64 = 150;
    const GONE_MS: u64 = 1200;
    host.reset();
    for k in keys_of("xin chaof") {
        host.press(k);
    }
    for letter in ["E", "V", "E"] {
        host.press(Key::Toggle);
        wait_pumping(SHOWN_MS);
        let found = bubble();
        let caret = char_pos(host, 8);
        let mut origin = windows::Win32::Foundation::POINT {
            x: caret.0,
            y: caret.1,
        };
        let _ = unsafe { ClientToScreen(host.edits[0], &mut origin) };
        let got = found.map_or("không hiện".to_owned(), |(window, rect)| {
            // Ngay dưới con trỏ, lệch về bên phải.
            let near = (0..60).contains(&(rect.left - origin.x))
                && (0..60).contains(&(rect.top - origin.y));
            let quiet = unsafe {
                GetForegroundWindow() == host.main && GetFocus() == host.edits[host.focus]
            };
            format!("{} gần con trỏ: {near}, giữ focus: {quiet}", wood(window))
        });
        let want = format!("{letter} gần con trỏ: true, giữ focus: true");
        report.check("phím gỗ cạnh con trỏ", &[Key::Toggle], &want, &got);
    }
    wait_pumping(GONE_MS);
    let got = format!("{}", bubble().is_some());
    report.check("phím gỗ tự mất", &[], "false", &got);
    // Vẫn gõ tiếp được như thường.
    host.press(Key::Toggle);
    for k in keys_of(" car nhaf ") {
        host.press(k);
    }
    let want = "xin chào cả nhà ";
    report.check("gõ lúc phím gỗ đang hiện", &[], want, &host.text(0));
    let off = save(show_mode_setting(false));
    if off.is_ok() && reload_settings(host, report) {
        host.press(Key::Toggle);
        wait_pumping(SHOWN_MS);
        let got = format!("{}", bubble().is_some());
        report.check("tắt phím gỗ", &[Key::Toggle], "false", &got);
    }
    let _ = save(show_mode_setting(true));
    host.reset();
    reload_settings(host, report);
}
