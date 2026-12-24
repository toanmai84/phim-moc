//! Giữ dữ liệu chỉ dùng trên một luồng (apartment STA) bên trong đối tượng COM.
//!
//! `windows-rs` yêu cầu đối tượng COM là `Send + Sync`, nhưng interface TSF
//! (`ITfContext`, `ITfComposition`…) gắn với luồng STA tạo ra chúng. TSF luôn gọi
//! text service trên đúng luồng đó. [`ThreadBound`] bảo đảm điều này lúc chạy:
//! - chỉ luồng chủ mới lấy được tham chiếu, luồng khác nhận `RPC_E_WRONG_THREAD`;
//! - nếu bị huỷ trên luồng khác thì bỏ qua (leak) thay vì giải phóng interface COM
//!   sai apartment, vì việc đó có thể làm crash ứng dụng.

use std::cell::Cell;
use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicU64, Ordering};

use windows::Win32::Foundation::RPC_E_WRONG_THREAD;
use windows::core::Result;

/// Số riêng của luồng, không bao giờ cấp lại cho luồng khác. Không dùng `thread::current()`:
/// ứng dụng có thể thả đối tượng lúc luồng đang kết thúc, khi Rust đã dọn dữ liệu của luồng,
/// và lúc đó `thread::current()` được phép panic (panic trong `Release` là sập ứng dụng).
/// Ô nhớ này không có hàm huỷ nên đọc được tới tận lúc luồng biến mất.
fn thread_number() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    thread_local! {
        static NUMBER: Cell<u64> = const { Cell::new(0) };
    }
    NUMBER.with(|n| {
        if n.get() == 0 {
            n.set(NEXT.fetch_add(1, Ordering::Relaxed));
        }
        n.get()
    })
}

pub(crate) struct ThreadBound<T> {
    owner: u64,
    value: ManuallyDrop<T>,
}

// SAFETY: giá trị bên trong chỉ được truy cập (kể cả huỷ) trên luồng chủ;
// mọi luồng khác chỉ thấy lỗi, nên không có truy cập đồng thời hay chuyển luồng thật sự.
unsafe impl<T> Send for ThreadBound<T> {}
// SAFETY: như trên, `get` từ chối mọi luồng không phải luồng chủ.
unsafe impl<T> Sync for ThreadBound<T> {}

impl<T> ThreadBound<T> {
    pub fn new(value: T) -> Self {
        Self {
            owner: thread_number(),
            value: ManuallyDrop::new(value),
        }
    }

    pub fn get(&self) -> Result<&T> {
        if thread_number() == self.owner {
            Ok(&self.value)
        } else {
            Err(RPC_E_WRONG_THREAD.into())
        }
    }
}

impl<T> Drop for ThreadBound<T> {
    fn drop(&mut self) {
        if thread_number() == self.owner {
            // SAFETY: chỉ huỷ một lần, trên luồng chủ.
            unsafe { ManuallyDrop::drop(&mut self.value) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_threads_are_refused() {
        let bound = std::sync::Arc::new(ThreadBound::new(5));
        assert_eq!(bound.get().ok(), Some(&5));
        let other = bound.clone();
        let refused = std::thread::spawn(move || other.get().is_err())
            .join()
            .unwrap_or(false);
        assert!(refused);
    }
}
