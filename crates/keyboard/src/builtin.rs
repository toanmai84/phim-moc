//! Ẩn hai bàn phím Telex, VNI có sẵn của Windows khỏi danh sách của người dùng, và trả lại khi gỡ.
//!
//! Chúng cũng hiện "VIE" như Phím Mộc nên hay bị chọn nhầm. Bỏ khỏi danh sách thì Windows không gỡ gì khỏi
//! máy, thêm lại lúc nào cũng được.

use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::core::{HSTRING, PCWSTR};

use phimmoc_config::Result;
use phimmoc_config::registry::{delete_value, get_string, set_string};

use crate::{ILOT_UNINSTALL, InputDll, SETTINGS, current_layouts};

/// Bộ gõ Tiếng Việt có sẵn của Windows; Telex và VNI là hai kiểu của nó.
const WINDOWS_VIETNAMESE: &str = "{C2CB2CF0-AF47-413E-9780-8BC3A3C16068}";
/// Các bàn phím đã ẩn, cách nhau bằng dấu chấm phẩy, dạng `042A:{…}{…}`.
pub(crate) const HIDDEN: &str = "HiddenKeyboards";

/// Danh sách bàn phím của người dùng. Bài thử thay bằng danh sách giả.
pub(crate) trait Keyboards {
    fn listed(&self) -> Vec<String>;
    fn add(&self, id: &str) -> bool;
    fn remove(&self, id: &str) -> bool;
}

impl Keyboards for InputDll {
    fn listed(&self) -> Vec<String> {
        current_layouts()
    }

    fn add(&self, id: &str) -> bool {
        self.install(PCWSTR(HSTRING::from(id).as_ptr()), 0)
    }

    fn remove(&self, id: &str) -> bool {
        self.install(PCWSTR(HSTRING::from(id).as_ptr()), ILOT_UNINSTALL)
    }
}

fn contains(list: &[String], id: &str) -> bool {
    list.iter().any(|other| other.eq_ignore_ascii_case(id))
}

fn is_builtin(id: &str) -> bool {
    id.to_ascii_uppercase().contains(WINDOWS_VIETNAMESE)
}

/// Người dùng đang có bàn phím Telex hay VNI của Windows trong danh sách.
pub fn has_windows_keyboards() -> bool {
    current_layouts().iter().any(|id| is_builtin(id))
}

/// Ẩn chúng, sau khi Phím Mộc đã ở trong danh sách.
pub fn hide_windows_keyboards() -> Result<()> {
    let input = InputDll::load()?;
    let ids: Vec<String> = input
        .listed()
        .into_iter()
        .filter(|k| is_builtin(k))
        .collect();
    hide(SETTINGS, &input, &ids)
}

/// Trả lại các bàn phím đã ẩn. Trả về những cái vừa thêm lại, để [`hide_again`] nếu việc gỡ dừng giữa chừng.
pub(crate) fn show_hidden() -> (Vec<String>, Result<()>) {
    if hidden(SETTINGS).is_empty() {
        return (Vec::new(), Ok(()));
    }
    match InputDll::load() {
        Ok(input) => show(SETTINGS, &input),
        Err(e) => (Vec::new(), Err(e)),
    }
}

pub(crate) fn hide_again(ids: &[String]) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    hide(SETTINGS, &InputDll::load()?, ids)
}

/// Còn bàn phím đã ẩn mà chưa trở lại danh sách.
pub(crate) fn still_hidden() -> bool {
    let listed = current_layouts();
    hidden(SETTINGS).iter().any(|id| !contains(&listed, id))
}

pub(crate) fn hidden(key: &str) -> Vec<String> {
    let saved = get_string(HKEY_CURRENT_USER, key, HIDDEN).unwrap_or_default();
    // Chỉ nhận đúng thứ mình đã ghi.
    let ids = saved.split(';').filter(|id| is_builtin(id));
    ids.map(String::from).collect()
}

fn remember(key: &str, ids: &[String]) -> Result<()> {
    if ids.is_empty() {
        delete_value(HKEY_CURRENT_USER, key, HIDDEN)
    } else {
        set_string(HKEY_CURRENT_USER, key, HIDDEN, &ids.join(";"))
    }
}

fn hide(key: &str, keyboards: &impl Keyboards, ids: &[String]) -> Result<()> {
    let mut saved = hidden(key);
    for id in ids {
        if !contains(&saved, id) {
            saved.push(id.clone());
        }
    }
    // Ghi trước khi ẩn: máy tắt giữa chừng thì lúc gỡ vẫn biết mà trả lại.
    remember(key, &saved)?;
    let failed: Vec<String> = ids
        .iter()
        .filter(|id| !keyboards.remove(id))
        .cloned()
        .collect();
    if failed.is_empty() {
        return Ok(());
    }
    saved.retain(|id| !contains(&failed, id));
    remember(key, &saved)?;
    Err("Windows không ẩn được bàn phím Telex, VNI có sẵn của nó.".into())
}

