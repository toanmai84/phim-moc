//! Đăng ký / gỡ đăng ký text service với Windows (cần quyền Admin). Bộ cài gọi thẳng; `regsvr32` thì gọi qua hai hàm
//! `DllRegisterServer`, `DllUnregisterServer` của DLL.
//!
//! Ghi:
//! - `HKLM\Software\Classes\CLSID\{CLSID}`, riêng cho ứng dụng 64 và 32 bit: tên hiển thị; `InprocServer32` = đường dẫn
//!   DLL, `ThreadingModel=Apartment`.
//! - Profile TSF cho tiếng Việt (0x042A) và các category (bàn phím, ứng dụng Store, khay hệ thống).

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, HMODULE, RPC_E_CHANGED_MODE};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize,
};
use windows::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_ALL_ACCESS, KEY_READ, KEY_WRITE, REG_OPTION_NON_VOLATILE,
    REG_SAM_FLAGS, REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteKeyExW, RegDeleteTreeW,
    RegOpenKeyExW, RegSetValueExW,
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

const CLASSES: &str = r"SOFTWARE\Classes\CLSID";

fn own_name() -> String {
    format!("{{{CLSID_PHIMMOC:?}}}")
}

/// File để ứng dụng nạp. Trên máy ARM64 đó là DLL chuyển tiếp nằm cạnh file này (`scripts/arm64x.ps1`).
fn dll_path() -> Result<PathBuf> {
    let mut buf = vec![0u16; 32_768];
    let module = HMODULE(DLL_MODULE.load(Ordering::Relaxed));
    let len = unsafe { GetModuleFileNameW(Some(module), &mut buf) } as usize;
    if len == 0 || len >= buf.len() {
        return Err(Error::from_thread());
    }
    let own = PathBuf::from(String::from_utf16_lossy(&buf[..len]));
    let front = own.with_file_name("phimmoc_tsf.dll");
    Ok(if front.is_file() { front } else { own })
}

struct Key(HKEY);

impl Key {
    /// Mở khoá dưới HKLM, chưa có thì tạo. `view`: xem [`register`].
    fn create(path: &str, view: REG_SAM_FLAGS) -> Result<Self> {
        let (path, mut key) = (HSTRING::from(path), HKEY::default());
        let (keep, access) = (REG_OPTION_NON_VOLATILE, KEY_WRITE | view);
        let root = HKEY_LOCAL_MACHINE;
        unsafe { RegCreateKeyExW(root, &path, None, None, keep, access, None, &mut key, None) }
            .ok()?;
        Ok(Self(key))
    }

    fn open(path: &str, access: REG_SAM_FLAGS) -> Result<Self> {
        let (path, mut key) = (HSTRING::from(path), HKEY::default());
        unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, &path, None, access, &mut key) }.ok()?;
        Ok(Self(key))
    }

    /// `name` rỗng: giá trị mặc định của khoá.
    fn set(&self, name: &str, value: &str) -> Result<()> {
        let data: Vec<u8> = (value.encode_utf16().chain([0]))
            .flat_map(u16::to_le_bytes)
            .collect();
        unsafe { RegSetValueExW(self.0, &HSTRING::from(name), None, REG_SZ, Some(&data)) }.ok()
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

/// Khởi tạo COM cho luồng này, và chỉ huỷ nếu chính mình đã khởi tạo.
pub struct ComGuard(bool);

impl ComGuard {
    pub fn new() -> Result<Self> {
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

/// `regsvr32` gọi: DLL này, phần registry của chính tiến trình đang chạy.
pub(crate) fn register_self() -> Result<()> {
    register(&dll_path()?, REG_SAM_FLAGS(0))
}

/// Ứng dụng sẽ nạp `dll`. `view`: phần registry của ứng dụng 64 bit (`KEY_WOW64_64KEY`) hay 32 bit
/// (`KEY_WOW64_32KEY`); 0 là phần của tiến trình đang chạy. Phần TSF dùng chung cho cả hai.
pub fn register(dll: &Path, view: REG_SAM_FLAGS) -> Result<()> {
    // Phần mềm diệt virus có thể đã giữ mất file: đăng ký một file không có thì ứng dụng nào cũng gõ không ra dấu.
    if !dll.is_file() {
        return Err(ERROR_FILE_NOT_FOUND.to_hresult().into());
    }
    let path = format!(r"{CLASSES}\{}", own_name());
    Key::create(&path, view)?.set("", DISPLAY_NAME)?;
    let inproc = Key::create(&format!(r"{path}\InprocServer32"), view)?;
    inproc.set("", &dll.to_string_lossy())?;
    inproc.set("ThreadingModel", "Apartment")?;
    register_profile()
}

/// Phần TSF của [`register`]. Bộ cài MSI gọi riêng: khoá của DLL thì Windows Installer tự ghi.
pub fn register_profile() -> Result<()> {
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
    Key::open(
        &format!(r"SOFTWARE\Microsoft\CTF\TIP\{}", own_name()),
        KEY_READ,
    )
    .is_ok()
}

/// Gỡ hết những gì [`register`] đã ghi với cùng `view`, không cần DLL còn đó. Cố gỡ từng phần, báo lỗi đầu tiên gặp
/// phải; không có gì để gỡ thì coi như xong.
pub fn unregister(view: REG_SAM_FLAGS) -> Result<()> {
    let profile = unregister_profile();
    let path = format!(r"{CLASSES}\{}", own_name());
    let removed = Key::open(&path, KEY_ALL_ACCESS | view).and_then(|key| unsafe {
        RegDeleteTreeW(key.0, None).ok()?;
        RegDeleteKeyExW(HKEY_LOCAL_MACHINE, &HSTRING::from(&path), view.0, None).ok()
    });
    let missing = matches!(&removed, Err(e) if e.code() == ERROR_FILE_NOT_FOUND.to_hresult());
    profile.and(if missing { Ok(()) } else { removed })
}

/// Phần TSF của [`unregister`], xem [`register_profile`].
pub fn unregister_profile() -> Result<()> {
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
