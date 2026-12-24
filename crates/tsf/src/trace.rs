//! Ghi vết chẩn đoán, chỉ bật khi tệp `C:\Users\Public\phimmoc-trace.log` đã có sẵn
//! (tạo tệp rỗng để bật, xoá để tắt; mỗi tiến trình chỉ kiểm tra một lần lúc nạp).
//! Chỉ ghi tên sự kiện và phím bổ trợ (Ctrl/Shift); phím khác chỉ ghi là "phím", để
//! không bao giờ đoán được chữ người dùng gõ.

use std::io::Write;
use std::sync::OnceLock;

const PATH: &str = r"C:\Users\Public\phimmoc-trace.log";

pub(crate) fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::path::Path::new(PATH).exists())
}

/// Ghi một dòng. Lỗi ghi bị bỏ qua: chẩn đoán không được làm hỏng gõ phím.
pub(crate) fn log(args: std::fmt::Arguments<'_>) {
    if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(PATH) {
        let _ = writeln!(
            f,
            "{} {} {:?} {}",
            std::time::UNIX_EPOCH
                .elapsed()
                .map_or(0, |t| t.as_millis() % 1_000_000),
            std::process::id(),
            std::thread::current().id(),
            args
        );
    }
}

/// Đang tắt thì không tính cả các tham số: chỗ gọi nằm trên đường đi của từng phím.
macro_rules! trace {
    ($($t:tt)*) => {
        if $crate::trace::enabled() {
            $crate::trace::log(format_args!($($t)*))
        }
    };
}
pub(crate) use trace;
