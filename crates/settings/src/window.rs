//! Khung chung của mọi cửa sổ: tạo các ô theo [`Form`], xếp chỗ, chia trang, cuộn, theo mức phóng của
//! màn hình đang chứa cửa sổ.

use std::cell::{Cell, RefCell};

use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    COLOR_WINDOW, COLOR_WINDOWTEXT, CreateCompatibleDC, CreateFontIndirectW, DT_CALCRECT,
    DT_WORDBREAK, DeleteDC, DeleteObject, DrawTextW, GetMonitorInfoW, GetSysColor,
    GetSysColorBrush, GetTextMetricsW, HBRUSH, HDC, HFONT, HMONITOR, LOGFONTW,
    MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, MonitorFromWindow, RDW_ALLCHILDREN,
    RDW_ERASE, RDW_INVALIDATE, RedrawWindow, ScreenToClient, SelectObject, SetBkColor,
    SetTextColor, TEXTMETRICW,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{
    ICC_LISTVIEW_CLASSES, ICC_STANDARD_CLASSES, ICC_TAB_CLASSES, INITCOMMONCONTROLSEX,
    InitCommonControlsEx, LVCF_TEXT, LVCOLUMNW, LVM_INSERTCOLUMNW, LVM_SETCOLUMNWIDTH,
    LVM_SETEXTENDEDLISTVIEWSTYLE, LVS_EX_DOUBLEBUFFER, LVS_EX_FULLROWSELECT, LVS_REPORT,
    LVS_SHOWSELALWAYS, LVS_SINGLESEL, NMHDR, SetScrollInfo, SetWindowTheme, TCIF_TEXT, TCITEMW,
    TCM_GETCURSEL, TCM_GETITEMRECT, TCM_INSERTITEMW, TCM_SETCURSEL, TCM_SETPADDING, TCN_SELCHANGE,
    WC_LISTVIEWW, WC_TABCONTROLW,
};
use windows::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, GetDpiForWindow, GetSystemMetricsForDpi, SystemParametersInfoForDpi,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, GetKeyState, SetFocus, VK_CONTROL, VK_NEXT, VK_PRIOR, VK_SHIFT, VK_TAB,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, PWSTR, Result, w};

use crate::layout::{self, Face, Form, Item, Kind, Place, Row, Spot, items, scale};
use crate::{item, send, set_text};

/// Hàng thẻ chọn trang và khung chứa nội dung của trang.
pub(crate) const ID_TABS: i32 = 160;
pub(crate) const ID_VIEW: i32 = 161;
const VIEW_CLASS: PCWSTR = w!("PhimMocPage");
const STYLE: WINDOW_STYLE =
    WINDOW_STYLE(WS_CAPTION.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0 | WS_CLIPCHILDREN.0);

/// Một cửa sổ của chương trình này.
pub(crate) struct View {
    pub class: PCWSTR,
    pub title: PCWSTR,
    /// Biểu tượng số mấy trong tài nguyên do `build.rs` nhúng.
    pub icon: usize,
    pub proc: extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
    pub form: fn() -> Form,
    /// Màn hình để mở cửa sổ.
    pub monitor: fn() -> HMONITOR,
    /// Chỉnh những thứ tuỳ cỡ chữ; gọi lại mỗi khi cỡ chữ đổi. `px` đổi số đo ở 100% ra điểm ảnh.
    pub dress: fn(HWND, px: &dyn Fn(i32) -> i32),
    /// Điền nội dung sau khi mọi ô đã có.
    pub ready: fn(HWND),
}

struct Live {
    view: &'static View,
    form: Form,
    /// Nhãn đứng trên và ô, theo thứ tự của `Form::items_mut`.
    handles: Vec<(Option<HWND>, HWND)>,
    dpi: u32,
    font: LOGFONTW,
    fonts: [HFONT; 2],
    page: usize,
    scroll: i32,
    /// Chiều cao nội dung trang đang hiện, và của khung chứa nó.
    content: i32,
    shown: i32,
}

thread_local! {
    /// Mỗi cửa sổ là một tiến trình. Không giữ mượn khi gọi Windows: nó gọi ngược lại ngay.
    static LIVE: RefCell<Option<Live>> = const { RefCell::new(None) };
    /// Ô đang nhập lúc rời cửa sổ.
    static LAST_FIELD: Cell<HWND> = Cell::default();
    static DRAGGING: Cell<bool> = const { Cell::new(false) };
}

fn live<T>(read: impl FnOnce(&mut Live) -> T) -> Option<T> {
    LIVE.with(|l| l.try_borrow_mut().ok()?.as_mut().map(read))
}

/// Màn hình có con trỏ chuột: nơi người dùng vừa bấm mở cửa sổ.
pub(crate) fn mouse_monitor() -> HMONITOR {
    let mut at = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut at);
        MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST)
    }
}

fn work_area(monitor: HMONITOR) -> RECT {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        info.rcWork
    } else {
        RECT {
            right: 1024,
            bottom: 728,
            ..Default::default()
        }
    }
}

/// Phần viền và thanh tiêu đề.
fn frame(dpi: u32) -> (i32, i32) {
    let mut r = RECT::default();
    let _ =
        unsafe { AdjustWindowRectExForDpi(&mut r, STYLE, false, WS_EX_CONTROLPARENT, dpi.max(96)) };
    (r.right - r.left, r.bottom - r.top)
}

/// Phông của Windows ở mức phóng này, đã gồm *Cỡ chữ* trong phần Trợ năng.
fn system_font(dpi: u32) -> Result<LOGFONTW> {
    let mut metrics = NONCLIENTMETRICSW {
        cbSize: size_of::<NONCLIENTMETRICSW>() as u32,
        ..Default::default()
    };
    unsafe {
        SystemParametersInfoForDpi(
            SPI_GETNONCLIENTMETRICS.0,
            metrics.cbSize,
            Some((&raw mut metrics).cast()),
            0,
            dpi,
        )?;
    }
    Ok(metrics.lfMessageFont)
}

fn em_of(font: &LOGFONTW) -> i32 {
    font.lfHeight.abs().max(8)
}

/// Phông thường và phông của tên lớn.
fn make_fonts(font: &LOGFONTW) -> [HFONT; 2] {
    let mut big = *font;
    big.lfHeight *= 2;
    big.lfWeight = 600;
    unsafe { [CreateFontIndirectW(font), CreateFontIndirectW(&big)] }
}

