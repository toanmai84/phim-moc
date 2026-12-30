//! Cửa sổ giới thiệu (`phimmoc-settings.exe --about`): tác giả, phiên bản, tính năng, cách gõ,
//! quyền riêng tư, giấy phép. Nút chép chỉ lấy thông tin cần để tìm lỗi.

use phimmoc_config::{self as config};
use phimmoc_engine::{InputMethod, ToneStyle};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

use crate::layout::{Form, Item, Kind, Page, Width, button, row};
use crate::window::{View, common_proc, load_icon, mouse_monitor, say};
use crate::{ID_CLOSE, convert, focus, item, send, set_text, warn};

const ID_TITLE: i32 = 300;
const ID_VERSION: i32 = 301;
const ID_TEXT: i32 = 302;
const ID_COPY: i32 = 303;
const ID_NOTE: i32 = 304;
const ID_RELEASES: i32 = 305;
const ID_ICON: i32 = 306;

/// Trang tải các bản phát hành. Chương trình không tự kết nối mạng: chỉ nhờ trình duyệt mở trang này.
const RELEASES: PCWSTR = w!("https://github.com/toanmai84/phim-moc/releases/latest");

const VERSION: &str = env!("CARGO_PKG_VERSION");

pub(crate) const VIEW: View = View {
    class: w!("PhimMocAbout"),
    title: w!("Giới thiệu – Phím Mộc"),
    icon: 1,
    proc: wndproc,
    form,
    monitor: mouse_monitor,
    dress,
    ready: |window| {
        set_text(item(window, ID_TEXT), &TEXT.replace('\n', "\r\n"));
        focus(window, ID_CLOSE);
    },
};

const TEXT: &str = "\
PHÍM MỘC LÀ GÌ
Bộ gõ tiếng Việt cho Windows 10 và 11. \"Mộc\" là mộc mạc: gọn, nhẹ, không quảng cáo, không thu \
thập dữ liệu. Tên cũng gợi tới những phím gỗ làm cẩn thận, gõ êm.

Phím Mộc dùng Text Services Framework, cơ chế nhập liệu chính thức của Windows. Nó không theo dõi \
bàn phím toàn máy, cũng không giả lập phím xoá lùi như các bộ gõ kiểu cũ, nên chữ ra đúng cả khi \
gõ nhanh.

