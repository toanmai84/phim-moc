//! Biểu tượng V/E: phím gỗ, cùng kiểu với `assets/phimmoc.ico` (`scripts/ve-bieu-tuong.ps1`).
//! V là gỗ sáng chữ sẫm, E là gỗ sẫm chữ sáng, nên phân biệt được cả khi chỉ liếc qua.
//!
//! Tự tô từng điểm ảnh theo hình học, không cần phông chữ, mịn ở mọi cỡ.

use std::sync::{Arc, Mutex, PoisonError};

use windows::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject};
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, FindWindowW, GetSystemMetrics, HICON, ICONINFO, SM_CXSMICON,
};
use windows::core::{PCWSTR, Result, w};

type Rgb = [u8; 3];
type Point = (f32, f32);

struct Look {
    rim: Rgb,
    face: Rgb,
    ink: Rgb,
    letter: &'static [Point],
}

/// Toạ độ trong ô vuông cạnh 1.
const V: Look = Look {
    rim: [122, 71, 36],
    face: [227, 176, 113],
    ink: [59, 29, 11],
    letter: &[
        (0.18, 0.17),
        (0.36, 0.17),
        (0.50, 0.54),
        (0.64, 0.17),
        (0.82, 0.17),
        (0.61, 0.75),
        (0.39, 0.75),
    ],
};
const E: Look = Look {
    rim: [48, 26, 14],
    face: [112, 74, 48],
    ink: [245, 228, 203],
    letter: &[
        (0.27, 0.16),
        (0.74, 0.16),
        (0.74, 0.30),
        (0.44, 0.30),
        (0.44, 0.39),
        (0.70, 0.39),
        (0.70, 0.52),
        (0.44, 0.52),
        (0.44, 0.61),
        (0.74, 0.61),
        (0.74, 0.75),
        (0.27, 0.75),
    ],
};

/// Điểm có nằm trong hình chữ nhật bo góc (trái, trên, phải, dưới, bán kính) không.
fn in_rounded((x, y): Point, (l, t, r, b, radius): (f32, f32, f32, f32, f32)) -> bool {
    let dx = (l + radius - x).max(x - (r - radius)).max(0.0);
    let dy = (t + radius - y).max(y - (b - radius)).max(0.0);
    dx * dx + dy * dy <= radius * radius
}

fn in_polygon((x, y): Point, corners: &[Point]) -> bool {
    let mut inside = false;
    let next = corners.iter().cycle().skip(1);
    for (&(x1, y1), &(x2, y2)) in corners.iter().zip(next) {
        if (y1 > y) != (y2 > y) && x < x1 + (y - y1) * (x2 - x1) / (y2 - y1) {
            inside = !inside;
        }
    }
    inside
}

fn color_at(look: &Look, at: Point) -> Option<Rgb> {
    if !in_rounded(at, (0.0, 0.0, 1.0, 1.0, 0.22)) {
        None
    } else if in_polygon(at, look.letter) {
        Some(look.ink)
    } else if in_rounded(at, (0.065, 0.04, 0.935, 0.875, 0.16)) {
        Some(look.face)
    } else {
        Some(look.rim)
    }
}

/// Điểm ảnh 0xAARRGGBB, từ trên xuống. Mỗi điểm lấy trung bình 8×8 mẫu cho mịn cạnh.
fn draw(english: bool, size: usize) -> Vec<u32> {
    const N: usize = 8;
    let look = if english { &E } else { &V };
    let step = 1.0 / (size * N) as f32;
    let at = |cell: usize, sample: usize| ((cell * N + sample) as f32 + 0.5) * step;
    let mut pixels = Vec::with_capacity(size * size);
    for y in 0..size {
        for x in 0..size {
            let (mut sum, mut hits) = ([0u32; 3], 0u32);
            for s in 0..N * N {
                if let Some(rgb) = color_at(look, (at(x, s % N), at(y, s / N))) {
                    hits += 1;
                    for (total, part) in sum.iter_mut().zip(rgb) {
                        *total += u32::from(part);
                    }
                }
            }
            let [r, g, b] = sum.map(|total| total.checked_div(hits).unwrap_or(0));
            let alpha = hits * 255 / (N * N) as u32;
            pixels.push(alpha << 24 | r << 16 | g << 8 | b);
        }
    }
    pixels
}