/// Đo chữ bằng đúng phông sẽ vẽ.
fn with_face<T>(em: i32, fonts: [HFONT; 2], work: impl FnOnce(&Face) -> T) -> T {
    let dc = unsafe { CreateCompatibleDC(None) };
    let first = unsafe { SelectObject(dc, fonts[0].into()) };
    let mut metrics = TEXTMETRICW::default();
    let _ = unsafe { GetTextMetricsW(dc, &mut metrics) };
    let measure = |text: &str, big: bool, width: i32| {
        unsafe { SelectObject(dc, fonts[usize::from(big)].into()) };
        // Ô chưa có chữ vẫn chiếm một dòng.
        let text = if text.is_empty() { " " } else { text };
        let mut text: Vec<u16> = text.encode_utf16().collect();
        let mut r = RECT {
            right: width,
            ..Default::default()
        };
        unsafe { DrawTextW(dc, &mut text, &mut r, DT_CALCRECT | DT_WORDBREAK) };
        (r.right, r.bottom)
    };
    let result = work(&Face {
        em,
        line: metrics.tmHeight.max(1),
        measure: &measure,
    });
    unsafe {
        SelectObject(dc, first);
        let _ = DeleteDC(dc);
    }
    result
}

/// Lớp cửa sổ và kiểu của từng loại ô.
fn class_of(kind: Kind) -> (PCWSTR, u32) {
    let tab = WS_TABSTOP.0 | WS_GROUP.0;
    let text = (ES_MULTILINE | ES_AUTOVSCROLL) as u32 | WS_VSCROLL.0 | tab;
    let check = (BS_AUTOCHECKBOX | BS_MULTILINE) as u32 | tab;
    let radio = (BS_AUTORADIOBUTTON | BS_MULTILINE) as u32;
    // Hai kiểu của ô chữ không có trong thư viện: cắt bằng dấu ba chấm, và để nguyên dấu &.
    const SS_ENDELLIPSIS: u32 = 0x4000;
    const SS_NOPREFIX: u32 = 0x80;
    const SS_ICON: u32 = 0x3;
    const SS_REALSIZECONTROL: u32 = 0x40;
    match kind {
        Kind::Label(_) | Kind::Title => (w!("STATIC"), 0),
        Kind::Line => (w!("STATIC"), SS_ENDELLIPSIS | SS_NOPREFIX),
        Kind::Icon(_) => (w!("STATIC"), SS_ICON | SS_REALSIZECONTROL),
        Kind::Check => (w!("BUTTON"), check),
        Kind::Radio(true) => (w!("BUTTON"), radio | tab),
        Kind::Radio(false) => (w!("BUTTON"), radio),
        Kind::Button => (w!("BUTTON"), BS_MULTILINE as u32 | tab),
        Kind::DefaultButton => (w!("BUTTON"), (BS_DEFPUSHBUTTON | BS_MULTILINE) as u32 | tab),
        Kind::Edit => (w!("EDIT"), ES_AUTOHSCROLL as u32 | tab),
        Kind::Text(_, _, true) => (w!("EDIT"), text | ES_READONLY as u32),
        Kind::Text(_, _, false) => (w!("EDIT"), text | ES_WANTRETURN as u32),
        Kind::Pick => (w!("COMBOBOX"), CBS_DROPDOWNLIST as u32 | WS_VSCROLL.0 | tab),
        Kind::PickOrType => (
            w!("COMBOBOX"),
            (CBS_DROPDOWN | CBS_AUTOHSCROLL) as u32 | WS_VSCROLL.0 | tab,
        ),
        Kind::List(..) => (
            WC_LISTVIEWW,
            LVS_REPORT | LVS_SINGLESEL | LVS_SHOWSELALWAYS | tab,
        ),
    }
}

fn create(
    class: PCWSTR,
    text: &str,
    style: u32,
    id: i32,
    parent: HWND,
    instance: HINSTANCE,
) -> Result<HWND> {
    let edge = if class == w!("EDIT") || class == WC_LISTVIEWW {
        WS_EX_CLIENTEDGE
    } else if class == VIEW_CLASS {
        WS_EX_CONTROLPARENT
    } else {
        WINDOW_EX_STYLE::default()
    };
    unsafe {
        CreateWindowExW(
            edge,
            class,
            &HSTRING::from(text),
            WS_CHILD | WINDOW_STYLE(style),
            0,
            0,
            0,
            0,
            Some(parent),
            Some(HMENU(id as usize as _)),
            Some(instance),
            None,
        )
    }
}

fn create_item(item: &Item, parent: HWND, instance: HINSTANCE) -> Result<(Option<HWND>, HWND)> {
    // Nhãn phải đứng ngay trước ô của nó: phím gạch chân đưa tới ô kế tiếp.
    let caption = item
        .caption
        .map(|text| create(w!("STATIC"), text, 0, -1, parent, instance))
        .transpose()?;
    let (class, style) = class_of(item.kind);
    let hwnd = create(class, &item.text, style, item.id, parent, instance)?;
    if matches!(item.kind, Kind::List(..)) {
        let _ = unsafe { SetWindowTheme(hwnd, w!("Explorer"), None) };
        let extended = LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER;
        send(hwnd, LVM_SETEXTENDEDLISTVIEWSTYLE, 0, extended as isize);
    }
    Ok((caption, hwnd))
}

/// Đặt tên hai cột của một danh sách.
pub(crate) fn name_columns(list: HWND, titles: [&str; 2]) {
    for (i, title) in titles.into_iter().enumerate() {
        let mut title: Vec<u16> = title.encode_utf16().chain([0]).collect();
        let column = LVCOLUMNW {
            mask: LVCF_TEXT,
            pszText: PWSTR(title.as_mut_ptr()),
            ..Default::default()
        };
        send(list, LVM_INSERTCOLUMNW, i, &raw const column as isize);
    }
}

pub(crate) fn size_columns(list: HWND, widths: [i32; 2]) {
    for (i, width) in widths.into_iter().enumerate() {
        send(list, LVM_SETCOLUMNWIDTH, i, width as isize);
    }
}

