//! Lời hứa trong README: chữ người dùng gõ không được lưu lại ở đâu cả.
//!
//! Một tiến trình riêng (`phimmoc-e2e dau-vet`) gõ vài câu có từ không thể gặp ở chỗ khác, trong lúc ghi
//! vết đang bật, rồi đổi V/E, chữa câu. Nó thoát thì tìm các từ đó trong registry, tệp ghi
//! vết và thư mục tạm. Thư mục dữ liệu và thư mục tạm của tiến trình đó là một thư mục mới, nên thấy cả
//! tệp lạ mà bộ gõ lỡ tạo.

use std::path::Path;

use phimmoc_config::registry::{get_string, set_dword, subkeys, value_names};
use windows::Win32::System::Registry::RRF_RT_ANY;

use super::*;

const COMMAND: &str = "dau-vet";
/// Câu gõ vào ô, câu nào `true` thì gõ ở chế độ tiếng Anh. Có từ thường, từ sai chính tả, từ tiếng Anh, thứ
/// giống mật khẩu, câu Việt quên đổi sang V.
const TYPED: [(&str, bool); 5] = [
    ("Khuyuj ngueechj ngoacj quyeechs ", false),
    ("em veef nghix ngowi zwkqvjxh7 choangws ", false),
    ("The qworplbrint and vexthunkly ", false),
    ("Mk9#wqzptrx@vobimat ", false),
    ("hoom nay ddi khueechs truowngr ", true),
];
/// Giá trị được phép có ngay trong khoá của Phím Mộc. Thêm một giá trị là thêm một thứ bị giữ lại: phải
/// khai ở đây.
const OWN_VALUES: [&str; 4] = [
    phimmoc_config::FAULTS,
    "PreviousLayoutHotkey",
    "PreviousStartup",
    "HiddenKeyboards",
];
const CONFIG_VALUES: [&str; 14] = [
    phimmoc_config::INPUT_METHOD,
    phimmoc_config::OLD_TONE_STYLE,
    phimmoc_config::SPELL_CHECK,
    phimmoc_config::FIX_SPELLING,
    phimmoc_config::CAPITALIZE,
    phimmoc_config::BRACKET_VOWELS,
    phimmoc_config::QUICK_CONSONANTS,
    phimmoc_config::ESC_UNDOES_MARKS,
    phimmoc_config::USE_MACROS,
    phimmoc_config::TWICE_RESCUES,
    phimmoc_config::SHOW_MODE_AT_CARET,
    phimmoc_config::TOGGLE_KEY,
    phimmoc_config::VIETNAMESE_IN_PASSWORD,
    "Trace",
];

