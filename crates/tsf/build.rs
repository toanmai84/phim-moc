//! Nhúng biểu tượng và phiên bản; truyền file `.def` cho linker MSVC để các hàm export COM được
//! đánh dấu PRIVATE.

use phimmoc_resource::{File, embed_dll};

fn main() -> std::io::Result<()> {
    println!("cargo:rerun-if-changed=phimmoc_tsf.def");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let def = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("phimmoc_tsf.def");
        println!("cargo:rustc-cdylib-link-arg=/DEF:{}", def.display());
        embed_dll(&File {
            name: "phimmoc_tsf.dll",
            description: "Bộ gõ tiếng Việt Phím Mộc",
            second_icon: None,
        })?;
    }
    Ok(())
}