/// Hình V và hình E đã tô, kèm cỡ của chúng.
type Drawings = Mutex<[Option<(usize, Arc<Vec<u32>>)>; 2]>;

/// Như [`draw`], nhớ lại hình đã tô: taskbar hỏi lại mỗi lần đổi cửa sổ, mà tô mất vài phần mười mili giây.
fn drawn(last: &Drawings, english: bool, size: usize) -> Arc<Vec<u32>> {
    let mut last = last.lock().unwrap_or_else(PoisonError::into_inner);
    let [v, e] = &mut *last;
    let slot = if english { e } else { v };
    match slot {
        Some((known, pixels)) if *known == size => pixels.clone(),
        _ => {
            let pixels = Arc::new(draw(english, size));
            *slot = Some((size, pixels.clone()));
            pixels
        }
    }
}

/// Điểm ảnh của phím gỗ hiện cạnh con trỏ (xem [`crate::bubble`]).
pub(crate) fn bubble_pixels(english: bool, size: usize) -> Arc<Vec<u32>> {
    static LAST: Drawings = Mutex::new([None, None]);
    drawn(&LAST, english, size)
}

/// Cỡ biểu tượng nhỏ trên taskbar. Hỏi theo DPI của taskbar chứ không của ứng dụng đang gõ: ứng dụng cũ
/// không biết phóng to màn hình luôn được trả lời là 16, đem lên taskbar phóng to thì mờ.
fn icon_side() -> i32 {
    let dpi = unsafe { FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) }
        .map_or(0, |taskbar| unsafe { GetDpiForWindow(taskbar) });
    let side = match dpi {
        // Không thấy taskbar (Explorer đang khởi động lại, ứng dụng bị cách ly).
        0 => unsafe { GetSystemMetrics(SM_CXSMICON) },
        dpi => unsafe { GetSystemMetricsForDpi(SM_CXSMICON, dpi) },
    };
    side.clamp(16, 64)
}

/// Biểu tượng cỡ nhỏ của hệ thống. Người gọi (TSF) giải phóng bằng `DestroyIcon`.
pub(crate) fn make_icon(english: bool) -> Result<HICON> {
    static LAST: Drawings = Mutex::new([None, None]);
    let side = icon_side();
    let size = side as usize;
    let pixels = drawn(&LAST, english, size);
    // Độ trong suốt nằm ở kênh alpha; mặt nạ cũ chỉ cần có, để toàn số 0.
    let mask = vec![0u8; size.div_ceil(16) * 2 * size];
    unsafe {
        let color = CreateBitmap(side, side, 1, 32, Some(pixels.as_ptr().cast()));
        let mask = CreateBitmap(side, side, 1, 1, Some(mask.as_ptr().cast()));
        let icon = CreateIconIndirect(&ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: color,
        });
        let _ = DeleteObject(mask.into());
        let _ = DeleteObject(color.into());
        icon
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::DestroyIcon;

    #[test]
    fn icons_are_created_for_both_modes() {
        for english in [false, true] {
            let icon = make_icon(english);
            assert!(icon.is_ok_and(|i| unsafe { DestroyIcon(i) }.is_ok()));
        }
    }

    #[test]
    fn corners_are_clear_and_the_face_dominates() {
        for (english, look) in [(false, &V), (true, &E)] {
            for size in [16, 20, 24, 32, 64] {
                let pixels = draw(english, size);
                assert_eq!(pixels.len(), size * size);
                assert!(pixels[0] >> 24 < 128, "góc phải trong");
                let [r, g, b] = look.face.map(u32::from);
                let face = 0xFF << 24 | r << 16 | g << 8 | b;
                let count = pixels.iter().filter(|&&p| p == face).count();
                assert!(count * 5 > pixels.len(), "cỡ {size}: {count} điểm mặt phím");
            }
        }
    }
}
