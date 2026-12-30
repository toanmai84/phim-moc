//! Phần của máy (cần quyền Admin): file trong Program Files, đăng ký DLL, mục gỡ cài đặt.

use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use windows::Win32::Storage::FileSystem::{MOVEFILE_DELAY_UNTIL_REBOOT, MoveFileExW};
use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
use windows::Win32::System::SystemInformation::{
    GetSystemWindowsDirectoryW, IMAGE_FILE_MACHINE, IMAGE_FILE_MACHINE_ARM64,
};
use windows::Win32::System::Threading::{CREATE_NO_WINDOW, GetCurrentProcess, IsWow64Process2};
use windows::Win32::UI::Shell::{FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
use windows::core::{GUID, PCWSTR};

use phimmoc_tsf::DISPLAY_NAME;

use crate::{Note, Result, VERSION, shortcut, task, wide};
use phimmoc_config::registry::{delete_tree, get_string, set_dword, set_string};

const DLL: &str = "phimmoc_tsf.dll";
const SETUP: &str = "phimmoc-setup.exe";
/// Cửa sổ cài đặt: nằm ở thư mục cha của hai DLL, bộ gõ tìm nó ở đó.
pub(crate) const SETTINGS: &str = "phimmoc-settings.exe";
const SETTINGS_BYTES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/settings.exe"));
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\PhimMoc";
const X64_BYTES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/X64.dll"));

/// Một thư mục con chứa bộ gõ cho một loại ứng dụng; `DLL` trong đó là file đăng ký với Windows.
struct Part {
    dir: &'static str,
    files: &'static [(&'static str, &'static [u8])],
    /// Thư mục hệ thống có regsvr32 cùng kiến trúc.
    system: &'static str,
}

const X64: Part = Part {
    dir: "x64",
    files: &[(DLL, X64_BYTES)],
    system: "System32",
};
const X86: Part = Part {
    dir: "x86",
    files: &[(DLL, include_bytes!(concat!(env!("OUT_DIR"), "/X86.dll")))],
    system: "SysWOW64",
};
/// Máy ARM64: ứng dụng ARM64 và ứng dụng x64 giả lập dùng chung một chỗ đăng ký, nên file đăng ký là DLL chuyển
/// tiếp kiểu ARM64X (`scripts/arm64x.ps1`): Windows chọn file thật theo loại ứng dụng đang nạp nó.
const ARM64: Part = Part {
    dir: "arm64",
    files: &[
        (
            "phimmoc_arm64.dll",
            include_bytes!(concat!(env!("OUT_DIR"), "/ARM64.dll")),
        ),
        ("phimmoc_x64.dll", X64_BYTES),
        (DLL, include_bytes!(concat!(env!("OUT_DIR"), "/ARM64X.dll"))),
    ],
    system: "System32",
};

/// Những phần hợp với máy này.
fn parts() -> [Part; 2] {
    [if is_arm64() { ARM64 } else { X64 }, X86]
}

/// Windows của máy là bản ARM64; chính bộ cài thì đang chạy giả lập.
fn is_arm64() -> bool {
    let (mut own, mut native) = (IMAGE_FILE_MACHINE(0), IMAGE_FILE_MACHINE(0));
    let asked = unsafe { IsWow64Process2(GetCurrentProcess(), &mut own, Some(&mut native)) };
    asked.is_ok() && native == IMAGE_FILE_MACHINE_ARM64
}

/// Vì sao không cài được bộ cài này lên máy này: build ở máy thiếu công cụ thì không có phần ARM64, mà cài nửa vời
/// thì ứng dụng ARM64 không gõ được.
pub(crate) fn unsupported() -> Option<&'static str> {
    let empty = ARM64.files.iter().any(|(_, bytes)| bytes.is_empty());
    (is_arm64() && empty).then_some("Bộ cài này không có phần cho máy ARM64.")
}

pub(crate) fn known_folder(id: &GUID) -> Result<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).map_err(|e| e.to_string())?;
        let dir = p.to_string().map_err(|e| e.to_string());
        windows::Win32::System::Com::CoTaskMemFree(Some(p.0.cast()));
        Ok(PathBuf::from(dir?))
    }
}

fn install_dir() -> Result<PathBuf> {
    Ok(known_folder(&FOLDERID_ProgramFiles)?.join("PhimMoc"))
}

pub(crate) fn settings_path() -> Result<PathBuf> {
    Ok(install_dir()?.join(SETTINGS))
}

/// Bản đang cài trên máy, theo mục gỡ cài đặt.
pub(crate) fn installed_version() -> Option<String> {
    get_string(HKEY_LOCAL_MACHINE, UNINSTALL_KEY, "DisplayVersion")
}