/// Tạo cửa sổ với mọi ô, chưa hiện.
fn open(view: &'static View) -> Result<HWND> {
    unsafe {
        let controls = INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_LISTVIEW_CLASSES | ICC_STANDARD_CLASSES | ICC_TAB_CLASSES,
        };
        let _ = InitCommonControlsEx(&controls);
        let instance = HINSTANCE(GetModuleHandleW(None)?.0);
        for (name, proc) in [
            (
                view.class,
                view.proc as unsafe extern "system" fn(_, _, _, _) -> _,
            ),
            (VIEW_CLASS, page_proc),
        ] {
            let class = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(proc),
                hInstance: instance,
                lpszClassName: name,
                hbrBackground: HBRUSH(GetSysColorBrush(COLOR_WINDOW).0),
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                ..Default::default()
            };
            RegisterClassExW(&class);
        }

        // Mở ngay trên màn hình sẽ dùng thì Windows mới cho biết đúng mức phóng.
        let work = work_area((view.monitor)());
        let window = CreateWindowExW(
            WS_EX_CONTROLPARENT,
            view.class,
            view.title,
            STYLE,
            work.left,
            work.top,
            200,
            200,
            None,
            None,
            Some(instance),
            None,
        )?;
        let mut form = (view.form)();
        if form.pages.len() > 1 {
            let tabs = create(
                WC_TABCONTROLW,
                "Trang",
                WS_TABSTOP.0 | WS_GROUP.0 | WS_VISIBLE.0,
                ID_TABS,
                window,
                instance,
            )?;
            for (i, page) in form.pages.iter().enumerate() {
                let mut title: Vec<u16> = page.title.encode_utf16().chain([0]).collect();
                let tab = TCITEMW {
                    mask: TCIF_TEXT,
                    pszText: PWSTR(title.as_mut_ptr()),
                    ..Default::default()
                };
                send(tabs, TCM_INSERTITEMW, i, &raw const tab as isize);
            }
        }
        let inside = create(
            VIEW_CLASS,
            "",
            WS_VISIBLE.0 | WS_CLIPCHILDREN.0,
            ID_VIEW,
            window,
            instance,
        )?;
        let last = form.footer.iter().map(|r| r.items.len()).sum::<usize>();
        let all = form.items_mut().count();
        let mut handles = Vec::with_capacity(all);
        for (i, item) in form.items_mut().enumerate() {
            let parent = if i < all - last { inside } else { window };
            handles.push(create_item(item, parent, instance)?);
        }
        let dpi = GetDpiForWindow(window).max(96);
        let font = system_font(dpi)?;
        LIVE.set(Some(Live {
            view,
            form,
            handles,
            dpi,
            font,
            fonts: make_fonts(&font),
            page: 0,
            scroll: 0,
            content: 0,
            shown: 0,
        }));
        for page in 1..live(|l| l.form.pages.len()).unwrap_or(0) {
            mark_access_keys(page, false);
        }
        dress(window);
        Ok(window)
    }
}

/// Đưa phông hiện tại vào mọi ô.
pub(crate) fn dress(window: HWND) {
    let Some((handles, fonts, em, dpi, view)) = live(|l| {
        let kinds: Vec<Kind> = l.form.items_mut().map(|i| i.kind).collect();
        let handles: Vec<_> = l.handles.iter().copied().zip(kinds).collect();
        (handles, l.fonts, em_of(&l.font), l.dpi, l.view)
    }) else {
        return;
    };
    let wear = |hwnd: HWND, big: bool| {
        send(hwnd, WM_SETFONT, fonts[usize::from(big)].0 as usize, 1);
    };
    for ((caption, hwnd), kind) in handles {
        if let Some(caption) = caption {
            wear(caption, false);
        }
        wear(hwnd, kind == Kind::Title);
    }
    let tabs = item(window, ID_TABS);
    if !tabs.is_invalid() {
        let padding = scale(em, 9) | scale(em, 4) << 16;
        send(tabs, TCM_SETPADDING, 0, padding as isize);
        wear(tabs, false);
    }
    for (which, metric) in [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)] {
        let side = unsafe { GetSystemMetricsForDpi(metric, dpi) };
        if let Some(icon) = load_icon(view.icon, side) {
            send(window, WM_SETICON, which as usize, icon.0 as isize);
        }
    }
    (view.dress)(window, &|units| scale(em, units));
}

/// Biểu tượng số `number` nhúng trong chương trình.
pub(crate) fn load_icon(number: usize, side: i32) -> Option<HICON> {
    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        let name = PCWSTR(std::ptr::without_provenance(number));
        LoadImageW(
            Some(instance.into()),
            name,
            IMAGE_ICON,
            side,
            side,
            Default::default(),
        )
        .ok()
        .map(|handle| HICON(handle.0))
    }
}

/// Chiều cao hàng thẻ, tuỳ phông.
fn strip(window: HWND) -> i32 {
    let tabs = item(window, ID_TABS);
    let mut r = RECT::default();
    if tabs.is_invalid() || send(tabs, TCM_GETITEMRECT, 0, &raw mut r as isize) == 0 {
        return 0;
    }
    r.bottom + 2
}

/// Tính lại cỡ cửa sổ theo màn hình đang chứa nó. `at`: góc trên bên trái; `None` là giữa màn hình.
fn fit(window: HWND, monitor: HMONITOR, at: Option<(i32, i32)>) {
    let work = work_area(monitor);
    let strip = strip(window);
    let Some((width, height)) = live(|l| {
        let (fw, fh) = frame(l.dpi);
        let room = (work.right - work.left - fw, work.bottom - work.top - fh);
        let (w, h) = with_face(em_of(&l.font), l.fonts, |face| {
            layout::size(&l.form, face, strip, room)
        });
        (w + fw, h + fh)
    }) else {
        return;
    };
    let (x, y) = at.unwrap_or((
        work.left + (work.right - work.left - width) / 2,
        work.top + (work.bottom - work.top - height) / 2,
    ));
    let (x, y) = if DRAGGING.get() {
        (x, y)
    } else {
        (
            x.min(work.right - width).max(work.left),
            y.min(work.bottom - height).max(work.top),
        )
    };
    let quiet = SWP_NOZORDER | SWP_NOACTIVATE;
    let _ = unsafe { SetWindowPos(window, None, x, y, width, height, quiet) };
    arrange(window);
}

fn put(hwnd: HWND, spot: Spot) {
    let quiet = SWP_NOZORDER | SWP_NOACTIVATE;
    let Spot {
        x,
        y,
        width,
        height,
    } = spot;
    let _ = unsafe { SetWindowPos(hwnd, None, x, y, width, height, quiet) };
}

