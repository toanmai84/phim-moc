//! Người dùng vừa ngừng tay thì nhìn lại từ vừa ghi.
//!
//! Trang web phá vùng ghép chữ mà Chromium không báo cho TSF (xem `torn` ở [`service`](crate::service)): phải ghi thêm
//! một lần mới thấy từ bị lặp. Nếu đó là phím cuối của từ thì không còn phím nào để thấy, "việt" nằm lại thành
//! "việviệt".

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Instant;

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

use crate::guard;
use crate::late;
use crate::service::{Shared, State, forget_settled, look_again};

/// Đợi bao lâu trước mỗi lần nhìn. Sau lần đầu trình duyệt đã vẽ xong chữ vừa ghi, lâu hơn nữa thì người dùng kịp thấy
/// từ bị lặp. Trang đang khựng thì lần ấy còn sớm quá, nên nhìn thêm hai lần nữa.
const LOOKS_MS: [u32; 3] = [50, 150, 400];
/// Đang chờ trang báo lại chữ để sửa.
const NEXT_MS: u32 = 10;

thread_local! {
    static TIMER: Cell<usize> = const { Cell::new(0) };
    /// Không giữ `state` sống: luồng có thể kết thúc giữa lúc đang hẹn, khi đó không được thả các đối tượng COM.
    static STATE: RefCell<Weak<RefCell<State>>> = const { RefCell::new(Weak::new()) };
    /// Đã nhìn mấy lần.
    static LOOKED: Cell<usize> = const { Cell::new(0) };
    /// Bắt đầu chờ trang báo lại chữ từ lúc nào.
    static SINCE: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// Vừa xử lý xong một phím ở ô của Chromium.
pub(crate) fn start(state: &Shared) {
    let _ = STATE.try_with(|s| s.try_borrow_mut().map(|mut s| *s = Rc::downgrade(state)));
    LOOKED.set(0);
    SINCE.set(None);
    next();
}

fn next() {
    if let Some(ms) = LOOKS_MS.get(LOOKED.get()) {
        wait(*ms);
    }
}

/// Có phím mới: phím ấy tự nhìn lại từ.
pub(crate) fn stop() {
    let id = TIMER.take();
    if id != 0 {
        let _ = unsafe { KillTimer(None, id) };
    }
}

/// Trang chưa báo lại chữ, lát nữa nhìn tiếp. `false`: đã chờ đủ lâu.
pub(crate) fn again() -> bool {
    let since = SINCE.get().unwrap_or_else(Instant::now);
    SINCE.set(Some(since));
    since.elapsed() <= late::BEHIND && wait(NEXT_MS)
}

fn wait(ms: u32) -> bool {
    stop();
    TIMER.set(unsafe { SetTimer(None, 0, ms, Some(tick)) });
    TIMER.get() != 0
}

unsafe extern "system" fn tick(_hwnd: HWND, _msg: u32, id: usize, _time: u32) {
    let _ = guard(|| {
        if TIMER.get() != id {
            let _ = unsafe { KillTimer(None, id) };
            return Ok(());
        }
        stop();
        let state = STATE.with(|s| s.try_borrow().ok().and_then(|s| s.upgrade()));
        let Some(state) = state else { return Ok(()) };
        look_again(&state);
        if TIMER.get() == 0 && SINCE.get().is_none() {
            LOOKED.set(LOOKED.get() + 1);
            next();
            // Nhìn đủ rồi mà không thấy gì lạ: từ vừa chốt đúng là như thế.
            if TIMER.get() == 0 {
                forget_settled(&state);
            }
        }
        Ok(())
    });
}
