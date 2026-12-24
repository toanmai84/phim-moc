//! Hai lối tắt trong menu Start của mọi người dùng: cửa sổ cài đặt và ô gõ nhanh.

use std::path::{Path, PathBuf};

use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize, IPersistFile, STGM_READ,
};
use windows::Win32::UI::Controls::{HOTKEYF_ALT, HOTKEYF_CONTROL};
use windows::Win32::UI::Shell::{FOLDERID_CommonPrograms, IShellLinkW, ShellLink};
use windows::core::{HSTRING, Interface};

use crate::{Result, machine};

struct Entry {
    file: &'static str,
    args: &'static str,
    about: &'static str,
    /// Biểu tượng thứ mấy trong phimmoc-settings.exe, đếm từ 0.
    icon: i32,
    /// Phím nóng Ctrl+Alt+chữ này, do Explorer nhận.
    key: Option<u8>,
}

const ENTRIES: [Entry; 2] = [
    Entry {
        file: "Cài đặt Phím Mộc.lnk",
        args: "",
        about: "Kiểu gõ, gõ tắt, V/E của từng ứng dụng",
        icon: 0,
        key: None,
    },
    Entry {
        file: "Ô gõ nhanh Phím Mộc.lnk",
        args: "--quick",
        about: "Gõ tiếng Việt rồi gửi vào game hay phần mềm không nhận bộ gõ",
        icon: 1,
        key: Some(b'G'),
    },
];

fn folder() -> Result<PathBuf> {
    machine::known_folder(&FOLDERID_CommonPrograms)
}

fn write(entry: &Entry, path: &Path, target: &Path) -> windows::core::Result<()> {
    let file = HSTRING::from(path.as_os_str());
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let disk: IPersistFile = link.cast()?;
        // Người dùng có thể đã đổi phím nóng trong Properties: nâng cấp thì giữ.
        let old = disk.Load(&file, STGM_READ).and_then(|()| link.GetHotkey());
        let modifiers = (HOTKEYF_CONTROL | HOTKEYF_ALT) as u16;
        let standard = entry.key.map_or(0, |k| u16::from(k) | modifiers << 8);
        link.SetHotkey(old.unwrap_or(standard))?;
        let exe = HSTRING::from(target.as_os_str());
        link.SetPath(&exe)?;
        link.SetArguments(&HSTRING::from(entry.args))?;
        link.SetDescription(&HSTRING::from(entry.about))?;
        link.SetIconLocation(&exe, entry.icon)?;
        disk.Save(&file, true)
    }
}

pub(crate) fn add(target: &Path) -> Result<()> {
    let folder = folder()?;
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED)
            .ok()
            .map_err(|e| e.to_string())?;
    }
    let result = ENTRIES
        .iter()
        .try_for_each(|e| write(e, &folder.join(e.file), target))
        .map_err(|e| format!("Không tạo được mục trong menu Start: {e}"));
    unsafe { CoUninitialize() };
    result
}

pub(crate) fn remove() -> Result<()> {
    let folder = folder()?;
    let mut result = Ok(());
    for entry in &ENTRIES {
        let path = folder.join(entry.file);
        if path.exists() {
            result = result.and(
                std::fs::remove_file(&path)
                    .map_err(|e| format!("Không xoá được {}: {e}", path.display())),
            );
        }
    }
    result
}
