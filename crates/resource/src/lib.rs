//! Nhúng biểu tượng, thông tin phiên bản (thẻ *Details* của file) và manifest vào DLL và EXE.
//! Chỉ dùng trong `build.rs`; biên dịch bằng `rc.exe` của Windows SDK, không thêm thư viện.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs, io};

/// Tên hiện trong thẻ *Details*, hộp thoại UAC và Task Manager.
pub struct File<'a> {
    pub name: &'a str,
    pub description: &'a str,
    /// File trong `assets` làm biểu tượng thứ hai.
    pub second_icon: Option<&'a str>,
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Cho chương trình `.exe`: biểu tượng, phiên bản và manifest (nút kiểu mới, không mờ khi phóng to).
pub fn embed_exe(file: &File) -> io::Result<()> {
    let manifest = root().join("assets/app.manifest");
    println!("cargo:rerun-if-changed={}", manifest.display());
    // Cả bài thử (test) cũng cần manifest: thiếu nó Windows nạp comctl32 bản cũ, không có
    // TaskDialogIndirect.
    println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg=/MANIFESTUAC:NO");
    println!("cargo:rustc-link-arg=/MANIFESTINPUT:{}", manifest.display());
    // Thư viện chỉ lấy từ thư mục của Windows: bộ cài chạy quyền quản trị từ thư mục Tải về, nơi
    // file .dll lạ nằm cạnh có thể mạo danh thư viện hệ thống.
    println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    let res = compile(file, false)?;
    println!("cargo:rustc-link-arg-bins={}", res.display());
    Ok(())
}

/// Cho DLL: biểu tượng và phiên bản.
pub fn embed_dll(file: &File) -> io::Result<()> {
    let res = compile(file, true)?;
    println!("cargo:rustc-link-arg-cdylib={}", res.display());
    Ok(())
}

fn compile(file: &File, dll: bool) -> io::Result<PathBuf> {
    println!("cargo:rerun-if-changed=build.rs");
    let icon = root().join("assets/phimmoc.ico");
    println!("cargo:rerun-if-changed={}", icon.display());
    if let Some(name) = file.second_icon {
        println!(
            "cargo:rerun-if-changed={}",
            icon.with_file_name(name).display()
        );
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").ok_or(io::ErrorKind::NotFound)?);
    let version = env::var("CARGO_PKG_VERSION").map_err(io::Error::other)?;
    let script = out.join("phimmoc.rc");
    let text = script_text(file, dll, &version, &icon);
    // UTF-16 có BOM: rc.exe đọc đúng tiếng Việt mà không tuỳ bảng mã của máy.
    let bytes: Vec<u8> = std::iter::once(0xFEFF)
        .chain(text.encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect();
    fs::write(&script, bytes)?;
    let res = out.join("phimmoc.res");
    let done = Command::new(find_rc()?)
        .args(["/nologo", "/fo"])
        .arg(&res)
        .arg(&script)
        .output()?;
    if !done.status.success() {
        return Err(io::Error::other(format!(
            "rc.exe: {}{}",
            String::from_utf8_lossy(&done.stdout),
            String::from_utf8_lossy(&done.stderr)
        )));
    }
    Ok(res)
}

/// `1.2.3` thành `1,2,3,0`; phần sau dấu `-` (bản thử) không vào được số phiên bản của Windows.
fn numbers(version: &str) -> String {
    let core = version.split(['-', '+']).next().unwrap_or_default();
    let mut parts: Vec<u16> = core.split('.').map(|p| p.parse().unwrap_or(0)).collect();
    parts.resize(4, 0);
    parts
        .iter()
        .map(u16::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

fn script_text(file: &File, dll: bool, version: &str, icon: &Path) -> String {
    let File {
        name, description, ..
    } = file;
    let numbers = numbers(version);
    let kind = if dll { 2 } else { 1 };
    let quoted = |path: &Path| path.display().to_string().replace('\\', "\\\\");
    let second = file
        .second_icon
        .map(|name| format!("2 ICON \"{}\"\n", quoted(&icon.with_file_name(name))))
        .unwrap_or_default();
    let icon = quoted(icon);
    format!(
        r#"1 ICON "{icon}"
{second}1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
FILEFLAGSMASK 0x3fL
FILEFLAGS 0
FILEOS 0x40004L
FILETYPE {kind}
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "042A04B0"
    BEGIN
      VALUE "CompanyName", "Mai Mỹ Toàn\0"
      VALUE "FileDescription", "{description}\0"
      VALUE "FileVersion", "{version}\0"
      VALUE "InternalName", "{name}\0"
      VALUE "LegalCopyright", "© Mai Mỹ Toàn. MIT OR Apache-2.0\0"
      VALUE "OriginalFilename", "{name}\0"
      VALUE "ProductName", "Phím Mộc\0"
      VALUE "ProductVersion", "{version}\0"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x042A, 1200
  END
END
"#
    )
}

/// `rc.exe` mới nhất trong Windows SDK, chạy được trên máy đang build.
fn find_rc() -> io::Result<PathBuf> {
    let host = match env::consts::ARCH {
        "aarch64" => "arm64",
        "x86" => "x86",
        _ => "x64",
    };
    let kits = ["ProgramFiles(x86)", "ProgramFiles"]
        .into_iter()
        .filter_map(env::var_os)
        .map(|dir| Path::new(&dir).join(r"Windows Kits\10\bin"));
    let mut found: Vec<PathBuf> = kits
        .filter_map(|dir| fs::read_dir(dir).ok())
        .flatten()
        .flatten()
        .map(|entry| entry.path().join(host).join("rc.exe"))
        .filter(|rc| rc.is_file())
        .collect();
    found.sort();
    found.pop().ok_or_else(|| {
        io::Error::other(
            "không thấy rc.exe: cài Windows SDK (Visual Studio Build Tools, workload C++)",
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_becomes_four_numbers() {
        assert_eq!(numbers("1.2.3"), "1,2,3,0");
        assert_eq!(numbers("0.2.0-beta.1"), "0,2,0,0");
    }

    #[test]
    fn script_escapes_the_icon_path() {
        let file = File {
            name: "a.dll",
            description: "Bộ gõ",
            second_icon: Some("go-nhanh.ico"),
        };
        let text = script_text(&file, true, "0.2.0", Path::new(r"D:\x\y.ico"));
        assert!(text.starts_with(r#"1 ICON "D:\\x\\y.ico""#));
        assert!(text.contains("FILETYPE 2\n") && text.contains("Bộ gõ\\0"));
    }
}
