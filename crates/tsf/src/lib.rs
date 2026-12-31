//! DLL text service (TSF) của Phím Mộc.
//!
//! Windows nạp DLL này vào ứng dụng có ô nhập văn bản khi người dùng chọn bộ gõ
//! Phím Mộc. Các hàm export là điểm vào COM chuẩn:
//! `DllGetClassObject`, `DllCanUnloadNow`, `DllRegisterServer`, `DllUnregisterServer`.

#![allow(non_snake_case)]

mod altkey;
mod backlog;
mod behind;
mod boxes;
mod bubble;
mod capital;
mod chord;
#[cfg(test)]
mod chord_live;
mod click;
mod coding;
mod direct;
mod grid;
mod icon;
mod langbar;
mod late;
mod launch;
mod lift;
mod pause;
mod queue;
pub mod register;
mod rescue;
mod service;
mod thread;
mod tk;
mod trace;
mod unsaved;
mod wheel;

use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicPtr, Ordering};

use windows::Win32::Foundation::{
    CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_POINTER, E_UNEXPECTED, HINSTANCE, HMODULE,
    S_FALSE, S_OK,
};
use windows::Win32::System::Com::{IClassFactory, IClassFactory_Impl};
use windows::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_PIN, GetModuleHandleExW,
};
use windows::Win32::System::SystemServices::DLL_PROCESS_ATTACH;
use windows::Win32::UI::TextServices::ITfTextInputProcessorEx;
use windows::core::{BOOL, GUID, HRESULT, IUnknown, Interface, PCWSTR, Ref, Result, implement};

/// CLSID của text service.
pub const CLSID_PHIMMOC: GUID = GUID::from_u128(0x470c6ce7_9e50_4e89_95ab_87cb722ca34a);
/// GUID của profile bộ gõ tiếng Việt.
pub const PROFILE_PHIMMOC: GUID = GUID::from_u128(0xcc34750a_3a0c_4917_9bb6_1a931d30b740);
/// Tiếng Việt (vi-VN).
pub const LANGID_VIETNAMESE: u16 = 0x042A;
/// Tên hiện trong danh sách bộ gõ của Windows.
pub const DISPLAY_NAME: &str = "Phím Mộc";

/// Ghi một dòng vào tệp chẩn đoán nếu nó đang bật (xem `trace.rs`), cho các chương trình đi kèm.
pub fn diagnose(args: std::fmt::Arguments<'_>) {
    trace::trace!("{args}");
}

static DLL_MODULE: AtomicPtr<c_void> = AtomicPtr::new(null_mut());

/// Chạy `f`, biến panic thành lỗi COM để không làm chết ứng dụng đang nạp DLL.
pub(crate) fn guard<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| Err(E_UNEXPECTED.into()))
}

fn to_hresult(f: impl FnOnce() -> Result<()>) -> HRESULT {
    match guard(f) {
        Ok(()) => S_OK,
        Err(e) => e.code(),
    }
}

#[unsafe(no_mangle)]
extern "system" fn DllMain(module: HINSTANCE, reason: u32, _reserved: *mut c_void) -> BOOL {
    if reason == DLL_PROCESS_ATTACH {
        DLL_MODULE.store(module.0, Ordering::Relaxed);
    }
    true.into()
}

/// # Safety
/// Con trỏ do COM truyền vào, phải hợp lệ theo hợp đồng của `DllGetClassObject`.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllGetClassObject(
    rclsid: *const GUID,
    riid: *const GUID,
    ppv: *mut *mut c_void,
) -> HRESULT {
    phimmoc_config::record_faults(!launch::is_packaged());
    to_hresult(|| unsafe {
        if rclsid.is_null() || riid.is_null() || ppv.is_null() {
            return Err(E_POINTER.into());
        }
        *ppv = null_mut();
        if *rclsid != CLSID_PHIMMOC {
            return Err(CLASS_E_CLASSNOTAVAILABLE.into());
        }
        let factory: IClassFactory = ClassFactory.into();
        factory.query(riid, ppv).ok()
    })
}

/// Giữ DLL trong bộ nhớ tới khi ứng dụng đóng. Trả lời `S_FALSE` ở `DllCanUnloadNow` là chưa
/// đủ: `CoUninitialize` cuối cùng của ứng dụng gỡ mọi DLL của COM mà không hỏi, trong khi TSF,
/// bộ đếm giờ và luồng riêng vẫn gọi vào mã ở đây (ứng dụng sập).
pub(crate) fn pin_dll() -> bool {
    let mut module = HMODULE::default();
    let flags = GET_MODULE_HANDLE_EX_FLAG_PIN | GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS;
    let inside = PCWSTR((&raw const DLL_MODULE).cast());
    unsafe { GetModuleHandleExW(flags, inside, &mut module) }.is_ok()
}