/// Bản đang cài so với bộ cài này.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Age {
    Older,
    Same,
    Newer,
}

pub(crate) fn compare(installed: &str, ours: &str) -> Age {
    let numbers = |v: &str| -> Vec<u32> {
        let core = v.split(['-', '+']).next().unwrap_or_default();
        core.split('.').map(|p| p.parse().unwrap_or(0)).collect()
    };
    match numbers(installed).cmp(&numbers(ours)) {
        std::cmp::Ordering::Less => Age::Older,
        std::cmp::Ordering::Equal => Age::Same,
        std::cmp::Ordering::Greater => Age::Newer,
    }
}

pub(crate) fn windows_dir() -> PathBuf {
    let mut buf = [0u16; 260];
    let n = unsafe { GetSystemWindowsDirectoryW(Some(&mut buf)) } as usize;
    PathBuf::from(String::from_utf16_lossy(buf.get(..n).unwrap_or_default()))
}

fn delete_at_reboot(path: &Path) {
    let path = wide(path);
    // Không hẹn được thì chỉ còn sót một file không ai dùng, không ảnh hưởng gì.
    let _ = unsafe {
        MoveFileExW(
            PCWSTR(path.as_ptr()),
            PCWSTR::null(),
            MOVEFILE_DELAY_UNTIL_REBOOT,
        )
    };
}

fn stamp() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos())
}

/// Phần mềm diệt virus hay mở file vừa ghi trong chốc lát, làm việc đổi tên bị từ chối: thử lại
/// vài lần (tối đa khoảng 2 giây) rồi mới coi là lỗi.
fn rename_patiently(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut result = fs::rename(from, to);
    for _ in 0..20 {
        if result.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
        result = fs::rename(from, to);
    }
    result
}

/// Lấy file ra khỏi tên chính. Đang bị giữ thì đổi sang tên riêng và hẹn xoá.
fn retire(path: &Path) -> Result<()> {
    if !path.exists() || fs::remove_file(path).is_ok() {
        return Ok(());
    }
    let aside = path.with_extension(format!("old-{}", stamp()));
    rename_patiently(path, &aside)
        .map_err(|e| format!("Không thay được file {}: {e}", path.display()))?;
    delete_at_reboot(&aside);
    Ok(())
}

/// Dọn các file `*.old-*` từ những lần trước mà giờ không còn ứng dụng nào giữ.
fn sweep(dir: &Path) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path
            .extension()
            .is_some_and(|e| e.to_string_lossy().starts_with("old-"))
        {
            let _ = fs::remove_file(path);
        }
    }
}

type Rename<'a> = &'a dyn Fn(&Path, &Path) -> std::io::Result<()>;

/// Đưa mọi file mới vào chỗ, hoặc không file nào: bước nào hỏng thì trả lại hết các file cũ, để máy
/// không bao giờ mất DLL đang đăng ký với Windows.
fn place(files: &[(PathBuf, &[u8])], rename: Rename) -> Result<()> {
    let fresh = |path: &Path| path.with_extension("new");
    let mut done = Vec::new();
    let result = swap_all(files, rename, &mut done);
    for (path, _) in files {
        // Đã vào chỗ thì tên tạm không còn; hỏng giữa chừng thì dọn.
        if result.is_err() {
            restore(path, &done);
        }
        let _ = fs::remove_file(fresh(path));
    }
    if result.is_ok() {
        for aside in done.iter().filter_map(|(_, aside)| aside.as_ref()) {
            // Ứng dụng đang mở còn giữ bản cũ thì hẹn xoá.
            if fs::remove_file(aside).is_err() {
                delete_at_reboot(aside);
            }
        }
    }
    result
}

/// (tên chính, tên riêng của file cũ nếu trước đó có), chỉ gồm những file cũ đã rời chỗ.
type Moved = (PathBuf, Option<PathBuf>);

fn swap_all(files: &[(PathBuf, &[u8])], rename: Rename, done: &mut Vec<Moved>) -> Result<()> {
    let fail = |path: &Path, e| format!("Không thay được file {}: {e}", path.display());
    for (path, bytes) in files {
        fs::write(path.with_extension("new"), bytes).map_err(|e| fail(path, e))?;
    }
    for (path, _) in files {
        let mut aside = None;
        if path.exists() {
            let name = path.with_extension(format!("old-{}", stamp()));
            rename(path, &name).map_err(|e| fail(path, e))?;
            aside = Some(name);
        }
        done.push((path.clone(), aside));
        rename(&path.with_extension("new"), path).map_err(|e| fail(path, e))?;
    }
    Ok(())
}