/// Phần chạy trong tiến trình riêng: gõ rồi in ra chữ hiện trong ô.
pub(crate) fn type_marks() -> ExitCode {
    let run = || -> Result<String> {
        let mut host = Host::new()?;
        bring_to_front(host.main);
        host.switch_language()?;
        host.switch_to(0);
        let mut shown = String::new();
        for (text, english) in TYPED {
            if english {
                host.press(Key::Toggle);
            }
            for key in keys_of(text) {
                host.press(key);
            }
            shown += &host.text(0);
            // Hai lần liền: chữa câu, rồi chế độ mới được nhớ cho ứng dụng.
            host.press(Key::Toggle);
            host.press(Key::Toggle);
            wait_pumping(50);
            shown += &host.text(0);
        }
        host.press(Key::Toggle);
        wait_pumping(300);
        Ok(shown)
    };
    match run() {
        Ok(shown) => {
            println!("{shown}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

/// Đang chạy với khoá cài đặt riêng của bộ kiểm thử.
pub(crate) fn check() -> ExitCode {
    let dir = std::env::temp_dir().join(format!("phimmoc-dau-vet-{}", std::process::id()));
    let faults = run(&dir).unwrap_or_else(|e| vec![e]);
    let _ = std::fs::remove_dir_all(&dir);
    for fault in &faults {
        println!("SAI [dấu vết] {fault}");
    }
    if faults.is_empty() {
        println!("[dấu vết] chữ đã gõ không nằm lại ở đâu");
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn run(dir: &Path) -> std::result::Result<Vec<String>, String> {
    let key = test_settings_key();
    let config = format!(r"{key}\Config");
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    set_dword(HKEY_CURRENT_USER, &config, "Trace", 1)?;
    phimmoc_config::save(phimmoc_config::rescue_setting(true))?;

    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut child = std::process::Command::new(exe);
    child.arg(COMMAND);
    for name in ["LOCALAPPDATA", "TEMP", "TMP"] {
        child.env(name, dir);
    }
    let out = child.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!(
            "không gõ được: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    let shown = String::from_utf8_lossy(&out.stdout).into_owned();
    if !["nguệch", "nghỉ", "khueechs", "khuếch"]
        .iter()
        .all(|w| shown.contains(w))
    {
        return Err(format!("bộ gõ không chạy, ô có: {shown:?}"));
    }

    let mut marks: Vec<String> = TYPED
        .iter()
        .flat_map(|(text, _)| text.split(' '))
        .chain(shown.split_whitespace())
        .filter(|w| w.chars().count() >= 5)
        .map(str::to_lowercase)
        .collect();
    marks.sort();
    marks.dedup();

    let mut places = vec![
        ("registry của lượt thử".to_owned(), registry(&key)),
        // Khoá thật: một ứng dụng khác hay chính bộ kiểm thử cũng không được ghi vào đó.
        (
            "HKCU\\Software\\PhimMoc".to_owned(),
            registry(phimmoc_config::DEFAULT_KEY),
        ),
    ];
    files(dir, &mut places);

    // Tìm được thứ chắc chắn có thì việc không tìm thấy dấu vết mới có nghĩa.
    let has = |at: usize, what: &str| places.get(at).is_some_and(|(_, text)| text.contains(what));
    let mut faults = Vec::new();
    if !has(0, &own_exe_name()) {
        faults.push("không đọc được registry của lượt thử".to_owned());
    }
    if !(2..places.len()).any(|at| has(at, "activateex") && has(at, "chữa câu: some(true)")) {
        faults.push("tệp ghi vết không có hoặc thiếu việc chữa câu".to_owned());
    }
    for (place, text) in &places {
        for mark in marks.iter().filter(|m| text.contains(m.as_str())) {
            faults.push(format!("chữ đã gõ {mark:?} nằm trong {place}"));
        }
    }
    for key in [key.as_str(), phimmoc_config::DEFAULT_KEY] {
        faults.extend(undeclared(key));
    }
    Ok(faults)
}

fn undeclared(key: &str) -> Vec<String> {
    let extra = |sub: &str, allowed: &[&str]| -> Vec<String> {
        let key = format!("{key}{sub}");
        value_names(HKEY_CURRENT_USER, &key)
            .into_iter()
            .filter(|name| !allowed.contains(&name.trim_end_matches("-debug")))
            .map(|name| format!(r"giá trị chưa khai: {key}\{name}"))
            .collect()
    };
    // `Apps`: khoá rỗng của bản 0.x, còn lại trên máy đã dùng từ hồi đó. Không bản nào sau đó ghi nó.
    let known = |name: &String| {
        ["Config", "Macros", "Modes", "Output", "Capitals"].contains(&name.as_str())
            || name.starts_with("E2E-")
            || (name == "Apps" && key == phimmoc_config::DEFAULT_KEY)
    };
    let mut found = extra("", &OWN_VALUES);
    if key == phimmoc_config::DEFAULT_KEY {
        // Máy đang cài bản tới 2.1.0 thì chính bản đó ghi. `sandbox-inside.ps1` kiểm trên máy sạch.
        found.retain(|f| {
            let old = ["LastSignIn", "LastUnlock", "LastKeyboard"]
                .iter()
                .any(|name| f.ends_with(name));
            if old {
                println!("[dấu vết] của bản 2.1.0 trở về trước: {f}");
            }
            !old
        });
    }
    found.extend(extra(r"\Config", &CONFIG_VALUES));
    found.extend(
        subkeys(HKEY_CURRENT_USER, key)
            .into_iter()
            .filter(|name| !known(name))
            .map(|name| format!(r"khoá chưa khai: {key}\{name}")),
    );
    found
}

/// Mọi tên và mọi giá trị trong khoá, chữ thường.
fn registry(key: &str) -> String {
    let mut all = String::new();
    for name in value_names(HKEY_CURRENT_USER, key) {
        all += &format!("{name}\n");
        all += &get_string(HKEY_CURRENT_USER, key, &name).unwrap_or_default();
        all += &readable(&raw_value(key, &name));
    }
    for sub in subkeys(HKEY_CURRENT_USER, key) {
        all += &format!("{sub}\n{}", registry(&format!(r"{key}\{sub}")));
    }
    all.to_lowercase()
}

fn raw_value(key: &str, name: &str) -> Vec<u8> {
    let (key, name) = (
        windows_core::HSTRING::from(key),
        windows_core::HSTRING::from(name),
    );
    let mut data = vec![0u8; 1 << 16];
    let mut size = data.len() as u32;
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &key,
            &name,
            RRF_RT_ANY,
            None,
            Some(data.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    data.truncate(if read.is_ok() { size as usize } else { 0 });
    data
}

fn files(dir: &Path, places: &mut Vec<(String, String)>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            files(&path, places);
        } else {
            let text = readable(&std::fs::read(&path).unwrap_or_default());
            let name = path.display().to_string();
            places.push((name.clone(), format!("{name}\n{text}").to_lowercase()));
        }
    }
}

/// Các byte này đọc theo UTF-8, rồi theo UTF-16 từ byte chẵn và từ byte lẻ.
fn readable(bytes: &[u8]) -> String {
    let wide = |bytes: &[u8]| {
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_le_bytes(*b))
            .collect();
        String::from_utf16_lossy(&units)
    };
    format!(
        "{}\n{}\n{}\n",
        String::from_utf8_lossy(bytes),
        wide(bytes),
        wide(bytes.get(1..).unwrap_or_default())
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_readme_names_everything_that_is_kept() {
        let readme = include_str!("../../../README.md");
        for name in super::OWN_VALUES.iter().chain(&super::CONFIG_VALUES) {
            assert!(
                readme.contains(&format!("`{name}`")),
                "README chưa nói tới {name}"
            );
        }
    }
}
