//! Nhúng hai DLL và cửa sổ cài đặt (đường dẫn trong `PHIMMOC_DLL_X64`, `PHIMMOC_DLL_X86`,
//! `PHIMMOC_SETTINGS_EXE`, do `scripts/build-setup.ps1` đặt), biểu tượng, phiên bản và
//! manifest vào bộ cài. Không đặt biến thì nhúng file
//! rỗng để `cargo check`/`clippy` vẫn chạy; bộ cài như vậy từ chối cài.

use std::path::PathBuf;
use std::{env, fs, io};

use phimmoc_resource::{File, embed_exe};

fn main() -> io::Result<()> {
    let out = PathBuf::from(env::var_os("OUT_DIR").ok_or(io::ErrorKind::NotFound)?);
    for (var, name) in [
        ("PHIMMOC_DLL_X64", "X64.dll"),
        ("PHIMMOC_DLL_X86", "X86.dll"),
        ("PHIMMOC_SETTINGS_EXE", "settings.exe"),
    ] {
        println!("cargo:rerun-if-env-changed={var}");
        let bytes = match env::var_os(var) {
            Some(path) => {
                println!("cargo:rerun-if-changed={}", PathBuf::from(&path).display());
                fs::read(path)?
            }
            None => Vec::new(),
        };
        fs::write(out.join(name), bytes)?;
    }
    embed_exe(&File {
        name: "phimmoc-setup.exe",
        description: "Bộ cài Phím Mộc",
        second_icon: None,
    })
}
