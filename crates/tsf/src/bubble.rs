//! Phím gỗ V/E hiện thoáng qua ngay dưới con trỏ mỗi khi người dùng bấm phím đổi chế độ, để khỏi phải liếc
//! xuống taskbar.
//!
//! Chỉ hiện khi biết chắc con trỏ nhập chữ ở đâu, nên game, trình phát video… không bao giờ thấy nó. Cửa sổ
//! này không nhận focus, không nhận chuột, và tự mất sau chưa tới một giây.

use std::cell::{Cell, RefCell};
use std::mem::ManuallyDrop;
use std::rc::{Rc, Weak};

use windows::Win32::Foundation::{HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, ClientToScreen,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetMonitorInfoW,
    HBITMAP, HDC, HGDIOBJ, IntersectRect, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect,
    SelectObject,
};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT, GetDpiForWindow, GetWindowDpiAwarenessContext,
    SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::TextServices::{
    ITfContext, ITfEditSession, ITfEditSession_Impl, TF_CONTEXT_EDIT_CONTEXT_FLAGS,
    TF_DEFAULT_SELECTION, TF_ES_READ, TF_ES_SYNC, TF_SELECTION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GA_ROOT, GUITHREADINFO, GetAncestor, GetGUIThreadInfo,
    GetWindowRect, KillTimer, SW_SHOWNOACTIVATE, SetTimer, ShowWindow, ULW_ALPHA,
    UpdateLayeredWindow, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
    WS_POPUP,
};
use windows::core::{BOOL, Result, implement, w};

use crate::guard;
use crate::icon::bubble_pixels;
use crate::service::{Shared, State, belongs_here, focused_context, is_emulated};
use crate::thread::ThreadBound;
use crate::trace::trace;

/// Chờ ứng dụng xếp lại chữ vừa chốt rồi mới hỏi con trỏ ở đâu.
const SETTLE_MS: u32 = 30;
/// Đứng yên bao lâu trước khi mờ dần.
const STAY_MS: u32 = 700;
const FADE_MS: u32 = 30;
/// Độ đậm ở mỗi bước mờ dần.
const FADE: [u8; 5] = [210, 160, 110, 65, 25];
/// Cạnh của phím ở màn hình không phóng to.
const SIDE: i32 = 26;
/// Khoảng cách tới con trỏ.
const GAP: i32 = 4;

struct Bubble {
    timer: usize,
    /// Chưa hiện, hoặc cửa sổ đang hiện và số bước đã mờ.
    window: Option<HWND>,
    faded: usize,
    /// Không giữ `state` sống: luồng có thể kết thúc trước khi hết giờ.
    state: Weak<RefCell<State>>,
}

impl Drop for Bubble {
    fn drop(&mut self) {
        unsafe {
            let _ = KillTimer(None, self.timer);
            if let Some(window) = self.window {
                // Cửa sổ chủ vừa đóng thì nó cũng đã mất theo.
                let _ = DestroyWindow(window);
            }
        }
    }
}

thread_local! {
    /// `ManuallyDrop`: luồng hay ứng dụng kết thúc lúc phím gỗ đang hiện thì Windows tự dọn cửa sổ và hẹn giờ. Khi
    /// đó DLL đang được gỡ, tự mình gọi `DestroyWindow` có thể làm treo ứng dụng.
    static SHOWN: RefCell<ManuallyDrop<Option<Bubble>>> =
        const { RefCell::new(ManuallyDrop::new(None)) };
}

fn swap(new: Option<Bubble>) -> Option<Bubble> {
    let old = SHOWN.try_with(|shown| {
        let mut shown = shown.try_borrow_mut().ok()?;
        ManuallyDrop::into_inner(std::mem::replace(&mut *shown, ManuallyDrop::new(new)))
    });
    old.ok().flatten()
}

/// Bỏ phím gỗ đang hiện, nếu có.
pub(crate) fn hide() {
    // Huỷ cửa sổ sau khi đã trả `borrow`: việc huỷ có thể gọi ngược vào ứng dụng.
    drop(swap(None));
}

/// Hẹn hiện chế độ hiện tại cạnh con trỏ.
pub(crate) fn show(state: &Shared) {
    hide();
    start(Bubble {
        timer: 0,
        window: None,
        faded: 0,
        state: Rc::downgrade(state),
    });
}

/// Hẹn giờ cho bước tiếp theo.
fn start(mut bubble: Bubble) {
    let wait = match (bubble.window, bubble.faded) {
        (None, _) => SETTLE_MS,
        (_, 0) => STAY_MS,
        _ => FADE_MS,
    };
    bubble.timer = unsafe { SetTimer(None, 0, wait, Some(tick)) };
    if bubble.timer != 0 {
        drop(swap(Some(bubble)));
    }
}