/// Trả file cũ về chỗ của nó.
fn restore(path: &Path, done: &[Moved]) {
    let Some((_, aside)) = done.iter().find(|(moved, _)| moved == path) else {
        return;
    };
    // Bản mới có thể đã được nạp: đổi tên thì luôn được, xoá thì không.
    if path.exists() && fs::remove_file(path).is_err() {
        let away = path.with_extension(format!("old-{}", stamp()));
        if rename_patiently(path, &away).is_ok() {
            delete_at_reboot(&away);
        }
    }
    if let Some(aside) = aside {
        let _ = rename_patiently(aside, path);
    }
}

fn regsvr32(system: &str, dll: &Path, remove: bool) -> Result<()> {
    let mut cmd = Command::new(windows_dir().join(system).join("regsvr32.exe"));
    cmd.arg("/s");
    if remove {
        cmd.arg("/u");
    }
    let status = cmd
        .arg(dll)
        .creation_flags(CREATE_NO_WINDOW.0)
        .status()
        .map_err(|e| format!("Không chạy được regsvr32: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "Windows không đăng ký được {} (mã {}).",
            dll.display(),
            status.code().unwrap_or(-1)
        ))
    }
}

pub(crate) fn install() -> Result<Note> {
    // Cài bằng tài khoản quản trị khác thì bàn phím nền của người dùng không nằm ở tài khoản này.
    let prepared = phimmoc_keyboard::prepare().unwrap_or(false);
    let result = install_files();
    if prepared {
        let _ = phimmoc_keyboard::undo_prepare();
    }
    result
}

fn install_files() -> Result<Note> {
    let parts = parts();
    let missing = |part: &Part| part.files.iter().any(|(_, bytes)| bytes.is_empty());
    if SETTINGS_BYTES.is_empty() || parts.iter().any(missing) {
        return Err("Bộ cài này được build thiếu file (dùng scripts\\build-setup.ps1).".into());
    }
    let dir = install_dir()?;
    let setup = dir.join(SETUP);
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let me_bytes = fs::read(&me).map_err(|e| e.to_string())?;
    let mut files = Vec::new();
    for part in &parts {
        let sub = dir.join(part.dir);
        fs::create_dir_all(&sub)
            .map_err(|e| format!("Không tạo được thư mục {}: {e}", sub.display()))?;
        sweep(&sub);
        files.extend(part.files.iter().map(|(name, b)| (sub.join(name), *b)));
    }
    sweep(&dir);
    files.push((dir.join(SETTINGS), SETTINGS_BYTES));
    if !same_file(&me, &setup) {
        files.push((setup.clone(), &me_bytes));
    }
    place(&files, &rename_patiently)?;
    for part in &parts {
        regsvr32(part.system, &dir.join(part.dir).join(DLL), false)?;
    }
    // Bản tới 2.2.1 trên máy ARM64 chỉ có phần x64; chỗ đăng ký của nó vừa trỏ sang phần ARM64.
    if parts.iter().all(|part| part.dir != X64.dir) {
        remove_files(&dir, &X64)?;
    }

    shortcut::add(&dir.join(SETTINGS))?;
    // Máy tắt Task Scheduler thì vẫn gõ được, chỉ là đăng nhập xong phải tự chọn Phím Mộc.
    let note = task::add(&dir).err().map(|_| task::NOT_ADDED.into());
    let root = HKEY_LOCAL_MACHINE;
    let quoted = format!("\"{}\"", setup.display());
    set_string(root, UNINSTALL_KEY, "DisplayName", DISPLAY_NAME)?;
    set_string(root, UNINSTALL_KEY, "DisplayVersion", VERSION)?;
    set_string(
        root,
        UNINSTALL_KEY,
        "DisplayIcon",
        &format!("{},0", setup.display()),
    )?;
    set_string(root, UNINSTALL_KEY, "Publisher", "Mai Mỹ Toàn")?;
    set_string(
        root,
        UNINSTALL_KEY,
        "InstallLocation",
        &dir.to_string_lossy(),
    )?;
    set_string(
        root,
        UNINSTALL_KEY,
        "UninstallString",
        &format!("{quoted} --uninstall"),
    )?;
    set_string(
        root,
        UNINSTALL_KEY,
        "QuietUninstallString",
        &format!("{quoted} --uninstall --silent"),
    )?;
    set_dword(root, UNINSTALL_KEY, "NoModify", 1)?;
    set_dword(root, UNINSTALL_KEY, "NoRepair", 1)?;
    let dlls = parts.iter().flat_map(|part| part.files);
    let dlls: usize = dlls.map(|(_, bytes)| bytes.len()).sum();
    let size = dlls + SETTINGS_BYTES.len() + me_bytes.len();
    set_dword(root, UNINSTALL_KEY, "EstimatedSize", (size / 1024) as u32)?;
    Ok(note)
}