fn show(key: &str, keyboards: &impl Keyboards) -> (Vec<String>, Result<()>) {
    let listed = keyboards.listed();
    let mut shown = Vec::new();
    let mut result = Ok(());
    // Người dùng đã tự thêm lại thì thôi.
    for id in hidden(key).into_iter().filter(|id| !contains(&listed, id)) {
        if keyboards.add(&id) {
            shown.push(id);
        } else {
            result = Err("Windows không thêm lại được bàn phím Telex, VNI của nó".into());
        }
    }
    (shown, result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use phimmoc_config::registry::delete_tree;
    use std::cell::RefCell;

    const TELEX: &str =
        "042A:{C2CB2CF0-AF47-413E-9780-8BC3A3C16068}{5FB02EC5-0A77-4684-B4FA-DEF8A2195628}";
    const VNI: &str =
        "042a:{c2cb2cf0-af47-413e-9780-8bc3a3c16068}{591ae943-56be-48f6-8966-06b43915cc5a}";
    const OURS: &str =
        "042A:{470C6CE7-9E50-4E89-95AB-87CB722CA34A}{CC34750A-3A0C-4917-9BB6-1A931D30B740}";
    const PLAIN: &str = "042a:0000042a";

    /// Danh sách giả; Windows từ chối mọi thay đổi với bàn phím `stuck`.
    struct Fake {
        list: RefCell<Vec<String>>,
        stuck: &'static str,
    }

    impl Fake {
        fn new(list: &[&str], stuck: &'static str) -> Self {
            let list = RefCell::new(list.iter().map(ToString::to_string).collect());
            Self { list, stuck }
        }

        fn builtin(&self) -> Vec<String> {
            self.listed()
                .into_iter()
                .filter(|k| is_builtin(k))
                .collect()
        }
    }

    impl Keyboards for Fake {
        fn listed(&self) -> Vec<String> {
            self.list.borrow().clone()
        }
        fn add(&self, id: &str) -> bool {
            if id != self.stuck {
                self.list.borrow_mut().push(id.into());
            }
            id != self.stuck
        }
        fn remove(&self, id: &str) -> bool {
            if id != self.stuck {
                self.list.borrow_mut().retain(|k| k != id);
            }
            id != self.stuck
        }
    }

    struct Key(String);

    impl Key {
        fn new(name: &str) -> Self {
            Self(format!(
                r"Software\PhimMocThu-{}-{name}",
                std::process::id()
            ))
        }
    }

    impl Drop for Key {
        fn drop(&mut self) {
            let _ = delete_tree(HKEY_CURRENT_USER, &self.0);
        }
    }

    #[test]
    fn only_telex_and_vni_of_windows_are_hidden_and_come_back() {
        let key = Key::new("an");
        let fake = Fake::new(&["0409:00000409", TELEX, PLAIN, VNI, OURS], "");
        assert_eq!(hide(&key.0, &fake, &fake.builtin()), Ok(()));
        assert_eq!(fake.listed(), ["0409:00000409", PLAIN, OURS]);
        assert_eq!(
            show(&key.0, &fake),
            (vec![TELEX.into(), VNI.into()], Ok(()))
        );
        assert_eq!(fake.listed(), ["0409:00000409", PLAIN, OURS, TELEX, VNI]);
        // Gỡ dừng giữa chừng rồi gỡ lại: không thêm hai lần.
        assert_eq!(show(&key.0, &fake), (vec![], Ok(())));
    }

    /// Nâng cấp mà ẩn thêm cái người dùng vừa thêm lại: vẫn nhớ cái đã ẩn từ trước.
    #[test]
    fn hiding_twice_remembers_both() {
        let key = Key::new("hai-lan");
        let fake = Fake::new(&[TELEX, OURS], "");
        assert_eq!(hide(&key.0, &fake, &fake.builtin()), Ok(()));
        assert!(fake.add(VNI));
        assert_eq!(hide(&key.0, &fake, &fake.builtin()), Ok(()));
        assert_eq!(hidden(&key.0), [TELEX, VNI]);
    }

    #[test]
    fn what_windows_refuses_to_hide_is_not_brought_back() {
        let key = Key::new("khong-an");
        let fake = Fake::new(&[TELEX, VNI, OURS], VNI);
        assert!(hide(&key.0, &fake, &fake.builtin()).is_err());
        assert_eq!(fake.listed(), [VNI, OURS]);
        assert_eq!(hidden(&key.0), [TELEX]);
        // Không ẩn được cái nào thì không ghi gì.
        let key = Key::new("khong-an-gi");
        let fake = Fake::new(&[VNI, OURS], VNI);
        assert!(hide(&key.0, &fake, &fake.builtin()).is_err());
        assert_eq!(get_string(HKEY_CURRENT_USER, &key.0, HIDDEN), None);
    }

    /// Thêm lại không được thì báo lỗi, để lúc gỡ không xoá phần đã nhớ.
    #[test]
    fn a_keyboard_that_does_not_come_back_is_reported() {
        let key = Key::new("khong-tra");
        let fake = Fake::new(&[TELEX, VNI, OURS], "");
        assert_eq!(hide(&key.0, &fake, &fake.builtin()), Ok(()));
        let fake = Fake::new(&[OURS], TELEX);
        let (shown, result) = show(&key.0, &fake);
        assert_eq!(shown, [VNI]);
        assert!(result.is_err());
        assert_eq!(hidden(&key.0), [TELEX, VNI]);
    }
}
