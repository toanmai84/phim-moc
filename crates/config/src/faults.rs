//! Lỗi nội bộ gần nhất của Phím Mộc, để tìm ra nguyên nhân khi người dùng báo lỗi.
//!
//! Bộ gõ chạy ngay trong ứng dụng của người dùng nên mọi panic đều bị chặn lại; không ghi gì thì lỗi
//! xảy ra mà không ai biết. Chỉ ghi ngày giờ, phiên bản, tên ứng dụng và vị trí trong mã nguồn. KHÔNG
//! ghi nội dung của panic: nó có thể chứa chữ đang gõ.
//!
//! Ghi vào registry chứ không ghi tệp: xem lý do ở `trace.rs` của crate tsf. Trong ứng dụng đóng gói
//! (từ Microsoft Store) thì không ghi được: xem lý do ở đầu `lib.rs`.

use std::panic::Location;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::System::SystemInformation::GetLocalTime;

use crate::registry::{get_string, set_string};
use crate::{app_name, root};

pub const NAME: &str = "Faults";
const SEPARATOR: &str = "; ";
/// Số lỗi giữ lại.
const MOST: usize = 5;
/// Lỗi lặp ở mỗi phím thì không ghi mãi.
const MOST_PER_PROCESS: u32 = 3;

/// Ngày giờ trên máy, dạng `2026-12-25 09:01:22`.
pub fn now() -> String {
    let t = unsafe { GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

/// Từ lúc này mỗi panic đều để lại một dòng, nếu `save` (tức không ở trong ứng dụng đóng gói). DLL có thư viện chuẩn của riêng nó, nên việc này không
/// đụng tới ứng dụng đang nạp DLL, kể cả ứng dụng viết bằng Rust.
pub fn record_faults(save: bool) {
    static ONCE: Once = Once::new();
    static SEEN: AtomicU32 = AtomicU32::new(0);
    ONCE.call_once(|| {
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if save && SEEN.fetch_add(1, Ordering::Relaxed) < MOST_PER_PROCESS {
                record(&place(info.location()));
            }
            // Bản phát hành không in ra stderr của ứng dụng: nội dung có thể là chữ đang gõ.
            if cfg!(debug_assertions) {
                before(info);
            }
        }));
    });
}

/// Các lỗi đã ghi, mới nhất ở cuối.
pub fn faults() -> Vec<String> {
    get_string(HKEY_CURRENT_USER, &root(), NAME)
        .map(|text| text.split(SEPARATOR).map(str::to_owned).collect())
        .unwrap_or_default()
}

/// Lỗi khi ghi thì bỏ qua: đang ở trong panic, không được sinh thêm lỗi.
fn record(place: &str) {
    let line = format!(
        "{} {} {} {place}",
        now(),
        env!("CARGO_PKG_VERSION"),
        app_name().unwrap_or("?")
    );
    let _ = set_string(HKEY_CURRENT_USER, &root(), NAME, &with(faults(), line));
}

fn with(mut lines: Vec<String>, line: String) -> String {
    lines.push(line);
    let old = lines.len().saturating_sub(MOST);
    lines.split_off(old).join(SEPARATOR)
}

/// Ba phần cuối của đường dẫn, ví dụ `tsf/src/service.rs:120:9`: phần đầu là thư mục của máy đã build.
fn place(at: Option<&Location<'_>>) -> String {
    let Some(at) = at else {
        return "?".into();
    };
    let mut parts: Vec<&str> = at.file().rsplit(['/', '\\']).take(3).collect();
    parts.reverse();
    format!("{}:{}:{}", parts.join("/"), at.line(), at.column())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_newest_are_kept() {
        let mut text = String::new();
        for i in 0..8 {
            let lines = text.split(SEPARATOR).filter(|l| !l.is_empty());
            text = with(lines.map(str::to_owned).collect(), format!("lỗi {i}"));
        }
        assert_eq!(text, "lỗi 3; lỗi 4; lỗi 5; lỗi 6; lỗi 7");
    }

    #[test]
    fn place_has_no_build_folder() {
        let text = place(Some(Location::caller()));
        assert!(text.starts_with("config/src/faults.rs:"), "{text}");
        assert_eq!(place(None), "?");
    }

    #[test]
    fn now_is_a_date_and_time() {
        let text = now();
        assert_eq!(text.len(), 19, "{text}");
        assert!(text.starts_with("20"), "{text}");
    }
}