fn same_file(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// Bỏ các file của một phần, và thư mục của nó.
fn remove_files(dir: &Path, part: &Part) -> Result<()> {
    let sub = dir.join(part.dir);
    let mut result = Ok(());
    for (name, _) in part.files {
        result = result.and(retire(&sub.join(name)));
    }
    sweep(&sub);
    if fs::remove_dir(&sub).is_err() && sub.exists() {
        delete_at_reboot(&sub);
    }
    result
}

/// Gỡ từng phần, phần nào lỗi thì vẫn làm tiếp phần sau; báo lỗi đầu tiên.
pub(crate) fn uninstall() -> Result<Note> {
    let dir = install_dir()?;
    let mut result = Ok(());
    for part in &[ARM64, X64, X86] {
        let dll = dir.join(part.dir).join(DLL);
        if dll.exists() {
            result = result.and(regsvr32(part.system, &dll, true));
        }
        result = result.and(remove_files(&dir, part));
    }
    let note = task::remove().err().map(|_| task::NOT_REMOVED.into());
    result = result.and(shortcut::remove());
    result = result.and(retire(&dir.join(SETTINGS)));
    // Còn phần chưa gỡ được thì để lại mục gỡ cài đặt và chương trình gỡ, để người dùng gỡ lại được.
    result?;
    delete_tree(HKEY_LOCAL_MACHINE, UNINSTALL_KEY)?;
    // Chính chương trình này thường đang chạy từ đây: đổi tên và hẹn xoá.
    retire(&dir.join(SETUP))?;
    if fs::remove_dir(&dir).is_err() && dir.exists() {
        delete_at_reboot(&dir);
    }
    Ok(note)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let name = format!("phimmoc-{name}-{}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_file_held_for_a_moment_is_still_replaced() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = temp("giu");
        let path = dir.join("a.dll");
        fs::write(&path, b"cu").unwrap();
        // Không cho ai đổi tên hay xoá, như phần mềm diệt virus đang quét.
        let held = fs::OpenOptions::new().read(true).share_mode(1).open(&path);
        assert!(held.is_ok());
        let scan = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            drop(held);
        });
        assert_eq!(place(&[(path.clone(), b"moi")], &rename_patiently), Ok(()));
        assert!(scan.join().is_ok());
        assert_eq!(fs::read(&path).unwrap(), b"moi");
        assert_eq!(names(&dir), ["a.dll"]);
        let _ = fs::remove_dir_all(&dir);
    }

    /// Cài đè mà hỏng ở bất kỳ bước đổi tên nào thì mọi file cũ còn nguyên, không sót file lạ.
    #[test]
    fn a_failed_upgrade_keeps_every_old_file() {
        let dir = temp("hong");
        let (x64, x86) = (dir.join("x64.dll"), dir.join("x86.dll"));
        let added = dir.join("them.exe");
        let files: [(PathBuf, &[u8]); 3] = [
            (x64.clone(), b"moi 64"),
            (x86.clone(), b"moi 86"),
            (added.clone(), b"moi"),
        ];
        // Hai file có bản cũ cần hai lần đổi tên, file chưa có cần một.
        for broken in 0..5 {
            fs::write(&x64, b"cu 64").unwrap();
            fs::write(&x86, b"cu 86").unwrap();
            let step = std::cell::Cell::new(0);
            let result = place(&files, &|from, to| {
                if step.replace(step.get() + 1) == broken {
                    return Err(std::io::ErrorKind::PermissionDenied.into());
                }
                fs::rename(from, to)
            });
            assert!(result.is_err(), "bước {broken}");
            assert_eq!(fs::read(&x64).unwrap(), b"cu 64", "bước {broken}");
            assert_eq!(fs::read(&x86).unwrap(), b"cu 86", "bước {broken}");
            assert_eq!(names(&dir), ["x64.dll", "x86.dll"], "bước {broken}");
        }
        assert_eq!(place(&files, &|from, to| fs::rename(from, to)), Ok(()));
        assert_eq!(fs::read(&x86).unwrap(), b"moi 86");
        assert_eq!(names(&dir), ["them.exe", "x64.dll", "x86.dll"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn versions_compare_by_number_not_by_text() {
        assert_eq!(compare("0.2.0", "0.10.0"), Age::Older);
        assert_eq!(compare("0.2.0", "0.2.0"), Age::Same);
        assert_eq!(compare("1.0.0", "0.9.9"), Age::Newer);
    }
}