unsafe extern "system" fn tick(_window: HWND, _message: u32, id: usize, _time: u32) {
    let _ = guard(|| {
        let _ = unsafe { KillTimer(None, id) };
        let Some(mut bubble) = swap(None) else {
            return Ok(());
        };
        if bubble.timer != id {
            drop(swap(Some(bubble)));
            return Ok(());
        }
        match bubble.window {
            None => {
                let Some(state) = bubble.state.upgrade() else {
                    return Ok(());
                };
                bubble.window = open(&state);
                if bubble.window.is_some() {
                    start(bubble);
                }
            }
            Some(window) => {
                let Some(&alpha) = FADE.get(bubble.faded) else {
                    return Ok(());
                };
                let blend = blend(alpha);
                let faded = unsafe {
                    UpdateLayeredWindow(
                        window,
                        None,
                        None,
                        None,
                        None,
                        None,
                        Default::default(),
                        Some(&blend),
                        ULW_ALPHA,
                    )
                };
                if faded.is_ok() {
                    bubble.faded += 1;
                    start(bubble);
                }
            }
        }
        Ok(())
    });
}

fn blend(alpha: u8) -> BLENDFUNCTION {
    BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: alpha,
        AlphaFormat: AC_SRC_ALPHA as u8,
    }
}

/// Dùng cùng đơn vị toạ độ với cửa sổ của ứng dụng trong lúc đặt chỗ.
struct SameUnits(DPI_AWARENESS_CONTEXT);

impl SameUnits {
    fn new(window: HWND) -> Self {
        Self(unsafe { SetThreadDpiAwarenessContext(GetWindowDpiAwarenessContext(window)) })
    }
}

impl Drop for SameUnits {
    fn drop(&mut self) {
        // Rỗng nghĩa là lúc đầu không đổi được.
        if !self.0.0.is_null() {
            unsafe { SetThreadDpiAwarenessContext(self.0) };
        }
    }
}

/// Hiện phím gỗ cạnh con trỏ. `None`: không biết con trỏ ở đâu.
fn open(state: &Shared) -> Option<HWND> {
    let info = thread_info()?;
    let owner = unsafe { GetAncestor(info.hwndFocus, GA_ROOT) };
    if owner.is_invalid() {
        return None;
    }
    let english = state.borrow().english;
    let _same = SameUnits::new(owner);
    let caret = caret(state, &info).filter(|caret| is_inside(caret, owner))?;
    let dpi = unsafe { GetDpiForWindow(owner) }.max(96) as i32;
    let scale = |length: i32| length * dpi / 96;
    let side = scale(SIDE);
    let at = place(&caret, side, scale(GAP), &screen(&caret)?);
    let picture = Picture::new(&bubble_pixels(english, side as usize), side)?;
    unsafe {
        let window = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            w!("Static"),
            None,
            WS_POPUP,
            at.x,
            at.y,
            side,
            side,
            // Luôn nằm trên cửa sổ của ứng dụng, kể cả khi cửa sổ đó luôn nằm trên cùng.
            Some(owner),
            None,
            None,
            None,
        )
        .ok()?;
        let size = SIZE { cx: side, cy: side };
        let drawn = UpdateLayeredWindow(
            window,
            None,
            Some(&at),
            Some(&size),
            Some(picture.dc),
            Some(&POINT::default()),
            Default::default(),
            Some(&blend(255)),
            ULW_ALPHA,
        );
        if drawn.is_err() {
            let _ = DestroyWindow(window);
            return None;
        }
        let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
        trace!("phím gỗ {} tại {},{}", u8::from(english), at.x, at.y);
        Some(window)
    }
}

fn thread_info() -> Option<GUITHREADINFO> {
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    unsafe { GetGUIThreadInfo(GetCurrentThreadId(), &mut info) }.ok()?;
    Some(info)
}

/// Con trỏ nhập chữ trên màn hình: hỏi ô nhập, không được thì hỏi Windows.
fn caret(state: &Shared, info: &GUITHREADINFO) -> Option<RECT> {
    let ctx = focused_context(state);
    let asked = ctx.filter(|ctx| !is_emulated(ctx)).and_then(|ctx| {
        let found = Rc::new(Cell::new(None));
        let session: ITfEditSession = CaretPlace {
            inner: ThreadBound::new((ctx.clone(), found.clone())),
        }
        .into();
        let flags = TF_CONTEXT_EDIT_CONTEXT_FLAGS(TF_ES_SYNC.0 | TF_ES_READ.0);
        let tid = state.borrow().client_id;
        let _ = unsafe { ctx.RequestEditSession(tid, &session, flags) };
        found.get()
    });
    asked.or_else(|| {
        if !belongs_here(info.hwndCaret) {
            return None;
        }
        let place = info.rcCaret;
        let mut corners = [(place.left, place.top), (place.right, place.bottom)];
        for (x, y) in &mut corners {
            let mut point = POINT { x: *x, y: *y };
            if !unsafe { ClientToScreen(info.hwndCaret, &mut point) }.as_bool() {
                return None;
            }
            (*x, *y) = (point.x, point.y);
        }
        let [(left, top), (right, bottom)] = corners;
        (bottom > top).then_some(RECT {
            left,
            top,
            right,
            bottom,
        })
    })
}