/// Không bao giờ cho gỡ DLL khi tiến trình còn chạy: tránh gỡ giữa lúc TSF còn giữ đối tượng.
#[unsafe(no_mangle)]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    S_FALSE
}

#[unsafe(no_mangle)]
pub extern "system" fn DllRegisterServer() -> HRESULT {
    to_hresult(register::register_self)
}

#[unsafe(no_mangle)]
pub extern "system" fn DllUnregisterServer() -> HRESULT {
    to_hresult(|| register::unregister(Default::default()))
}

#[implement(IClassFactory)]
struct ClassFactory;

impl IClassFactory_Impl for ClassFactory_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<IUnknown>,
        riid: *const GUID,
        ppv: *mut *mut c_void,
    ) -> Result<()> {
        guard(|| unsafe {
            if riid.is_null() || ppv.is_null() {
                return Err(E_POINTER.into());
            }
            *ppv = null_mut();
            if !outer.is_null() {
                return Err(CLASS_E_NOAGGREGATION.into());
            }
            // Không giữ được thì vẫn gõ được như thường.
            let _ = pin_dll();
            let tip: ITfTextInputProcessorEx = service::TextService::new().into();
            tip.query(riid, ppv).ok()
        })
    }

    fn LockServer(&self, _lock: BOOL) -> Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::TextServices::ITfTextInputProcessor;

    fn class_object(clsid: &GUID) -> std::result::Result<IClassFactory, HRESULT> {
        let mut ppv = null_mut();
        let hr = unsafe { DllGetClassObject(clsid, &IClassFactory::IID, &mut ppv) };
        if hr.is_ok() {
            Ok(unsafe { IClassFactory::from_raw(ppv) })
        } else {
            Err(hr)
        }
    }

    #[test]
    fn factory_creates_text_service() {
        let factory = class_object(&CLSID_PHIMMOC).map_err(|hr| hr.message());
        let tip: Result<ITfTextInputProcessor> = match factory {
            Ok(f) => unsafe { f.CreateInstance(None) },
            Err(e) => panic!("không lấy được class factory: {e}"),
        };
        assert!(tip.is_ok());
    }

    #[test]
    fn unknown_clsid_is_refused() {
        let other = GUID::from_u128(0x1);
        assert_eq!(class_object(&other).err(), Some(CLASS_E_CLASSNOTAVAILABLE));
    }

    /// Chạy lại chính bài thử này trong tiến trình khác, vì cài đặt riêng nằm trong biến môi trường.
    #[test]
    fn a_caught_panic_leaves_its_place_but_not_its_text() {
        const KEY: &str = "PHIMMOC_SETTINGS_KEY";
        const CHILD: &str = "PHIMMOC_TEST_PANIC";
        if std::env::var_os(CHILD).is_some() {
            let hr = unsafe { DllGetClassObject(&CLSID_PHIMMOC, &IClassFactory::IID, null_mut()) };
            assert_eq!(hr, E_POINTER);
            for _ in 0..10 {
                assert_eq!(to_hresult(|| panic!("chữ đang gõ")), E_UNEXPECTED);
            }
            let faults = phimmoc_config::faults();
            assert_eq!(faults.len(), 3, "{faults:?}");
            for line in faults {
                assert!(line.contains(" tsf/src/lib.rs:"), "{line}");
                assert!(!line.contains("chữ"), "{line}");
            }
            return;
        }
        let key = format!(r"Software\PhimMoc-test-loi-{}", std::process::id());
        let run = std::env::current_exe().and_then(|exe| {
            std::process::Command::new(exe)
                .args([
                    "--exact",
                    "tests::a_caught_panic_leaves_its_place_but_not_its_text",
                ])
                .env(KEY, &key)
                .env(CHILD, "1")
                .output()
        });
        let root = windows::Win32::System::Registry::HKEY_CURRENT_USER;
        let written = phimmoc_config::registry::get_string(root, &key, "Faults");
        assert_eq!(phimmoc_config::registry::delete_tree(root, &key), Ok(()));
        assert!(run.is_ok_and(|r| r.status.success()));
        assert!(written.is_some());
    }

    #[test]
    fn null_pointers_are_refused() {
        let hr = unsafe { DllGetClassObject(&CLSID_PHIMMOC, &IClassFactory::IID, null_mut()) };
        assert_eq!(hr, E_POINTER);
    }
}