/// Đặt mọi ô của trang đang hiện vào chỗ.
fn arrange(window: HWND) {
    let mut client = RECT::default();
    let _ = unsafe { GetClientRect(window, &mut client) };
    let (width, height) = (client.right, client.bottom);
    if width == 0 || height == 0 {
        // Đang thu xuống thanh tác vụ.
        return;
    }
    let strip = strip(window);
    let Some((spots, view, scroll, content)) = live(|l| {
        let bar = unsafe { GetSystemMetricsForDpi(SM_CXVSCROLL, l.dpi) };
        with_face(em_of(&l.font), l.fonts, |face| {
            let (foot, foot_height) = layout::footer(face, &l.form.footer, width);
            let view = Spot {
                x: 0,
                y: strip,
                width,
                height: (height - strip - foot_height).max(0),
            };
            let rows = l.form.page(l.page);
            let (places, content) = layout::page(face, rows, (width, view.height), bar);
            l.content = content;
            l.shown = view.height;
            l.scroll = l.scroll.min(content - view.height).max(0);
            let before: usize = (0..l.page).map(|p| items(l.form.page(p)).count()).sum();
            let below = l.handles.len() - foot.len();
            let mut spots = Vec::new();
            let mut take = |first: usize, rows: &[Row], places: &[Place], down: i32| {
                let handles = l.handles.get(first..).unwrap_or_default();
                for ((item, &(caption, hwnd)), &(above, spot)) in
                    items(rows).zip(handles).zip(places)
                {
                    let moved = |s: Spot| Spot { y: s.y + down, ..s };
                    if let (Some(hwnd), Some(above)) = (caption, above) {
                        spots.push((hwnd, moved(above)));
                    }
                    let mut spot = moved(spot);
                    if matches!(item.kind, Kind::Pick | Kind::PickOrType) {
                        // Với hộp chọn, chiều cao gồm cả danh sách thả xuống.
                        spot.height += face.line * 12;
                    }
                    spots.push((hwnd, spot));
                }
            };
            take(before, rows, &places, -l.scroll);
            take(below, &l.form.footer, &foot, height - foot_height);
            (spots, view, l.scroll, content)
        })
    }) else {
        return;
    };
    let tabs = item(window, ID_TABS);
    if !tabs.is_invalid() {
        put(
            tabs,
            Spot {
                x: 0,
                y: 0,
                width,
                height: strip,
            },
        );
    }
    let inside = item(window, ID_VIEW);
    put(inside, view);
    let info = SCROLLINFO {
        cbSize: size_of::<SCROLLINFO>() as u32,
        fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
        nMax: content - 1,
        nPage: view.height.max(0) as u32,
        nPos: scroll,
        ..Default::default()
    };
    unsafe { SetScrollInfo(inside, SB_VERT, &info, true) };
    for (hwnd, spot) in spots {
        put(hwnd, spot);
        let _ = unsafe { ShowWindow(hwnd, SW_SHOWNA) };
    }
}

pub(crate) fn current_page() -> usize {
    live(|l| l.page).unwrap_or(0)
}

/// Phím gạch chân chỉ có ở trang đang hiện: Windows đưa phím tới cả nhãn đang ẩn, nên trang ẩn mà còn
/// gạch chân thì giành phím của trang này.
fn mark_access_keys(page: usize, on: bool) {
    let texts = live(|l| {
        let before: usize = (0..page).map(|p| items(l.form.page(p)).count()).sum();
        let handles = l.handles.get(before..).unwrap_or_default();
        items(l.form.page(page))
            .zip(handles)
            .flat_map(|(item, &(above, own))| {
                let caption = above.zip(item.caption.map(String::from));
                let own = item.text.contains('&').then(|| (own, item.text.clone()));
                caption.into_iter().chain(own)
            })
            .collect::<Vec<_>>()
    });
    for (hwnd, text) in texts.unwrap_or_default() {
        set_text(hwnd, &if on { text } else { text.replace('&', "") });
    }
}

/// Chuyển sang trang khác.
fn show_page(window: HWND, page: usize) {
    let Some(Some((from, old))) = live(|l| {
        if page == l.page || page >= l.form.pages.len() {
            return None;
        }
        let before: usize = (0..l.page).map(|p| items(l.form.page(p)).count()).sum();
        let count = items(l.form.page(l.page)).count();
        let old: Vec<_> = l.handles.iter().skip(before).take(count).copied().collect();
        l.scroll = 0;
        Some((std::mem::replace(&mut l.page, page), old))
    }) else {
        return;
    };
    let tabs = item(window, ID_TABS);
    send(tabs, TCM_SETCURSEL, page, 0);
    // Ô đang nhập sắp bị ẩn thì không giữ được bàn phím.
    if unsafe { IsChild(item(window, ID_VIEW), GetFocus()) }.as_bool() {
        let _ = unsafe { SetFocus(Some(tabs)) };
    }
    mark_access_keys(from, false);
    mark_access_keys(page, true);
    for (caption, hwnd) in old {
        for hwnd in caption.into_iter().chain([hwnd]) {
            let _ = unsafe { ShowWindow(hwnd, SW_HIDE) };
        }
    }
    arrange(window);
}

/// Đổi chữ của một nhãn rồi chừa đủ chỗ cho nó.
pub(crate) fn say(window: HWND, id: i32, text: &str) {
    let changed = live(|l| {
        let label = l.form.items_mut().find(|i| i.id == id)?;
        (label.text != text).then(|| label.text = text.into())
    });
    if changed.flatten().is_some() {
        set_text(item(window, id), text);
        arrange(window);
    }
}

fn scroll_to(window: HWND, to: i32) {
    let moved = live(|l| {
        let to = to.min(l.content - l.shown).max(0);
        std::mem::replace(&mut l.scroll, to) != to
    });
    if moved == Some(true) {
        arrange(window);
    }
}

fn scroll_by(window: HWND, by: i32) {
    let now = live(|l| l.scroll).unwrap_or(0);
    scroll_to(window, now + by);
}

fn can_scroll() -> bool {
    live(|l| l.content > l.shown).unwrap_or(false)
}

