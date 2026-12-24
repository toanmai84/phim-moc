//! Nhúng biểu tượng, thông tin phiên bản và manifest.

use phimmoc_resource::{File, embed_exe};

fn main() -> std::io::Result<()> {
    embed_exe(&File {
        name: "phimmoc-settings.exe",
        description: "Cài đặt Phím Mộc",
        second_icon: Some("go-nhanh.ico"),
    })
}
