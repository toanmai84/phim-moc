//! Ghi vết chẩn đoán vào tệp `%LOCALAPPDATA%\phimmoc-trace.log`, chỉ bật khi giá trị DWORD `Trace`
//! trong `HKCU\Software\PhimMoc\Config` khác 0 (mỗi tiến trình chỉ kiểm tra một lần lúc nạp).
//! Không dò xem tệp có sẵn hay không: trong ô tìm kiếm của Windows (SearchHost), hỏi một tệp không
//! có thật có thể phải đi vòng qua dịch vụ trung gian và làm treo cả ô tìm kiếm (lỗi Mozc từng gặp).
//! Chỉ ghi tên sự kiện và phím bổ trợ (Ctrl/Shift); phím khác chỉ ghi là "phím", để
//! không bao giờ đoán được chữ người dùng gõ.
//! Tệp đầy thì đổi tên thành `phimmoc-trace.cu.log` (đè tệp cũ hơn) rồi ghi tệp mới: luôn còn phần
//! gần nhất mà không lớn mãi.

use std::io::Write;
use std::path::Path;
use std::sync::OnceLock;

const LIMIT: u64 = 4 << 20;

pub(crate) fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(phimmoc_config::trace_enabled)
}

/// Ghi một dòng. Lỗi ghi bị bỏ qua: chẩn đoán không được làm hỏng gõ phím.
pub(crate) fn log(args: std::fmt::Arguments<'_>) {
    if let (Some(path), Some(old)) = (
        phimmoc_config::trace_path(),
        phimmoc_config::old_trace_path(),
    ) {
        let _ = append(&path, &old, LIMIT, args);
    }
}

fn append(
    path: &Path,
    old: &Path,
    limit: u64,
    args: std::fmt::Arguments<'_>,
) -> std::io::Result<()> {
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    writeln!(
        f,
        "{} {} {:?} {}",
        std::time::UNIX_EPOCH
            .elapsed()
            .map_or(0, |t| t.as_millis() % 1_000_000),
        std::process::id(),
        std::thread::current().id(),
        args
    )?;
    let full = f.metadata()?.len() >= limit;
    drop(f);
    if full {
        std::fs::rename(path, old)?;
    }
    Ok(())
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

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::append;

    #[test]
    fn a_full_file_is_set_aside_so_the_two_never_grow_past_the_limit() {
        let dir = std::env::temp_dir().join(format!("phimmoc-vet-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (path, old) = (dir.join("a.log"), dir.join("a.cu.log"));
        let size = |p| std::fs::metadata(p).map_or(0, |m| m.len());
        for i in 0..500 {
            append(&path, &old, 2000, format_args!("dòng {i}")).unwrap();
            assert!(size(&path) < 2000 && size(&old) < 2100);
        }
        // Dòng mới nhất luôn còn, ở tệp đang ghi hoặc tệp vừa tách.
        let both = [&old, &path].map(|p| std::fs::read_to_string(p).unwrap_or_default());
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(both.concat().ends_with("dòng 499\n"));
    }
}