/// Ô đang nhập mà khuất thì cuộn tới.
pub(crate) fn reveal(window: HWND) {
    let inside = item(window, ID_VIEW);
    let mut field = unsafe { GetFocus() };
    if !can_scroll() || !unsafe { IsChild(inside, field) }.as_bool() {
        return;
    }
    // Ô nhập nằm trong hộp chọn: tính cả hộp.
    while let Ok(parent) = unsafe { GetParent(field) } {
        if parent == inside {
            break;
        }
        field = parent;
    }
    let mut r = RECT::default();
    let mut top = POINT::default();
    unsafe {
        let _ = GetWindowRect(field, &mut r);
        top.y = r.top;
        let _ = ScreenToClient(inside, &mut top);
    }
    let Some((shown, margin)) = live(|l| (l.shown, scale(em_of(&l.font), 24))) else {
        return;
    };
    let bottom = top.y + r.bottom - r.top;
    if top.y < margin {
        scroll_by(window, top.y - margin);
    } else if bottom + margin / 2 > shown {
        // Ô cao hơn khung thì ưu tiên thấy mép trên.
        scroll_by(window, (bottom + margin / 2 - shown).min(top.y - margin));
    }
}

fn line_step() -> i32 {
    live(|l| scale(em_of(&l.font), 24)).unwrap_or(24)
}

fn page_step() -> i32 {
    live(|l| l.shown).unwrap_or(0) - line_step()
}

/// Khung chứa trang: chuyển mọi thông điệp của các ô cho cửa sổ, và tự cuộn.
extern "system" fn page_proc(inside: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let window = unsafe { GetParent(inside) }.unwrap_or_default();
    match msg {
        WM_COMMAND | WM_NOTIFY | WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => unsafe {
            SendMessageW(window, msg, Some(w), Some(l))
        },
        WM_VSCROLL => {
            let line = line_step();
            match SCROLLBAR_COMMAND((w.0 & 0xffff) as i32) {
                SB_LINEUP => scroll_by(window, -line),
                SB_LINEDOWN => scroll_by(window, line),
                SB_PAGEUP => scroll_by(window, -page_step()),
                SB_PAGEDOWN => scroll_by(window, page_step()),
                SB_TOP => scroll_to(window, 0),
                SB_BOTTOM => scroll_to(window, i32::MAX),
                SB_THUMBTRACK | SB_THUMBPOSITION => {
                    let mut info = SCROLLINFO {
                        cbSize: size_of::<SCROLLINFO>() as u32,
                        fMask: SIF_TRACKPOS,
                        ..Default::default()
                    };
                    if unsafe { GetScrollInfo(inside, SB_VERT, &mut info) }.is_ok() {
                        scroll_to(window, info.nTrackPos);
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            wheel(window, w);
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(inside, msg, w, l) },
    }
}

thread_local! {
    /// Bánh xe mịn gửi nhiều nấc nhỏ: cộng dồn cho đủ một điểm ảnh.
    static WHEEL: Cell<i32> = const { Cell::new(0) };
}

fn wheel(window: HWND, w: WPARAM) {
    let mut lines = 3u32;
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETWHEELSCROLLLINES,
            0,
            Some((&raw mut lines).cast()),
            Default::default(),
        )
    };
    // Một nấc bằng cả trang là lựa chọn của Windows.
    let notch = match lines {
        _ if read.is_err() => 3 * line_step(),
        u32::MAX => page_step(),
        lines => (lines.min(20) as i32) * line_step(),
    };
    let turned = i32::from((w.0 >> 16) as u16 as i16) * notch + WHEEL.get();
    WHEEL.set(turned % WHEEL_DELTA as i32);
    scroll_by(window, -(turned / WHEEL_DELTA as i32));
}

fn class_name(window: HWND) -> String {
    let mut buf = [0u16; 32];
    let n = unsafe { GetClassNameW(window, &mut buf) }.max(0) as usize;
    String::from_utf16_lossy(buf.get(..n).unwrap_or_default())
}

/// Phím và bánh xe dành cho khung. `true`: đã dùng.
fn handled(window: HWND, msg: &MSG) -> bool {
    let held = |key: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY| unsafe {
        GetKeyState(i32::from(key.0)) < 0
    };
    match msg.message {
        WM_KEYDOWN => {
            let key = msg.wParam.0 as u16;
            let pages = live(|l| l.form.pages.len()).unwrap_or(0);
            if pages > 1 && held(VK_CONTROL) && [VK_TAB.0, VK_PRIOR.0, VK_NEXT.0].contains(&key) {
                let back = key == VK_PRIOR.0 || key == VK_TAB.0 && held(VK_SHIFT);
                let step = if back { pages - 1 } else { 1 };
                show_page(window, (current_page() + step) % pages);
                return true;
            }
            // Danh sách, hộp chọn và ô nhập tự dùng hai phím này.
            let free = matches!(class_name(msg.hwnd).as_str(), "Button" | "SysTabControl32");
            if can_scroll() && free && [VK_PRIOR.0, VK_NEXT.0].contains(&key) {
                let step = page_step();
                scroll_by(window, if key == VK_PRIOR.0 { -step } else { step });
                return true;
            }
            false
        }
        WM_MOUSEWHEEL => {
            let class = class_name(msg.hwnd);
            let style = unsafe { GetWindowLongW(msg.hwnd, GWL_STYLE) } as u32;
            // Danh sách tự cuộn được thì để nó cuộn; hộp chọn đang đóng thì không được đổi lựa chọn.
            let own = match class.as_str() {
                "ComboBox" => send(msg.hwnd, CB_GETDROPPEDSTATE, 0, 0) != 0,
                "ComboLBox" => true,
                "SysListView32" | "Edit" => style & WS_VSCROLL.0 != 0,
                _ => false,
            };
            if own || !can_scroll() && class != "ComboBox" {
                return false;
            }
            wheel(window, msg.wParam);
            true
        }
        _ => false,
    }
}

/// Mức phóng, phông hay vùng làm việc vừa đổi: dựng lại chỗ đặt.
fn refit(window: HWND, dpi: Option<u32>, at: Option<(i32, i32)>) {
    let Some(now) = dpi.or_else(|| live(|l| l.dpi)) else {
        return;
    };
    let Ok(font) = system_font(now) else { return };
    let old = live(|l| {
        let same = l.dpi == now && l.font == font;
        l.dpi = now;
        (!same).then(|| {
            l.font = font;
            std::mem::replace(&mut l.fonts, make_fonts(&font))
        })
    });
    let at = at.or_else(|| {
        let mut r = RECT::default();
        unsafe { GetWindowRect(window, &mut r) }.ok()?;
        Some((r.left, r.top))
    });
    let old = old.flatten();
    if old.is_some() {
        dress(window);
    }
    let monitor = unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) };
    fit(window, monitor, at);
    // Nhãn mang biểu tượng không tự xoá hình cũ: cỡ mới sẽ vẽ đè lên cỡ cũ.
    let _ = unsafe {
        RedrawWindow(
            Some(window),
            None,
            None,
            RDW_ERASE | RDW_INVALIDATE | RDW_ALLCHILDREN,
        )
    };
    for font in old.into_iter().flatten() {
        let _ = unsafe { DeleteObject(font.into()) };
    }
}

