//! Đăng ký / gỡ đăng ký text service với Windows (gọi qua `regsvr32`, cần quyền Admin).
//!
//! Ghi:
//! - `HKCR\CLSID\{CLSID}`: tên hiển thị; `InprocServer32` = đường dẫn DLL, `ThreadingModel=Apartment`.
//! - Profile TSF cho tiếng Việt (0x042A) và các category (bàn phím, ứng dụng Store, khay hệ thống).

use std::path::PathBuf;
use std::sync::atomic::Ordering;

use windows::Win32::Foundation::{ERROR_SUCCESS, HMODULE, RPC_E_CHANGED_MODE, WIN32_ERROR};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize,
};
use windows::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CLASSES_ROOT, HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ, RegCloseKey, RegDeleteTreeW,
    RegOpenKeyExW, RegSetKeyValueW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::HKL;
use windows::Win32::UI::TextServices::{
    CLSID_TF_CategoryMgr, CLSID_TF_InputProcessorProfiles, GUID_TFCAT_TIP_KEYBOARD,
    GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT, GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT,
    GUID_TFCAT_TIPCAP_UIELEMENTENABLED, ITfCategoryMgr, ITfInputProcessorProfileMgr,
    ITfInputProcessorProfiles,
};
use windows::core::{Error, GUID, HSTRING, Result};

use phimmoc_config::registry::{get_string, subkeys};

use crate::{CLSID_PHIMMOC, DISPLAY_NAME, DLL_MODULE, LANGID_VIETNAMESE, PROFILE_PHIMMOC};

const CATEGORIES: [GUID; 4] = [
    GUID_TFCAT_TIP_KEYBOARD,
    GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT,
    GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT,
    GUID_TFCAT_TIPCAP_UIELEMENTENABLED,
];

fn clsid_key() -> String {
    format!("CLSID\\{{{CLSID_PHIMMOC:?}}}")
}

/// File để ứng dụng nạp. Trên máy ARM64 đó là DLL chuyển tiếp nằm cạnh file này (`scripts/arm64x.ps1`).
fn dll_path() -> Result<String> {
    let mut buf = vec![0u16; 32_768];
    let module = HMODULE(DLL_MODULE.load(Ordering::Relaxed));
    let len = unsafe { GetModuleFileNameW(Some(module), &mut buf) } as usize;
    if len == 0 || len >= buf.len() {
        return Err(Error::from_thread());
    }
    let own = PathBuf::from(String::from_utf16_lossy(&buf[..len]));
    let front = own.with_file_name("phimmoc_tsf.dll");
    let path = if front.is_file() { front } else { own };
    Ok(path.to_string_lossy().into_owned())
}

fn check(code: WIN32_ERROR) -> Result<()> {
    if code == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(code.to_hresult().into())
    }
}

fn set_string(subkey: &str, name: Option<&str>, value: &str) -> Result<()> {
    let data: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = u32::try_from(data.len() * 2).map_err(|_| Error::from_thread())?;
    let name = name.map(HSTRING::from).unwrap_or_default();
    check(unsafe {
        RegSetKeyValueW(
            HKEY_CLASSES_ROOT,
            &HSTRING::from(subkey),
            &name,
            REG_SZ.0,
            Some(data.as_ptr().cast()),
            bytes,
        )
    })
}

/// Khởi tạo COM cho lời gọi đăng ký, và chỉ huỷ nếu chính mình đã khởi tạo.
struct ComGuard(bool);