#[implement(ITfEditSession)]
struct CaretPlace {
    inner: ThreadBound<(ITfContext, Rc<Cell<Option<RECT>>>)>,
}

impl ITfEditSession_Impl for CaretPlace_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        guard(|| {
            let (ctx, found) = self.inner.get()?;
            let mut selection = [TF_SELECTION::default()];
            let mut fetched = 0u32;
            unsafe { ctx.GetSelection(ec, TF_DEFAULT_SELECTION, &mut selection, &mut fetched)? };
            let [first] = selection;
            let Some(range) = ManuallyDrop::into_inner(first.range) else {
                return Ok(());
            };
            let (mut place, mut clipped) = (RECT::default(), BOOL::default());
            unsafe {
                let view = ctx.GetActiveView()?;
                view.GetTextExt(ec, &range, &mut place, &mut clipped)?;
            }
            found.set((place.bottom > place.top).then_some(place));
            Ok(())
        })
    }
}

/// Con trỏ nằm trong cửa sổ: ô nhập có thể đã cuộn đi mất, hoặc ứng dụng trả lời bừa.
fn is_inside(caret: &RECT, window: HWND) -> bool {
    let mut area = RECT::default();
    if unsafe { GetWindowRect(window, &mut area) }.is_err() {
        return false;
    }
    let caret = RECT {
        right: caret.right.max(caret.left + 1),
        ..*caret
    };
    let mut both = RECT::default();
    unsafe { IntersectRect(&mut both, &caret, &area) }.as_bool()
}

/// Phần màn hình dùng được, không kể taskbar.
fn screen(near: &RECT) -> Option<RECT> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let monitor = unsafe { MonitorFromRect(near, MONITOR_DEFAULTTONEAREST) };
    let known = unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool();
    known.then_some(info.rcWork)
}

/// Ngay dưới con trỏ, hết chỗ thì ở trên.
fn place(caret: &RECT, side: i32, gap: i32, screen: &RECT) -> POINT {
    let below = caret.bottom + gap;
    let y = if below + side <= screen.bottom {
        below
    } else {
        caret.top - gap - side
    };
    let x = (caret.right + gap).min(screen.right - side);
    POINT {
        x: x.max(screen.left),
        y: y.max(screen.top),
    }
}

/// Hình đã nhân sẵn độ trong suốt, như `UpdateLayeredWindow` cần.
struct Picture {
    dc: HDC,
    bitmap: HBITMAP,
    before: HGDIOBJ,
}

impl Picture {
    fn new(pixels: &[u32], side: i32) -> Option<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: side,
                // Âm: hàng trên cùng trước.
                biHeight: -side,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let dc = CreateCompatibleDC(None);
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0);
            let Some(bitmap) = bitmap.ok().filter(|_| !bits.is_null()) else {
                let _ = DeleteDC(dc);
                return None;
            };
            let count = pixels.len().min((side * side) as usize);
            // SAFETY: Windows vừa cấp `side * side` điểm ảnh 32 bit ở `bits`.
            let place = std::slice::from_raw_parts_mut(bits.cast::<u32>(), count);
            for (place, pixel) in place.iter_mut().zip(pixels) {
                *place = premultiplied(*pixel);
            }
            let before = SelectObject(dc, bitmap.into());
            Some(Self { dc, bitmap, before })
        }
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.before);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

fn premultiplied(pixel: u32) -> u32 {
    let alpha = pixel >> 24;
    [16, 8, 0].iter().fold(alpha << 24, |sum, shift| {
        let part = (pixel >> shift) & 0xFF;
        sum | (((part * alpha + 127) / 255) << shift)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn it_sits_below_the_caret_and_stays_on_the_screen() {
        let screen = rect(-1920, 0, 0, 1040);
        let at = |caret| {
            let at = place(&caret, 26, 4, &screen);
            (at.x, at.y)
        };
        assert_eq!(at(rect(-900, 100, -899, 120)), (-895, 124));
        // Sát đáy thì lên trên, sát mép thì lùi vào.
        assert_eq!(at(rect(-900, 1010, -899, 1030)), (-895, 980));
        assert_eq!(at(rect(-5, 100, -4, 120)), (-26, 124));
        assert_eq!(at(rect(-2000, 100, -1999, 120)), (-1920, 124));
    }

    #[test]
    fn clear_pixels_carry_no_color() {
        assert_eq!(premultiplied(0x00FF_FFFF), 0);
        assert_eq!(premultiplied(0xFF12_3456), 0xFF12_3456);
        assert_eq!(premultiplied(0x80FF_0080), 0x8080_0040);
    }
}