/// Phần giống nhau của mọi cửa sổ.
pub(crate) fn common_proc(window: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        // Nhãn và nút trên nền trắng như mọi cửa sổ cài đặt của Windows. Phải đặt cả màu chữ: để mặc
        // định là đen, thành chữ đen trên nền đen ở giao diện tương phản cao nền tối.
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => unsafe {
            let dc = HDC(w.0 as _);
            SetBkColor(dc, COLORREF(GetSysColor(COLOR_WINDOW)));
            SetTextColor(dc, COLORREF(GetSysColor(COLOR_WINDOWTEXT)));
            LRESULT(GetSysColorBrush(COLOR_WINDOW).0 as isize)
        },
        WM_NOTIFY => {
            // SAFETY: với WM_NOTIFY, lParam luôn trỏ tới NMHDR.
            let header = unsafe { &*(l.0 as *const NMHDR) };
            if header.idFrom as i32 == ID_TABS && header.code == TCN_SELCHANGE {
                let page = send(header.hwndFrom, TCM_GETCURSEL, 0, 0);
                show_page(window, usize::try_from(page).unwrap_or(0));
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            // SAFETY: với WM_DPICHANGED, lParam trỏ tới khung Windows đề nghị.
            let at = unsafe { (l.0 as *const RECT).as_ref() }.map(|r| (r.left, r.top));
            refit(window, Some((w.0 & 0xffff) as u32), at);
            LRESULT(0)
        }
        // Độ phân giải, thanh tác vụ hay *Cỡ chữ* vừa đổi.
        WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
            let done = unsafe { DefWindowProcW(window, msg, w, l) };
            if !unsafe { IsIconic(window) }.as_bool() {
                refit(window, None, None);
            }
            done
        }
        WM_SIZE => {
            arrange(window);
            LRESULT(0)
        }
        WM_ENTERSIZEMOVE | WM_EXITSIZEMOVE => {
            DRAGGING.set(msg == WM_ENTERSIZEMOVE);
            LRESULT(0)
        }
        // Windows không nhớ ô nào đang nhập: rời cửa sổ rồi quay lại thì chữ gõ rơi vào chính cửa
        // sổ, tức là mất.
        WM_ACTIVATE => {
            if w.0 & 0xffff == 0 {
                let field = unsafe { GetFocus() };
                if unsafe { IsChild(window, field) }.as_bool() {
                    LAST_FIELD.set(field);
                }
                return unsafe { DefWindowProcW(window, msg, w, l) };
            }
            let done = unsafe { DefWindowProcW(window, msg, w, l) };
            let field = LAST_FIELD.get();
            if unsafe { IsChild(window, field) }.as_bool() {
                let _ = unsafe { SetFocus(Some(field)) };
            }
            done
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(window, msg, w, l) },
    }
}

