//! Đọc/ghi registry gọn.

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, FILETIME, WIN32_ERROR};
use windows::Win32::System::Registry::{
    HKEY, KEY_READ, REG_DWORD, REG_ROUTINE_FLAGS, REG_SZ, RRF_RT_REG_DWORD, RRF_RT_REG_MULTI_SZ,
    RRF_RT_REG_SZ, RegCloseKey, RegDeleteKeyValueW, RegDeleteTreeW, RegEnumKeyExW, RegEnumValueW,
    RegGetValueW, RegOpenKeyExW, RegQueryInfoKeyW, RegSetKeyValueW,
};
use windows::core::{HSTRING, PWSTR};

use crate::Result;

fn check(err: WIN32_ERROR, what: &str) -> Result<()> {
    err.ok().map_err(|e| format!("{what}: {e}"))
}

pub fn set_string(root: HKEY, key: &str, name: &str, value: &str) -> Result<()> {
    let data = HSTRING::from(value);
    let bytes = (data.len() + 1) * 2;
    check(
        unsafe {
            RegSetKeyValueW(
                root,
                &HSTRING::from(key),
                &HSTRING::from(name),
                REG_SZ.0,
                Some(data.as_ptr().cast()),
                bytes as u32,
            )
        },
        &format!("Không ghi được registry {key}\\{name}"),
    )
}

pub fn set_dword(root: HKEY, key: &str, name: &str, value: u32) -> Result<()> {
    check(
        unsafe {
            RegSetKeyValueW(
                root,
                &HSTRING::from(key),
                &HSTRING::from(name),
                REG_DWORD.0,
                Some((&raw const value).cast()),
                4,
            )
        },
        &format!("Không ghi được registry {key}\\{name}"),
    )
}

pub fn get_dword(root: HKEY, key: &str, name: &str) -> Option<u32> {
    let mut value = 0u32;
    let mut size = 4u32;
    let err = unsafe {
        RegGetValueW(
            root,
            &HSTRING::from(key),
            &HSTRING::from(name),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut size),
        )
    };
    err.is_ok().then_some(value)
}

/// Một khoá mở sẵn để đọc nhiều giá trị: mở khoá tốn hơn đọc nhiều, nhất là trong ứng dụng đóng gói.
pub struct Key(HKEY);

impl Key {
    pub fn open(root: HKEY, key: &str) -> Option<Self> {
        let mut handle = HKEY::default();
        let err = unsafe { RegOpenKeyExW(root, &HSTRING::from(key), None, KEY_READ, &mut handle) };
        err.is_ok().then_some(Self(handle))
    }