TÍNH NĂNG
• Kiểu gõ Telex, Telex đơn giản và VNI; đặt dấu kiểu mới (oà, uý) hoặc kiểu cũ (òa, úy).
• Kiểm tra chính tả: từ tiếng Anh giữ nguyên phím đã gõ (windows, email, user).
• Sửa chữ viết sai theo từ đứng cạnh: suy nghỉ → suy nghĩ, sử lý → xử lý.
• Quay lại sửa từ vừa gõ: Vieet, dấu cách, xoá lùi, j → Việt.
• Gõ tắt, nhập và xuất bảng gõ tắt cùng kiểu file với UniKey. Viết {ngày}, {giờ} trong nội dung để \
chèn ngày giờ lúc gõ. Thêm chữ tắt giống hệt nội dung (mix, mix) để giữ nguyên từ tiếng Anh đó.
• Mỗi ứng dụng nhớ riêng chế độ V hay E.
• Hiểu công thức Excel: =if(, =max( giữ nguyên tên hàm.
• Ô gõ nhanh (Ctrl+Alt+G) cho game và phần mềm không nhận bộ gõ.
• Chuyển mã văn bản cũ: TCVN3 (.VnTime), VNI (VNI-Times), Unicode tổ hợp; đổi chữ hoa, chữ thường, bỏ dấu.
• Ô mật khẩu, ô email: tự gõ thẳng, không bỏ dấu (tắt được trong cài đặt).

CÁCH GÕ
Dấu\tTelex\tVNI\tVí dụ
sắc\ts\t1\tmas, ma1 → má
huyền\tf\t2\tmaf, ma2 → mà
hỏi\tr\t3\tmar, ma3 → mả
ngã\tx\t4\tmax, ma4 → mã
nặng\tj\t5\tmaj, ma5 → mạ
bỏ dấu\tz\t0\tmasz, ma10 → ma
â, ê, ô\taa, ee, oo\t6\tcaan, ca6n → cân
ơ, ư\tow, uw, w\t7\ttuw, tu7 → tư
ă\taw\t8\tawn, a8n → ăn
đ\tdd\t9\tddi, d9i → đi

Dấu gõ ngay sau nguyên âm hay ở cuối từ đều được: tieengs, tieesng → tiếng. Gõ lặp phím dấu để \
lấy chữ thường: ass → as.

PHÍM TẮT
• Ctrl+Shift (bấm rồi thả) hoặc nút V/E trên thanh tác vụ: đổi tiếng Việt / tiếng Anh. Đổi được \
trong cài đặt.
• Bấm phím hay nút đó hai lần liền: chữa câu vừa gõ sai chế độ (hoom nay → hôm nay), rồi gõ tiếp luôn. Bấm \
hai lần nữa thì trả lại như cũ.
• Chuột phải vào nút V/E: chọn kiểu gõ, chuyển mã, cài đặt.
• Alt+Shift hoặc Win+Space: chuyển giữa Phím Mộc và bàn phím khác của Windows.

QUYỀN RIÊNG TƯ
Phím Mộc không kết nối mạng và không lưu chữ bạn gõ. Để nhận ra câu tiếng Anh và sửa chữ viết \
sai, nó xem vài từ đứng cạnh chữ đang gõ, và nhớ 16 lần sửa gần nhất cùng những chữ bạn không cho sửa; \
tất cả chỉ nằm trong bộ nhớ của ứng dụng đó, đóng ứng dụng là mất.

Trên máy chỉ có cài đặt, bảng gõ tắt và tên \
các ứng dụng bạn từng đổi V/E, nằm trong registry của tài khoản bạn (HKCU\\Software\\PhimMoc). Nếu \
bộ gõ gặp lỗi bên trong, nó cũng ghi ở đó ngày giờ, tên ứng dụng và vị trí lỗi trong mã nguồn. Gỡ \
Phím Mộc thì phần này cũng được xoá, trừ khi bạn chọn giữ lại.

Khi bạn đăng nhập và khi mở khoá màn hình, một chương trình nhỏ chọn lại Phím Mộc (Windows hay tự đổi sang \
ENG đúng lúc đó), canh khoảng một phút rồi thoát. Nó hỏi Windows đang dùng bàn phím nào và lần cuối có ai \
chạm vào bàn phím hay chuột là lúc nào; không biết phím nào được bấm, không ghi lại gì.

Nút Xem bản mới chỉ mở trang tải bằng trình duyệt của bạn. Phím Mộc không tự kiểm tra hay tự cập nhật.

TÁC GIẢ VÀ GIẤY PHÉP
Tác giả: Mai Mỹ Toàn.
Phát triển cùng Claude, trợ lý AI của Anthropic: viết mã, kiểm thử và dò lỗi.
Mã nguồn mở, viết bằng Rust, theo giấy phép MIT hoặc Apache-2.0 tuỳ bạn chọn. Có dùng thư viện \
windows-rs của Microsoft (MIT hoặc Apache-2.0).
Phần mềm được cung cấp nguyên trạng, không kèm bảo hành.
";

/// Bản Windows, ví dụ "Windows 11 Pro 25H2 (26200.1234)".
fn windows_version() -> String {
    const KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let text = |name| config::registry::get_string(HKEY_LOCAL_MACHINE, KEY, name);
    let build = text("CurrentBuild").unwrap_or_else(|| "?".into());
    let patch = config::registry::get_dword(HKEY_LOCAL_MACHINE, KEY, "UBR").unwrap_or(0);
    let mut name = text("ProductName").unwrap_or_else(|| "Windows".into());
    // Windows 11 vẫn ghi "Windows 10" ở đây.
    if build.parse().is_ok_and(|b: u32| b >= 22000) {
        name = name.replace("Windows 10", "Windows 11");
    }
    let release = text("DisplayVersion").unwrap_or_default();
    format!("{name} {release} ({build}.{patch})")
}

/// Thông tin để kèm khi báo lỗi: phiên bản, cài đặt chung, và tên ứng dụng từng gặp lỗi nội bộ. Không có
/// chữ người dùng gõ.
fn report() -> String {
    let saved = config::Config::open();
    let method = match saved.input_method() {
        InputMethod::Telex => "Telex",
        InputMethod::SimpleTelex => "Telex đơn giản",
        InputMethod::Vni => "VNI",
    };
    let tone = match saved.tone_style() {
        ToneStyle::Old => "kiểu cũ",
        ToneStyle::Modern => "kiểu mới",
    };
    let on = |on: bool| if on { "bật" } else { "tắt" };
    let problems: Vec<&str> = phimmoc_keyboard::find_problems()
        .iter()
        .map(|p| p.text())
        .collect();
    let faults = match config::faults() {
        lines if lines.is_empty() => "không có".into(),
        lines => lines.join("; "),
    };
    let windows = if problems.is_empty() {
        "ổn".into()
    } else {
        problems.join(" ")
    };
    format!(
        "Phím Mộc {VERSION}\r\n{}\r\nKiểu gõ: {method}, đặt dấu {tone}\r\nKiểm tra chính tả: {}, sửa chữ viết sai: {}\r\nTự viết hoa đầu câu: {}\r\nPhím [ ] ra ơ, ư: {}\r\nGõ nhanh phụ âm: {}\r\nEsc bỏ dấu: {}\r\n\
         Phím đổi V/E: {}\r\nBấm hai lần để chữa câu: {}\r\nPhím gỗ cạnh con trỏ: {}\r\nGõ thẳng ở ô mật khẩu, ô email: {}\r\nGõ tắt: {}, {} mục\r\nCài đặt bàn phím của Windows: {windows}\r\nMỗi cửa sổ một bàn phím: {}\r\n{}\r\nLỗi nội bộ gần đây: {faults}\r\n",
        windows_version(),
        on(saved.spell_check()),
        on(saved.fix_spelling()),
        on(saved.capitalize()),
        on(saved.bracket_vowels()),
        on(saved.quick_consonants()),
        on(saved.esc_undoes_marks()),
        saved
            .toggle_key()
            .name()
            .unwrap_or_else(|| "không dùng".into()),
        on(saved.twice_rescues()),
        on(saved.show_mode_at_caret()),
        on(!saved.vietnamese_in_password()),
        on(saved.use_macros()),
        config::macros().iter().count(),
        on(phimmoc_keyboard::is_per_window()),
        phimmoc_keyboard::describe(),
    )
}

fn form() -> Form {
    let version = format!(
        "Bộ gõ tiếng Việt cho Windows. Tác giả: Mai Mỹ Toàn\r\nBạn đang dùng bản {VERSION}. Bấm Xem bản mới… để xem bản mới nhất trên GitHub."
    );
    Form {
        width: 620,
        pages: vec![Page {
            title: "",
            rows: vec![
                row([
                    Item::new(Kind::Icon(ICON), ID_ICON, ""),
                    Item::new(Kind::Title, ID_TITLE, "Phím Mộc").wide(Width::Fill(130)),
                    button(ID_RELEASES, "&Xem bản mới…"),
                ]),
                row([Item::new(Kind::Label(2), ID_VERSION, &version).wide(Width::Fill(120))]),
                row([Item::new(Kind::Text(80, 380, true), ID_TEXT, "")]).after(8),
            ],
        }],
        footer: vec![row([
            button(ID_COPY, "&Chép thông tin để báo lỗi"),
            Item::new(Kind::Label(1), ID_NOTE, "").wide(Width::Fill(110)),
            Item::new(Kind::DefaultButton, ID_CLOSE, "Đón&g"),
        ])],
    }
}

fn dress(window: HWND, px: &dyn Fn(i32) -> i32) {
    if let Some(icon) = load_icon(1, px(ICON)) {
        let old = send(item(window, ID_ICON), STM_SETICON, icon.0 as usize, 0);
        let _ = unsafe { DestroyIcon(HICON(old as _)) };
    }
    // Cột của bảng cách gõ, tính theo đơn vị hộp thoại (1/4 bề rộng chữ trung bình).
    let stops = [44u32, 104, 140];
    send(
        item(window, ID_TEXT),
        windows::Win32::UI::Controls::EM_SETTABSTOPS,
        stops.len(),
        stops.as_ptr() as isize,
    );
}

const STM_SETICON: u32 = 0x0170;
/// Cạnh của biểu tượng đứng trước tên.
const ICON: i32 = 48;

extern "system" fn wndproc(window: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == WM_COMMAND {
        match ((w.0 & 0xffff) as i32, (w.0 >> 16) as u32) {
            (ID_COPY, BN_CLICKED) => {
                if convert::set_clipboard(window, &report()) {
                    say(window, ID_NOTE, "Đã chép: phiên bản và cài đặt chung.");
                } else {
                    warn(window, "Ứng dụng khác đang giữ khay nhớ tạm. Hãy thử lại.");
                }
            }
            (ID_RELEASES, BN_CLICKED) => {
                let opened = unsafe {
                    ShellExecuteW(
                        Some(window),
                        w!("open"),
                        RELEASES,
                        None,
                        None,
                        SW_SHOWNORMAL,
                    )
                };
                // Theo tài liệu của Windows, trên 32 là mở được.
                if opened.0 as usize <= 32 {
                    warn(window, "Không mở được trình duyệt.");
                }
            }
            (ID_CLOSE, BN_CLICKED) => {
                let _ = unsafe { DestroyWindow(window) };
            }
            _ => {}
        }
        return LRESULT(0);
    }
    common_proc(window, msg, w, l)
}

#[cfg(test)]
mod tests {
    use phimmoc_engine::{InputMethod, Options, convert};

    use super::*;

    /// Mọi ví dụ trong phần "Cách gõ" phải đúng với bộ gõ thật.
    #[test]
    fn examples_match_the_engine() {
        let mut checked = 0;
        for line in TEXT.lines() {
            let Some((keys, word)) = line.rsplit('\t').next().and_then(|e| e.split_once(" → "))
            else {
                continue;
            };
            if !line.contains('\t') {
                continue;
            }
            for (keys, method) in keys.split(", ").zip([InputMethod::Telex, InputMethod::Vni]) {
                let options = Options {
                    input_method: method,
                    ..Options::default()
                };
                assert_eq!(convert(keys, &options), word, "{keys}");
                checked += 1;
            }
        }
        assert_eq!(checked, 20);
    }

    #[test]
    fn report_has_no_user_details() {
        let text = report();
        assert!(text.starts_with("Phím Mộc "));
        assert!(!text.contains('\\'), "không có đường dẫn: {text}");
    }
}