/// Mở cửa sổ và chạy tới khi nó đóng.
pub(crate) fn run(view: &'static View) -> Result<()> {
    unsafe {
        // Đang mở sẵn thì chỉ đưa lên trước.
        if let Ok(open) = FindWindowW(view.class, None) {
            let _ = ShowWindow(open, SW_RESTORE);
            let _ = SetForegroundWindow(open);
            return Ok(());
        }
        let window = open(view)?;
        fit(window, (view.monitor)(), None);
        let _ = ShowWindow(window, SW_SHOW);
        let _ = SetForegroundWindow(window);
        (view.ready)(window);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if handled(window, &msg) {
                continue;
            }
            // Bấm chuột vào ô khuất một nửa thì không cuộn: nút chạy khỏi con trỏ trước khi nhả.
            let key = matches!(
                msg.message,
                WM_KEYDOWN | WM_SYSKEYDOWN | WM_CHAR | WM_SYSCHAR
            );
            if !IsDialogMessageW(window, &msg).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if key {
                reveal(window);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::collections::HashSet;

    use windows::Win32::UI::Controls::BCM_GETIDEALSIZE;

    use super::*;
    use crate::{SETTINGS, about, convert, quick};

    const VIEWS: [(&str, &View); 4] = [
        ("cài đặt", &SETTINGS),
        ("giới thiệu", &about::VIEW),
        ("chuyển mã", &convert::VIEW),
        ("gõ nhanh", &quick::VIEW),
    ];
    const SCREENS: [(i32, i32); 5] = [
        (1024, 768),
        (1280, 720),
        (1366, 768),
        (1600, 900),
        (1920, 1080),
    ];
    const ZOOMS: [i32; 5] = [100, 125, 150, 175, 200];

    /// Phông ở mức phóng `zoom` và *Cỡ chữ* `text` phần trăm.
    fn font_at(zoom: i32, text: i32) -> LOGFONTW {
        let mut font = system_font(96).unwrap();
        font.lfHeight = -(12 * zoom * text + 5000) / 10_000;
        font
    }

    fn with_font<T>(zoom: i32, text: i32, work: impl FnOnce(&Face) -> T) -> T {
        let font = font_at(zoom, text);
        with_face(em_of(&font), make_fonts(&font), work)
    }

    /// Phần trong lớn nhất của cửa sổ trên màn hình này: trừ thanh tác vụ, viền và thanh tiêu đề.
    fn room((width, height): (i32, i32), zoom: i32) -> (i32, i32) {
        let (fw, fh) = frame((96 * zoom / 100) as u32);
        (width - fw, height - 48 * zoom / 100 - fh)
    }

    fn check_line(name: &str, item: &Item, (above, spot): Place, face: &Face, width: i32) {
        let text = &item.text;
        assert!(
            spot.x >= 0 && spot.x + spot.width <= width,
            "{name}: {text}"
        );
        let inner = match item.kind {
            Kind::Label(_) => spot.width,
            Kind::Check | Kind::Radio(_) => spot.width - face.px(20),
            Kind::Button | Kind::DefaultButton => spot.width - face.px(8),
            _ => 0,
        };
        if inner > 0 {
            let (w, h) = (face.measure)(text, false, inner);
            assert!(w <= inner && h <= spot.height, "{name}: {text} bị cắt");
        }
        if let (Some(caption), Some(above)) = (item.caption, above) {
            let (w, h) = (face.measure)(caption, false, above.width);
            assert!(w <= above.width && h <= above.height, "{name}: {caption}");
        }
    }

    fn overlap(a: Spot, b: Spot) -> bool {
        a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
    }

    #[test]
    fn everything_is_readable_and_reachable_on_any_screen() {
        for (name, view) in VIEWS {
            let form = (view.form)();
            for screen in SCREENS {
                for zoom in ZOOMS {
                    for text in [100, 150] {
                        let at = format!("{name} {screen:?} {zoom}% chữ {text}%");
                        let room = room(screen, zoom);
                        with_font(zoom, text, |face| {
                            // Cỡ chữ đúng như người dùng chọn, không bị thu nhỏ.
                            assert!(face.em * 10_000 >= 12 * zoom * text - 5000, "{at}");
                            let strip = if form.pages.len() > 1 { face.px(24) } else { 0 };
                            let (width, height) = layout::size(&form, face, strip, room);
                            assert!(width <= room.0 && height <= room.1, "{at}");
                            let (foot, foot_height) = layout::footer(face, &form.footer, width);
                            let shown = height - strip - foot_height;
                            // Còn thấy ít nhất hai dòng nội dung; hàng nút cuối nằm trong cửa sổ.
                            assert!(shown >= 2 * face.line, "{at}: còn {shown}");
                            let bar = 17 * zoom / 100;
                            for page in &form.pages {
                                let (places, content) =
                                    layout::page(face, &page.rows, (width, shown), bar);
                                assert_eq!(places.len(), items(&page.rows).count());
                                let inner = if content > shown { width - bar } else { width };
                                let whole = places.iter().map(|p| p.1.y + p.1.height).max();
                                assert!(whole.unwrap_or(0) <= content, "{at}");
                                for (item, &place) in items(&page.rows).zip(&places) {
                                    check_line(&at, item, place, face, inner);
                                }
                                separate(&at, &places);
                                // Màn hình laptop phổ biến thì khỏi phải cuộn.
                                if screen.1 * 100 / zoom >= 614 && text == 100 {
                                    assert!(content <= shown, "{at}: phải cuộn {}", page.title);
                                }
                            }
                            for (item, &place) in items(&form.footer).zip(&foot) {
                                check_line(&at, item, place, face, width);
                                assert!(place.1.y + place.1.height <= foot_height, "{at}");
                            }
                            separate(&at, &foot);
                        });
                    }
                }
            }
        }
    }

    fn separate(at: &str, places: &[Place]) {
        let all: Vec<Spot> = places
            .iter()
            .flat_map(|p| p.0.into_iter().chain([p.1]))
            .collect();
        for (i, a) in all.iter().enumerate() {
            for b in all.iter().skip(i + 1) {
                assert!(!overlap(*a, *b), "{at}: {a:?} đè lên {b:?}");
            }
        }
    }

    /// Phím gạch chân: chỉ A đến Z, và không trùng nhau giữa những ô cùng hiện.
    #[test]
    fn every_access_key_is_a_letter_used_once_per_page() {
        for (name, view) in VIEWS {
            let form = (view.form)();
            for page in &form.pages {
                let mut seen = HashSet::new();
                for item in items(&page.rows).chain(items(&form.footer)) {
                    if item.kind == Kind::Line {
                        continue;
                    }
                    for text in [Some(item.text.as_str()), item.caption]
                        .into_iter()
                        .flatten()
                    {
                        let Some((_, after)) = text.split_once('&') else {
                            continue;
                        };
                        let key = after.chars().next().unwrap().to_ascii_uppercase();
                        assert!(key.is_ascii_uppercase(), "{name}: {text}");
                        assert!(seen.insert(key), "{name}, {}: trùng Alt+{key}", page.title);
                    }
                }
            }
        }
    }

    /// Chữ phải theo màu của Windows, kể cả khi DC đang có sẵn màu khác.
    #[test]
    fn labels_use_the_system_text_colour() {
        use windows::Win32::Graphics::Gdi::GetTextColor;
        for msg in [WM_CTLCOLORSTATIC, WM_CTLCOLORBTN] {
            unsafe {
                let dc = CreateCompatibleDC(None);
                SetTextColor(dc, COLORREF(0x0012_3456));
                common_proc(HWND::default(), msg, WPARAM(dc.0 as usize), LPARAM(0));
                assert_eq!(GetTextColor(dc).0, GetSysColor(COLOR_WINDOWTEXT));
                let _ = DeleteDC(dc);
            }
        }
    }

    /// Cửa sổ thật (không hiện ra): đổi mức phóng thì phông đổi theo và nút nào cũng đủ chỗ cho chữ.
    #[test]
    fn a_real_window_follows_the_zoom() {
        for (name, view) in VIEWS {
            let window = open(view).unwrap();
            fit(window, (view.monitor)(), None);
            for dpi in [96u32, 120, 144, 168, 192, 96] {
                let start = RECT::default();
                let zoom = WPARAM((dpi | dpi << 16) as usize);
                common_proc(
                    window,
                    WM_DPICHANGED,
                    zoom,
                    LPARAM(&raw const start as isize),
                );
                let pages = live(|l| l.form.pages.len()).unwrap();
                for page in 0..pages {
                    show_page(window, page);
                    let shown = live(|l| {
                        assert_eq!(l.dpi, dpi);
                        assert_eq!(l.font, system_font(dpi).unwrap(), "{name}");
                        let kinds: Vec<Kind> = l.form.items_mut().map(|i| i.kind).collect();
                        l.handles.iter().map(|h| h.1).zip(kinds).collect::<Vec<_>>()
                    });
                    for (hwnd, kind) in shown.unwrap() {
                        let style = unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32;
                        let push = matches!(kind, Kind::Button | Kind::DefaultButton);
                        let mark = matches!(kind, Kind::Check | Kind::Radio(_));
                        if style & WS_VISIBLE.0 == 0 || !(push || mark) {
                            continue;
                        }
                        let mut r = RECT::default();
                        unsafe { GetWindowRect(hwnd, &mut r) }.unwrap();
                        let mut need = windows::Win32::Foundation::SIZE {
                            cx: r.right - r.left,
                            cy: 0,
                        };
                        send(hwnd, BCM_GETIDEALSIZE, 0, &raw mut need as isize);
                        let text = crate::text_of(hwnd);
                        assert!(
                            need.cx <= r.right - r.left && need.cy <= r.bottom - r.top,
                            "{name} {dpi}: {text} cần {need:?}, có {r:?}"
                        );
                    }
                }
            }
            LIVE.set(None);
            let _ = unsafe { DestroyWindow(window) };
        }
    }

    /// Chỗ của ô đang nhập so với khung cuộn: mép trên, mép dưới, chiều cao khung.
    fn focus_in_view(window: HWND) -> (i32, i32, i32) {
        let (mut r, mut v) = (RECT::default(), RECT::default());
        unsafe {
            GetWindowRect(GetFocus(), &mut r).unwrap();
            GetWindowRect(item(window, ID_VIEW), &mut v).unwrap();
        }
        (r.top - v.top, r.bottom - v.top, v.bottom - v.top)
    }

    fn key(window: HWND, message: u32, key: u16) -> bool {
        let msg = MSG {
            hwnd: unsafe { GetFocus() },
            message,
            wParam: WPARAM(key.into()),
            lParam: LPARAM(1),
            ..Default::default()
        };
        let used = handled(window, &msg) || unsafe { IsDialogMessageW(window, &msg) }.as_bool();
        reveal(window);
        used
    }

    /// Cửa sổ thấp hơn nội dung: đi hết bằng phím Tab, ô nào cũng tự hiện ra trong khung.
    #[test]
    fn tab_scrolls_every_field_into_view() {
        let window = open(&SETTINGS).unwrap();
        fit(window, (SETTINGS.monitor)(), None);
        let (width, height) = (450, 260);
        let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOMOVE;
        unsafe { SetWindowPos(window, None, 0, 0, width, height, flags) }.unwrap();
        for page in 0..4 {
            show_page(window, page);
            assert!(can_scroll(), "trang {page}");
            let first = item(window, ID_TABS);
            let _ = unsafe { SetFocus(Some(first)) };
            let mut seen = HashSet::new();
            for _ in 0..60 {
                key(window, WM_KEYDOWN, VK_TAB.0);
                let now = unsafe { GetFocus() };
                if now == first {
                    break;
                }
                assert!(seen.insert(now.0), "trang {page}: quẩn quanh");
                if unsafe { IsChild(item(window, ID_VIEW), now) }.as_bool() {
                    let (top, bottom, shown) = focus_in_view(window);
                    let text = crate::text_of(now);
                    assert!(
                        top >= 0,
                        "trang {page}, {text}: {top}..{bottom} trong {shown}"
                    );
                    assert!(bottom <= shown || top <= shown / 2, "trang {page}, {text}");
                }
            }
            // Ba nút cuối luôn có trong vòng.
            for id in [crate::ID_CHECK, crate::ID_ABOUT, crate::ID_CLOSE] {
                assert!(
                    seen.contains(&item(window, id).0),
                    "trang {page}: thiếu {id}"
                );
            }
        }
        LIVE.set(None);
        let _ = unsafe { DestroyWindow(window) };
    }

    #[test]
    fn wheel_and_page_keys_scroll_and_never_change_a_choice() {
        let window = open(&SETTINGS).unwrap();
        (SETTINGS.ready)(window);
        let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOMOVE;
        unsafe { SetWindowPos(window, None, 0, 0, 450, 260, flags) }.unwrap();
        let now = || live(|l| l.scroll).unwrap();
        show_page(window, 1);
        let combo = item(window, crate::ID_TOGGLE);
        let chosen = send(combo, CB_GETCURSEL, 0, 0);
        let roll = |hwnd: HWND, by: i32| MSG {
            hwnd,
            message: WM_MOUSEWHEEL,
            wParam: WPARAM((by << 16) as u32 as usize),
            ..Default::default()
        };
        assert!(handled(window, &roll(combo, -120)));
        assert!(now() > 0);
        assert_eq!(send(combo, CB_GETCURSEL, 0, 0), chosen);
        assert!(handled(window, &roll(combo, 1200)));
        assert_eq!(now(), 0);
        let _ = unsafe { SetFocus(Some(item(window, crate::ID_RESCUE))) };
        assert!(key(window, WM_KEYDOWN, VK_NEXT.0));
        // Chuyển trang thì trang mới bắt đầu từ trên; thanh cuộn kéo tới đáy thì thấy hết.
        show_page(window, 0);
        assert_eq!(now(), 0);
        let end = WPARAM(SB_BOTTOM.0 as usize);
        page_proc(item(window, ID_VIEW), WM_VSCROLL, end, LPARAM(0));
        assert_eq!(live(|l| l.scroll + l.shown), live(|l| l.content));
        LIVE.set(None);
        let _ = unsafe { DestroyWindow(window) };
    }

    /// Phím gạch chân của nhãn đưa tới đúng ô của nó, và không tới ô của trang đang ẩn.
    #[test]
    fn access_keys_reach_their_own_field() {
        let window = open(&SETTINGS).unwrap();
        fit(window, (SETTINGS.monitor)(), None);
        let press = |letter: char| {
            let _ = unsafe { SetFocus(Some(item(window, crate::ID_CLOSE))) };
            key(window, WM_SYSCHAR, letter as u16);
            unsafe { GetFocus() }
        };
        // Alt+D của trang gõ tắt đang ẩn thì không được giành phím với trang này.
        show_page(window, 3);
        let apps = item(window, crate::ID_APP);
        let got = press('d');
        assert!(got == apps || unsafe { IsChild(apps, got) }.as_bool());
        show_page(window, 2);
        assert_eq!(press('d'), item(window, crate::ID_TEXT));
        assert_eq!(press('t'), item(window, crate::ID_NAME));
        LIVE.set(None);
        let _ = unsafe { DestroyWindow(window) };
    }
}
