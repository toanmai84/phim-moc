//! Phím nóng của mục *Ô gõ nhanh* trong menu Start, khi cài bằng bộ cài MSI.
//!
//! Người dùng đổi được phím này trong Properties của mục ấy. Windows Installer ghi lại mục đó mỗi lần cài, với phím
//! có sẵn (Ctrl+Alt+G), nên trước lúc nó ghi thì nhớ phím đang dùng, ghi xong thì đặt lại. Bộ cài `.exe` tự tạo mục ấy
//! nên không cần (`crates/setup/src/shortcut.rs`).

use std::path::PathBuf;

use phimmoc_config::registry::get_dword;
use phimmoc_tsf::register::ComGuard;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree, IPersistFile, STGM_READ, STGM_READWRITE,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_SET_VALUE, REG_DWORD, REG_OPTION_VOLATILE, RegCloseKey,
    RegCreateKeyExW, RegDeleteTreeW, RegSetValueExW,
};
use windows::Win32::UI::Shell::{
    FOLDERID_CommonPrograms, IShellLinkW, KF_FLAG_DEFAULT, SHGetKnownFolderPath, ShellLink,
};
use windows::core::{HSTRING, Interface, PCWSTR};

use crate::config::Result;

const FILE: &str = "Ô gõ nhanh Phím Mộc.lnk";
/// Khoá tạm: Windows tự bỏ nó khi tắt máy, nên cài dở dang cũng không để lại gì.
const PLACE: &str = r"SOFTWARE\PhimMocInstalling";
const NAME: &str = "QuickBoxHotkey";

fn path() -> windows::core::Result<PathBuf> {
    unsafe {
        let text = SHGetKnownFolderPath(&FOLDERID_CommonPrograms, KF_FLAG_DEFAULT, None)?;
        let folder = text.to_string();
        CoTaskMemFree(Some(text.0.cast()));
        Ok(PathBuf::from(folder?).join(FILE))
    }
}

/// Mở mục ấy, làm việc gì đó với nó.
fn with_link<T>(
    writing: bool,
    work: impl FnOnce(&IShellLinkW, &IPersistFile) -> windows::core::Result<T>,
) -> windows::core::Result<T> {
    let _com = ComGuard::new()?;
    let file = HSTRING::from(path()?.as_os_str());
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let disk: IPersistFile = link.cast()?;
        disk.Load(&file, if writing { STGM_READWRITE } else { STGM_READ })?;
        work(&link, &disk)
    }
}

/// Nhớ phím nóng đang dùng. Chưa có mục ấy, tức là cài lần đầu, thì thôi.
pub(crate) fn keep() -> Result<()> {
    forget();
    let Ok(hotkey) = with_link(false, |link, _| unsafe { link.GetHotkey() }) else {
        return Ok(());
    };
    let value = u32::from(hotkey);
    let mut key = HKEY::default();
    let written = unsafe {
        RegCreateKeyExW(
            HKEY_LOCAL_MACHINE,
            &HSTRING::from(PLACE),
            None,
            None,
            REG_OPTION_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut key,
            None,
        )
        .ok()
        .and_then(|()| {
            let done = RegSetValueExW(
                key,
                &HSTRING::from(NAME),
                None,
                REG_DWORD,
                Some(&value.to_le_bytes()),
            );
            let _ = RegCloseKey(key);
            done.ok()
        })
    };
    written.map_err(|e| format!("Không nhớ được phím nóng của ô gõ nhanh: {e}"))
}

/// Đặt lại phím đã nhớ, kể cả khi người dùng đã bỏ trống nó.
pub(crate) fn give_back() -> Result<()> {
    let kept = get_dword(HKEY_LOCAL_MACHINE, PLACE, NAME).and_then(|v| u16::try_from(v).ok());
    forget();
    let Some(wanted) = kept else { return Ok(()) };
    with_link(true, |link, disk| unsafe {
        if link.GetHotkey()? == wanted {
            return Ok(());
        }
        link.SetHotkey(wanted)?;
        disk.Save(PCWSTR::null(), true)
    })
    .map_err(|e| format!("Không đặt lại được phím nóng của ô gõ nhanh: {e}"))
}

fn forget() {
    let _ = unsafe { RegDeleteTreeW(HKEY_LOCAL_MACHINE, &HSTRING::from(PLACE)) };
}
