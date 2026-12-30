//! Cài đặt vừa chọn trong ứng dụng đóng gói mà registry thật chưa có.
//!
//! Ứng dụng đóng gói phải nhờ chương trình khác ghi giúp (xem `launch.rs`), có khi lâu tới cả giây. Ghi ở luồng
//! riêng, còn ở đây nhớ tạm để lúc ứng dụng đọc lại cài đặt vẫn thấy lựa chọn mới. Không ghi được thì lựa chọn
//! còn dùng trong ứng dụng này tới khi đóng, hoặc tới khi cài đặt đó được đổi từ nơi khác.

use std::sync::{Mutex, MutexGuard, PoisonError};

use phimmoc_config::{self as config, Setting};

use crate::trace::trace;
use crate::{guard, pin_dll};

struct Unsaved {
    setting: Setting,
    /// Đã thử ghi mà chưa thấy, lúc đó registry có giá trị này. Về sau registry khác đi thì theo registry.
    failed: Option<Option<u32>>,
}

static UNSAVED: Mutex<Vec<Unsaved>> = Mutex::new(Vec::new());

fn all() -> MutexGuard<'static, Vec<Unsaved>> {
    UNSAVED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Những lựa chọn phải dùng thay cho giá trị trong registry.
pub(crate) fn list() -> Vec<Setting> {
    let mut all = all();
    all.retain(|u| {
        u.failed
            .is_none_or(|seen| seen == config::saved(u.setting.0))
    });
    all.iter().map(|u| u.setting).collect()
}

/// Nhớ `setting` rồi ghi nó ở luồng riêng, lần lượt từng cái. `write` trả về: đã thấy giá trị mới trong registry.
pub(crate) fn save(setting: Setting, write: impl FnOnce(Setting) -> bool + Send + 'static) {
    {
        let mut all = all();
        all.retain(|u| u.setting.0 != setting.0);
        all.push(Unsaved {
            setting,
            failed: None,
        });
    }
    let work = move || {
        static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
        let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
        // Tới lượt mà người dùng đã chọn cái khác thì thôi: ghi sau lựa chọn mới là đè mất nó.
        if all().iter().any(|u| u.setting == setting) {
            let done = guard(|| Ok(write(setting))).unwrap_or(false);
            settle(setting, done);
        }
    };
    // DLL phải còn đó tới khi luồng xong.
    if !pin_dll() || std::thread::Builder::new().spawn(work).is_err() {
        settle(setting, false);
    }
}

fn settle(setting: Setting, done: bool) {
    trace!("lưu cài đặt {}: {done}", setting.0);
    let mut all = all();
    // Trong lúc ghi, người dùng đã chọn cái khác thì để lượt sau lo.
    if let Some(at) = all.iter().position(|u| u.setting == setting) {
        if done {
            all.remove(at);
        } else if let Some(entry) = all.get_mut(at) {
            entry.failed = Some(config::saved(setting.0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    use std::time::{Duration, Instant};

    fn chosen(name: &str) -> Option<u32> {
        list().into_iter().find(|s| s.0 == name).map(|s| s.1)
    }

    fn wait_for(name: &str, value: Option<u32>) -> bool {
        (0..200).any(|_| {
            std::thread::sleep(Duration::from_millis(10));
            chosen(name) == value
        })
    }

    /// Bản 2.2.1 đứng chờ tới 1 giây ở luồng giao diện.
    #[test]
    fn a_slow_write_does_not_hold_the_window_and_the_choice_is_used_at_once() {
        let start = Instant::now();
        save(("ThuCham", 2), |_| {
            std::thread::sleep(Duration::from_millis(700));
            true
        });
        let took = start.elapsed();
        assert!(took < Duration::from_millis(200), "đứng {took:?}");
        assert_eq!(chosen("ThuCham"), Some(2));
        assert!(wait_for("ThuCham", None));
    }

    #[test]
    fn the_last_choice_wins_whatever_finishes_first() {
        let (go, wait) = channel::<()>();
        save(("ThuDoi", 1), move |_| wait.recv().is_ok());
        save(("ThuDoi", 0), |_| {
            std::thread::sleep(Duration::from_millis(300));
            true
        });
        assert_eq!(chosen("ThuDoi"), Some(0));
        assert!(go.send(()).is_ok());
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(
            chosen("ThuDoi"),
            Some(0),
            "lượt trước không được xoá lựa chọn sau"
        );
        assert!(wait_for("ThuDoi", None));
    }

    /// Đổi qua đổi lại trong lúc máy bận: chỉ lựa chọn cuối được ghi, các luồng tới lượt theo thứ tự nào cũng vậy.
    #[test]
    fn choices_already_replaced_are_never_written() {
        let (tell, written) = channel();
        let slow = tell.clone();
        save(("ThuLuot", 9), move |s| {
            std::thread::sleep(Duration::from_millis(300));
            slow.send(s.1).is_ok()
        });
        std::thread::sleep(Duration::from_millis(100));
        for value in [1, 0, 1, 2] {
            let tell = tell.clone();
            save(("ThuLuot", value), move |s| tell.send(s.1).is_ok());
        }
        drop(tell);
        let written: Vec<u32> = written.iter().filter(|&v| v != 9).collect();
        assert_eq!(written, [2]);
        assert!(wait_for("ThuLuot", None));
    }

    /// Không ghi được thì vẫn dùng lựa chọn, cho tới khi registry đổi.
    #[test]
    fn a_choice_that_could_not_be_saved_lasts_until_changed_elsewhere() {
        save(("ThuHong", 1), |_| false);
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(chosen("ThuHong"), Some(1));
        let old = Unsaved {
            setting: ("ThuHong2", 1),
            failed: Some(Some(0)),
        };
        // Registry không có giá trị này, tức đã khác lúc ghi hỏng.
        all().push(old);
        assert_eq!(chosen("ThuHong2"), None);
    }
}