impl ComGuard {
    fn new() -> Result<Self> {
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        if hr == RPC_E_CHANGED_MODE {
            return Ok(Self(false));
        }
        hr.ok()?;
        Ok(Self(true))
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

pub(crate) fn register() -> Result<()> {
    let path = dll_path()?;
    let key = clsid_key();
    set_string(&key, None, DISPLAY_NAME)?;
    let inproc = format!("{key}\\InprocServer32");
    set_string(&inproc, None, &path)?;
    set_string(&inproc, Some("ThreadingModel"), "Apartment")?;

    // Nâng cấp chỉ thay file DLL. Đăng ký lại một bộ gõ đang dùng có thể làm Windows bỏ nó khỏi
    // phiên làm việc: ứng dụng mở sau đó báo "VIE" mà gõ không ra dấu.
    if already_registered() {
        return Ok(());
    }

    let _com = ComGuard::new()?;
    let desc: Vec<u16> = DISPLAY_NAME.encode_utf16().collect();
    unsafe {
        let profiles: ITfInputProcessorProfileMgr =
            CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)?;
        profiles.RegisterProfile(
            &CLSID_PHIMMOC,
            LANGID_VIETNAMESE,
            &PROFILE_PHIMMOC,
            &desc,
            // Không khai biểu tượng: có thì Windows đặt nó ngay cạnh nút V/E, thành hai chữ V
            // trên thanh tác vụ. Không có thì chỗ đó hiện chữ "VIE".
            &[],
            0,
            HKL::default(),
            0,
            true,
            0,
        )?;
        let categories: ITfCategoryMgr =
            CoCreateInstance(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER)?;
        for cat in &CATEGORIES {
            categories.RegisterCategory(&CLSID_PHIMMOC, cat, &CLSID_PHIMMOC)?;
        }
    }
    Ok(())
}

/// Windows đã ghi đúng những gì [`register`] sắp ghi (tên, không biểu tượng, đủ category).
fn already_registered() -> bool {
    let tip = format!(r"SOFTWARE\Microsoft\CTF\TIP\{{{CLSID_PHIMMOC:?}}}");
    let profile =
        format!(r"{tip}\LanguageProfile\0x{LANGID_VIETNAMESE:08x}\{{{PROFILE_PHIMMOC:?}}}");
    let read = |name| get_string(HKEY_LOCAL_MACHINE, &profile, name);
    let categories = subkeys(
        HKEY_LOCAL_MACHINE,
        &format!(r"{tip}\Category\Item\{{{CLSID_PHIMMOC:?}}}"),
    );
    read("Description").as_deref() == Some(DISPLAY_NAME)
        && read("IconFile").is_none_or(|icon| icon.is_empty())
        && CATEGORIES.iter().all(|cat| {
            let cat = format!("{{{cat:?}}}");
            categories.iter().any(|c| c.eq_ignore_ascii_case(&cat))
        })
}

fn tsf_key_exists() -> bool {
    let key = HSTRING::from(format!(r"SOFTWARE\Microsoft\CTF\TIP\{{{CLSID_PHIMMOC:?}}}"));
    let mut handle = HKEY::default();
    let found = unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, &key, None, KEY_READ, &mut handle) };
    if found.is_ok() {
        let _ = unsafe { RegCloseKey(handle) };
    }
    found.is_ok()
}

/// Gỡ hết những gì [`register`] đã ghi. Cố gỡ từng phần, báo lỗi đầu tiên gặp phải.
pub(crate) fn unregister() -> Result<()> {
    let mut first_error: Option<Error> = None;
    let mut note = |r: Result<()>| {
        if let Err(e) = r {
            first_error.get_or_insert(e);
        }
    };

    match ComGuard::new() {
        Ok(_com) => unsafe {
            match CoCreateInstance::<_, ITfInputProcessorProfileMgr>(
                &CLSID_TF_InputProcessorProfiles,
                None,
                CLSCTX_INPROC_SERVER,
            ) {
                Ok(p) => note(p.UnregisterProfile(
                    &CLSID_PHIMMOC,
                    LANGID_VIETNAMESE,
                    &PROFILE_PHIMMOC,
                    0,
                )),
                Err(e) => note(Err(e)),
            }
            match CoCreateInstance::<_, ITfCategoryMgr>(
                &CLSID_TF_CategoryMgr,
                None,
                CLSCTX_INPROC_SERVER,
            ) {
                Ok(c) => {
                    for cat in &CATEGORIES {
                        note(c.UnregisterCategory(&CLSID_PHIMMOC, cat, &CLSID_PHIMMOC));
                    }
                }
                Err(e) => note(Err(e)),
            }
        },
        Err(e) => note(Err(e)),
    }
    // Khoá của bộ gõ trong HKLM\SOFTWARE\Microsoft\CTF\TIP còn lại sau hai bước trên. Khoá
    // này dùng chung cho x64 và x86, nên bản gỡ sau thấy nó đã mất là bình thường.
    if let Ok(_com) = ComGuard::new() {
        unsafe {
            if let Ok(p) = CoCreateInstance::<_, ITfInputProcessorProfiles>(
                &CLSID_TF_InputProcessorProfiles,
                None,
                CLSCTX_INPROC_SERVER,
            ) {
                let _ = p.Unregister(&CLSID_PHIMMOC);
            }
        }
    }
    if !tsf_key_exists() {
        // Kết quả đúng như mong muốn, dù bước nào ở trên báo "không có để gỡ".
        first_error = None;
    }
    let mut note = |r: Result<()>| {
        if let Err(e) = r {
            first_error.get_or_insert(e);
        }
    };
    note(check(unsafe {
        RegDeleteTreeW(HKEY_CLASSES_ROOT, &HSTRING::from(clsid_key()))
    }));

    match first_error {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    /// Cách đọc phải khớp đúng những gì Windows ghi khi đăng ký.
    #[test]
    #[ignore = "cần máy đã cài Phím Mộc"]
    fn an_installed_copy_is_seen_as_registered() {
        assert!(super::already_registered());
    }
}
