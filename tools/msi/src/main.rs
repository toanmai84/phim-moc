//! Dựng bộ cài MSI. Việc chép tệp, ghi registry, lối tắt, nâng cấp, trả lại khi hỏng giữa chừng là của Windows
//! Installer; bộ cài không có chương trình cài nào của riêng mình. Phần Windows Installer không làm được thì nó gọi
//! `phimmoc-settings.exe --msi <bước>` vừa chép xong (`crates/settings/src/msi.rs`).
//!
//! Cách chạy: `phimmoc-msi <thư mục> <tệp .msi>`. Thư mục gồm `phimmoc-settings.exe`, `x64\phimmoc_tsf.dll`,
//! `x86\phimmoc_tsf.dll`, và cho máy ARM64: `arm64\phimmoc_arm64.dll`, `arm64\phimmoc_tsf.dll` (DLL chuyển tiếp).
//!
//! Tệp trong bộ cài để nguyên, không nén: ai cũng mở ra xem và so được.

mod package;

use std::io::{self, Cursor, Write};
use std::path::Path;
use std::process::ExitCode;
use std::{env, fs};

use package::{Payload, build, file_version};

fn read(dir: &Path) -> io::Result<Payload> {
    let must = |name: &str| {
        let path = dir.join(name);
        fs::read(&path).map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))
    };
    let arm64 = dir.join("arm64").join("phimmoc_tsf.dll").exists();
    Ok(Payload {
        settings: must("phimmoc-settings.exe")?,
        x64: must("x64/phimmoc_tsf.dll")?,
        x86: must("x86/phimmoc_tsf.dll")?,
        arm64: if arm64 {
            Some((
                must("arm64/phimmoc_arm64.dll")?,
                must("arm64/phimmoc_tsf.dll")?,
            ))
        } else {
            None
        },
        icon: include_bytes!("../../../assets/phimmoc.ico").to_vec(),
        quick_icon: include_bytes!("../../../assets/go-nhanh.ico").to_vec(),
    })
}

/// Bộ cài mang đúng số phiên bản ghi trong cửa sổ cài đặt, bỏ số thứ tư vì Windows Installer không xét tới.
fn version(settings: &[u8]) -> io::Result<String> {
    let full = file_version(settings);
    let short = full.as_deref().and_then(|v| v.rsplit_once('.'));
    let missing = || io::Error::other("phimmoc-settings.exe không ghi số phiên bản");
    Ok(short.ok_or_else(missing)?.0.to_string())
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [dir, out] = args.as_slice() else {
        eprintln!("Cách dùng: phimmoc-msi <thư mục các file đã build> <tệp .msi>");
        return ExitCode::FAILURE;
    };
    let made = read(Path::new(dir))
        .and_then(|payload| {
            build(
                &payload,
                &version(&payload.settings)?,
                Cursor::new(Vec::new()),
            )
        })
        .and_then(|msi| fs::File::create(out)?.write_all(msi.get_ref()));
    match made {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Không dựng được bộ cài: {e}");
            ExitCode::FAILURE
        }
    }
}