    pub fn dword(&self, name: &str) -> Option<u32> {
        get_dword(self.0, "", name)
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

/// Chuỗi dài bao nhiêu cũng được; không có thì `None`.
pub fn get_string(root: HKEY, key: &str, name: &str) -> Option<String> {
    first_string(root, key, name, RRF_RT_REG_SZ)
}

/// Mục đầu tiên của một giá trị dạng danh sách (REG_MULTI_SZ).
pub fn get_first(root: HKEY, key: &str, name: &str) -> Option<String> {
    first_string(root, key, name, RRF_RT_REG_MULTI_SZ)
}

fn first_string(root: HKEY, key: &str, name: &str, kind: REG_ROUTINE_FLAGS) -> Option<String> {
    let (key, name) = (HSTRING::from(key), HSTRING::from(name));
    let query = |data: Option<*mut std::ffi::c_void>, size: &mut u32| unsafe {
        RegGetValueW(root, &key, &name, kind, None, data, Some(size)).is_ok()
    };
    let mut size = 0u32;
    if !query(None, &mut size) {
        return None;
    }
    // Windows tính cả ký tự kết thúc; chừa thêm một ký tự cho chuỗi thiếu ký tự này.
    let mut buf = vec![0u16; size as usize / 2 + 1];
    size = (buf.len() * 2) as u32;
    query(Some(buf.as_mut_ptr().cast()), &mut size).then(|| {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(buf.get(..len).unwrap_or_default())
    })
}

/// Lần sửa gần nhất của khoá (đơn vị 100 ns); khoá không có thì `None`.
pub fn last_write(root: HKEY, key: &str) -> Option<u64> {
    let mut handle = HKEY::default();
    let mut time = FILETIME::default();
    unsafe {
        RegOpenKeyExW(root, &HSTRING::from(key), None, KEY_READ, &mut handle)
            .ok()
            .ok()?;
        let err = RegQueryInfoKeyW(
            handle,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            Some(&mut time),
        );
        let _ = RegCloseKey(handle);
        err.ok().ok()?;
    }
    Some(u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime))
}

/// Xoá một giá trị; vốn không có thì coi như xong.
pub fn delete_value(root: HKEY, key: &str, name: &str) -> Result<()> {
    match unsafe { RegDeleteKeyValueW(root, &HSTRING::from(key), &HSTRING::from(name)) } {
        ERROR_FILE_NOT_FOUND => Ok(()),
        err => check(err, &format!("Không xoá được registry {key}\\{name}")),
    }
}

/// Xoá cả khoá; vốn không có thì coi như xong.
pub fn delete_tree(root: HKEY, key: &str) -> Result<()> {
    match unsafe { RegDeleteTreeW(root, &HSTRING::from(key)) } {
        ERROR_FILE_NOT_FOUND => Ok(()),
        err => check(err, &format!("Không xoá được registry {key}")),
    }
}

/// Mọi giá trị chữ (tên, nội dung) của khoá, đọc trong một lượt: bảng gõ tắt vài nghìn mục mà mở
/// khoá lại cho từng mục thì ứng dụng khựng nửa giây lúc nhận focus. Mục dài quá mức bảng gõ tắt
/// cho phép thì bỏ qua.
pub fn strings(root: HKEY, key: &str) -> Vec<(String, String)> {
    let mut data = vec![0u16; 2048];
    let mut texts = Vec::new();
    let names = names(root, key, |k, i, name, len| {
        let mut kind = 0u32;
        let mut size = (data.len() * 2) as u32;
        let err = unsafe {
            RegEnumValueW(
                k,
                i,
                Some(name),
                len,
                None,
                Some(&mut kind),
                Some(data.as_mut_ptr().cast()),
                Some(&mut size),
            )
        };
        if err.is_ok() {
            let read = data.get(..size as usize / 2).unwrap_or_default();
            let text = read.split(|&c| c == 0).next().unwrap_or_default();
            texts.push((kind == REG_SZ.0).then(|| String::from_utf16_lossy(text)));
        }
        err
    });
    let pairs = names.into_iter().zip(texts);
    pairs
        .filter_map(|(name, text)| Some((name, text?)))
        .collect()
}

/// Tên các khoá con; khoá không có thì rỗng.
pub fn subkeys(root: HKEY, key: &str) -> Vec<String> {
    names(root, key, |k, i, buf, len| unsafe {
        RegEnumKeyExW(k, i, Some(buf), len, None, None, None, None)
    })
}

/// Tên các giá trị; khoá không có thì rỗng.
pub fn value_names(root: HKEY, key: &str) -> Vec<String> {
    names(root, key, |k, i, buf, len| unsafe {
        RegEnumValueW(k, i, Some(buf), len, None, None, None, None)
    })
}

fn names(
    root: HKEY,
    key: &str,
    mut next: impl FnMut(HKEY, u32, PWSTR, &mut u32) -> WIN32_ERROR,
) -> Vec<String> {
    let mut handle = HKEY::default();
    let mut found = Vec::new();
    let path = HSTRING::from(key);
    if unsafe { RegOpenKeyExW(root, &path, None, KEY_READ, &mut handle) }.is_err() {
        return found;
    }
    for i in 0.. {
        let mut buf = [0u16; 256];
        let mut len = buf.len() as u32;
        match next(handle, i, PWSTR(buf.as_mut_ptr()), &mut len) {
            // Một mục quá dài (sửa tay trong registry) không được che mất các mục sau.
            ERROR_MORE_DATA => continue,
            err if err.is_err() => break,
            _ => {}
        }
        found.push(String::from_utf16_lossy(
            buf.get(..len as usize).unwrap_or_default(),
        ));
    }
    let _ = unsafe { RegCloseKey(handle) };
    found
}
