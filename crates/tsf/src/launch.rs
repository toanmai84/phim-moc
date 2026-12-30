//! Mở chương trình cài đặt (`phimmoc-settings.exe`, nằm ở thư mục cha của thư mục chứa DLL).
//!
//! DLL chạy trong ứng dụng bất kỳ, còn chương trình con thừa hưởng "gói" và quyền của ứng
//! dụng đó: mở từ Notepad mới thì registry là bản sao riêng của Notepad, mở từ ứng dụng
//! chạy quyền Admin thì cửa sổ cài đặt cũng có quyền Admin. Vì vậy nhờ Explorer mở giúp.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Duration;

use phimmoc_config::{self as config, Setting};
use windows::Win32::Foundation::{APPMODEL_ERROR_NO_PACKAGE, HMODULE, HWND};
use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
use windows::Win32::System::Com::{
    CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize, IDispatch, IServiceProvider,
};
use windows::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::{
    IShellBrowser, IShellDispatch2, IShellFolderViewDual, IShellWindows, SID_STopLevelBrowser,
    SVGIO_BACKGROUND, SWC_DESKTOP, SWFO_NEEDDISPATCH, ShellExecuteW, ShellWindows,
};
use windows::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, SW_HIDE, SW_SHOWNORMAL,
};
use windows::core::{BSTR, HSTRING, Interface, Result, w};

use crate::trace::trace;
use crate::{DLL_MODULE, guard, pin_dll, unsaved};

pub(crate) const SETTINGS_EXE: &str = "phimmoc-settings.exe";

/// Đường dẫn chương trình cài đặt, nếu có (DLL đăng ký riêng lẻ thì không có).
pub(crate) fn settings_path() -> Option<&'static PathBuf> {
    static PATH: OnceLock<Option<PathBuf>> = OnceLock::new();
    PATH.get_or_init(|| {
        let mut buf = vec![0u16; 1024];
        let module = HMODULE(DLL_MODULE.load(Ordering::Relaxed));
        let n = unsafe { GetModuleFileNameW(Some(module), &mut buf) } as usize;
        let dll = PathBuf::from(OsString::from_wide(buf.get(..n)?));
        let exe = dll.parent()?.parent()?.join(SETTINGS_EXE);
        exe.is_file().then_some(exe)
    })
    .as_ref()
}

/// Đang ở ô gõ nhanh: chữ gõ ra là để gửi đi, nên gõ tắt vẫn có tác dụng và luôn bắt đầu bằng V.
/// Các cửa sổ khác của chương trình cài đặt thì không gõ tắt, để còn sửa được bảng gõ tắt.
pub(crate) fn is_quick_box() -> bool {
    static QUICK: OnceLock<bool> = OnceLock::new();
    *QUICK.get_or_init(|| {
        config::app_name() == Some(SETTINGS_EXE) && std::env::args_os().any(|a| a == "--quick")
    })
}

/// Ứng dụng này chạy trong gói MSIX (có registry riêng) không.
pub(crate) fn is_packaged() -> bool {
    static PACKAGED: OnceLock<bool> = OnceLock::new();
    *PACKAGED.get_or_init(|| {
        let mut len = 0u32;
        let err = unsafe { GetCurrentPackageFullName(&mut len, None) };
        err != APPMODEL_ERROR_NO_PACKAGE
    })
}

/// Mở cửa sổ cài đặt, hoặc cửa sổ chuyển mã với `args` là `--convert`, cửa sổ
/// giới thiệu với `--about`. Không mở được qua Explorer thì mở trực tiếp.
pub(crate) fn open_settings(args: &str) {
    let Some(exe) = settings_path() else { return };
    let exe = HSTRING::from(exe.as_os_str());
    unsafe {
        // Cho cửa sổ mới lên trước ứng dụng đang dùng.
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let opened = through_explorer(&exe, args, SW_SHOWNORMAL.0);
        trace!("mở cài đặt qua Explorer: {:?}", opened.as_ref().err());
        if opened.is_err() {
            ShellExecuteW(
                None,
                w!("open"),
                &exe,
                &HSTRING::from(args),
                None,
                SW_SHOWNORMAL,
            );
        }
    }
}

/// Chờ (tối đa `tries` × 20 ms) tới khi registry có giá trị mới: Explorer không báo lúc
/// chương trình nó chạy giúp ghi xong.
fn wait_until(tries: u32, saved: impl Fn() -> bool) -> bool {
    (0..tries).any(|_| {
        std::thread::sleep(Duration::from_millis(20));
        saved()
    })
}

/// Nhờ chương trình cài đặt, chạy ngoài gói của ứng dụng này, ghi một cài đặt chung. Về ngay, việc ghi làm ở
/// luồng riêng.
pub(crate) fn save_outside(setting: Setting) {
    unsaved::save(setting, |(name, value)| {
        if unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_err() {
            return false;
        }
        let asked = run_outside(&format!("--set {name}={value}"));
        unsafe { CoUninitialize() };
        asked && wait_until(125, || config::saved(name) == Some(value))
    });
}

fn run_outside(args: &str) -> bool {
    settings_path().is_some_and(|exe| {
        let exe = HSTRING::from(exe.as_os_str());
        unsafe { through_explorer(&exe, args, SW_HIDE.0) }.is_ok()
    })
}

/// Chế độ V/E vừa chọn trong ứng dụng đóng gói này mà chưa thấy trong registry.
static CHOSEN: Mutex<Option<bool>> = Mutex::new(None);

/// Chế độ đã nhớ của ứng dụng này.
pub(crate) fn app_english() -> Option<bool> {
    if is_quick_box() {
        return None;
    }
    let chosen = *CHOSEN.lock().unwrap_or_else(PoisonError::into_inner);
    chosen.or_else(config::app_english)
}

/// Nhớ chế độ cho ứng dụng này. Không ghi được (ứng dụng sandbox) thì chỉ nhớ tới khi đóng.
pub(crate) fn save_app_english(english: bool) {
    static WAITING: AtomicBool = AtomicBool::new(false);
    static SAVING: Mutex<()> = Mutex::new(());
    let Some(app) = config::mode_owner().filter(|_| !is_quick_box()) else {
        return;
    };
    if !is_packaged() {
        let _ = config::save_app_mode(app, english);
        return;
    }
    *CHOSEN.lock().unwrap_or_else(PoisonError::into_inner) = Some(english);
    if !pin_dll() || WAITING.swap(true, Ordering::AcqRel) {
        return;
    }
    // Hỏi Explorer có thể lâu: làm ở luồng riêng, gộp các lần đổi liên tiếp, để không bao giờ
    // chặn việc gõ phím.
    let work = move || {
        std::thread::sleep(Duration::from_millis(300));
        let _one_at_a_time = SAVING.lock().unwrap_or_else(PoisonError::into_inner);
        WAITING.store(false, Ordering::Release);
        let _ = guard(|| {
            let chosen = *CHOSEN.lock().unwrap_or_else(PoisonError::into_inner);
            let Some(english) = chosen else {
                return Ok(());
            };
            unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
            let done = run_outside(&format!("--app \"{app}\" {}", u8::from(english)));
            unsafe { CoUninitialize() };
            trace!("nhớ chế độ qua Explorer: {done}");
            // Từ lúc thấy giá trị mới, registry là đúng nhất: cửa sổ cài đặt cũng đổi được nó.
            let landed = done && wait_until(125, || config::app_english() == Some(english));
            let mut now = CHOSEN.lock().unwrap_or_else(PoisonError::into_inner);
            if landed && *now == Some(english) {
                *now = None;
            }
            Ok(())
        });
    };
    if std::thread::Builder::new().spawn(work).is_err() {
        WAITING.store(false, Ordering::Release);
    }
}

/// Explorer (tiến trình đang giữ màn hình nền) chạy `exe` với quyền và registry của chính nó.
unsafe fn through_explorer(exe: &HSTRING, args: &str, show: i32) -> Result<()> {
    unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
        let mut hwnd = 0;
        let empty = VARIANT::default();
        let desktop =
            windows.FindWindowSW(&empty, &empty, SWC_DESKTOP, &mut hwnd, SWFO_NEEDDISPATCH)?;
        trace!("màn hình nền: {:?}", HWND(hwnd as _));
        let browser: IShellBrowser = desktop
            .cast::<IServiceProvider>()?
            .QueryService(&SID_STopLevelBrowser)?;
        let background: IDispatch = browser
            .QueryActiveShellView()?
            .GetItemObject(SVGIO_BACKGROUND)?;
        let shell: IShellDispatch2 = background
            .cast::<IShellFolderViewDual>()?
            .Application()?
            .cast()?;
        shell.ShellExecute(
            &BSTR::from_wide(exe),
            &VARIANT::from(args),
            &empty,
            &empty,
            &VARIANT::from(show),
        )
    }
}
