//! Mô tả các ô của một cửa sổ và tính chỗ đặt theo cỡ chữ thật.
//!
//! Chữ không bao giờ bị thu nhỏ cho vừa màn hình: thiếu bề ngang thì xuống dòng, thiếu bề dọc thì các
//! danh sách thấp lại rồi phần nội dung cuộn được. Phần này không gọi Windows nên thử được mọi màn hình.

/// Bề ngang của một ô. Số đo tính ở cỡ chữ 100% (chữ cao 12 điểm ảnh).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Width {
    /// Vừa bằng chữ của ô.
    Text,
    Units(i32),
    /// Phần còn lại của dòng, ít nhất chừng này.
    Fill(i32),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Chữ, tự xuống dòng; luôn chừa ít nhất chừng này dòng.
    Label(i32),
    /// Chữ một dòng, dài quá thì có dấu ba chấm.
    Line,
    Title,
    Icon(i32),
    Check,
    /// Nút tròn; `true` là nút đầu nhóm.
    Radio(bool),
    Button,
    /// Nút mà phím Enter bấm.
    DefaultButton,
    Edit,
    /// Ô nhập nhiều dòng: thấp nhất, cao nhất muốn có, chỉ đọc.
    Text(i32, i32, bool),
    Pick,
    /// Vừa chọn vừa nhập được.
    PickOrType,
    /// Danh sách hai cột: thấp nhất, cao nhất muốn có.
    List(i32, i32),
}

pub(crate) struct Item {
    pub id: i32,
    pub kind: Kind,
    pub text: String,
    /// Nhãn đứng trên ô.
    pub caption: Option<&'static str>,
    pub width: Width,
    /// Đẩy sang mép phải.
    pub right: bool,
}

impl Item {
    pub fn new(kind: Kind, id: i32, text: &str) -> Self {
        let width = match kind {
            Kind::Text(..) | Kind::List(..) | Kind::Line | Kind::Edit => Width::Fill(120),
            Kind::Icon(side) => Width::Units(side),
            _ => Width::Text,
        };
        Self {
            id,
            kind,
            text: text.into(),
            caption: None,
            width,
            right: false,
        }
    }

    pub fn wide(mut self, width: Width) -> Self {
        self.width = width;
        self
    }

    pub fn under(mut self, caption: &'static str) -> Self {
        self.caption = Some(caption);
        self
    }

    pub fn at_right(mut self) -> Self {
        self.right = true;
        self
    }
}

pub(crate) fn label(text: &str) -> Item {
    Item::new(Kind::Label(1), -1, text)
}

pub(crate) fn check(id: i32, text: &str) -> Item {
    Item::new(Kind::Check, id, text)
}

pub(crate) fn button(id: i32, text: &str) -> Item {
    Item::new(Kind::Button, id, text)
}

/// Các ô xếp từ trái sang phải, hết chỗ thì xuống dòng.
pub(crate) struct Row {
    pub items: Vec<Item>,
    indent: i32,
    /// Khoảng trống phía trên.
    above: i32,
}

pub(crate) fn row(items: impl Into<Vec<Item>>) -> Row {
    Row {
        items: items.into(),
        indent: 0,
        above: 5,
    }
}

impl Row {
    pub fn indent(mut self, by: i32) -> Self {
        self.indent = by;
        self
    }

    pub fn after(mut self, space: i32) -> Self {
        self.above = space;
        self
    }
}

pub(crate) struct Page {
    pub title: &'static str,
    pub rows: Vec<Row>,
}

pub(crate) struct Form {
    /// Bề ngang phần trong của cửa sổ.
    pub width: i32,
    /// Hơn một trang thì có hàng thẻ để chọn.
    pub pages: Vec<Page>,
    /// Hàng nút cuối, không bao giờ cuộn mất.
    pub footer: Vec<Row>,
}

impl Form {
    pub fn page(&self, page: usize) -> &[Row] {
        self.pages.get(page).map_or(&[], |p| p.rows.as_slice())
    }

    /// Mọi ô: hết trang này tới trang khác, rồi hàng nút cuối.
    pub fn items_mut(&mut self) -> impl Iterator<Item = &mut Item> {
        self.pages
            .iter_mut()
            .flat_map(|p| &mut p.rows)
            .chain(&mut self.footer)
            .flat_map(|r| &mut r.items)
    }
}

pub(crate) fn items(rows: &[Row]) -> impl Iterator<Item = &Item> {
    rows.iter().flat_map(|r| &r.items)
}

/// Cỡ chữ đang dùng và cách đo chữ.
pub(crate) struct Face<'a> {
    /// Cỡ chữ, tính bằng điểm ảnh: 12 ở 100%.
    pub em: i32,
    /// Chiều cao một dòng chữ.
    pub line: i32,
    /// Bề ngang và chiều cao của chữ khi xuống dòng ở bề ngang đã cho; `true`: cỡ chữ của tên lớn.
    pub measure: &'a dyn Fn(&str, bool, i32) -> (i32, i32),
}

const NO_WRAP: i32 = i32::MAX / 4;
/// Ô vuông hay nút tròn, và khoảng cách tới chữ.
const MARK: i32 = 21;
const SIDE: i32 = 16;
const GAP: i32 = 8;

pub(crate) fn scale(em: i32, units: i32) -> i32 {
    (units * em + 6) / 12
}

impl Face<'_> {
    pub fn px(&self, units: i32) -> i32 {
        scale(self.em, units)
    }

    fn natural(&self, item: &Item) -> i32 {
        let text = |big| (self.measure)(&item.text, big, NO_WRAP).0 + self.px(2);
        match item.kind {
            Kind::Title => text(true),
            Kind::Check | Kind::Radio(_) => text(false) + self.px(MARK),
            Kind::Button | Kind::DefaultButton => (text(false) + self.px(24)).max(self.px(84)),
            _ => text(false),
        }
    }

    fn least(&self, item: &Item) -> i32 {
        let own = match item.width {
            Width::Text => self.natural(item),
            Width::Units(w) | Width::Fill(w) => self.px(w),
        };
        let caption = item
            .caption
            .map_or(0, |c| (self.measure)(c, false, NO_WRAP).0 + self.px(2));
        own.max(caption)
    }

    fn height(&self, item: &Item, width: i32, area: &dyn Fn(i32, i32) -> i32) -> i32 {
        let text = |big, width| (self.measure)(&item.text, big, width).1;
        match item.kind {
            Kind::Label(lines) => text(false, width).max(lines * self.line),
            Kind::Line => self.line,
            Kind::Title => text(true, width),
            Kind::Icon(side) => self.px(side),
            Kind::Check | Kind::Radio(_) => {
                (text(false, width - self.px(MARK)) + self.px(4)).max(self.px(20))
            }
            Kind::Button | Kind::DefaultButton => {
                (text(false, width - self.px(12)) + self.px(12)).max(self.px(28))
            }
            Kind::Edit | Kind::Pick | Kind::PickOrType => self.line + self.px(9),
            Kind::Text(min, want, _) | Kind::List(min, want) => area(min, want),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Spot {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Chỗ của nhãn đứng trên (nếu có) và của chính ô.
pub(crate) type Place = (Option<Spot>, Spot);

/// Xếp các hàng trong bề ngang `width`; trả về chỗ từng ô và tổng chiều cao.
fn flow(
    face: &Face,
    rows: &[Row],
    width: i32,
    area: &dyn Fn(i32, i32) -> i32,
) -> (Vec<Place>, i32) {
    let mut places = Vec::new();
    let mut y = 0;
    for (i, row) in rows.iter().enumerate() {
        if i > 0 {
            y += face.px(row.above);
        }
        let left = face.px(row.indent);
        let room = (width - left).max(1);
        let gap = face.px(GAP);
        let mut rest = row.items.as_slice();
        let mut first = true;
        while !rest.is_empty() {
            // Bao nhiêu ô đứng vừa trên dòng này.
            let mut used = 0;
            let mut count = 0;
            for item in rest {
                let need = face.least(item).min(room) + if count > 0 { gap } else { 0 };
                if count > 0 && used + need > room {
                    break;
                }
                used += need;
                count += 1;
            }
            let (line, after) = rest.split_at(count);
            rest = after;
            if !std::mem::take(&mut first) {
                y += face.px(6);
            }
            let fills = line.iter().filter(|i| matches!(i.width, Width::Fill(_)));
            let fills = fills.count() as i32;
            let spare = room - used;
            let captioned = line.iter().any(|i| i.caption.is_some());
            let above = |item: &Item| {
                if item.caption.is_some() {
                    face.line + face.px(3)
                } else {
                    0
                }
            };
            let mut x = left;
            let sized: Vec<(i32, i32)> = line
                .iter()
                .map(|item| {
                    let extra = match item.width {
                        Width::Fill(_) => spare / fills.max(1),
                        _ => 0,
                    };
                    let w = face.least(item).min(room) + extra;
                    (w, face.height(item, w, area))
                })
                .collect();
            let tall = line
                .iter()
                .zip(&sized)
                .map(|(item, (_, h))| above(item) + h)
                .max()
                .unwrap_or(0);
            let mut pushed = false;
            for (item, &(w, h)) in line.iter().zip(&sized) {
                if item.right && fills == 0 && !std::mem::replace(&mut pushed, true) {
                    x += spare;
                }
                let top = if captioned {
                    y + tall - h
                } else {
                    y + (tall - h) / 2
                };
                let caption = item.caption.map(|_| Spot {
                    x,
                    y: top - above(item),
                    width: w,
                    height: face.line,
                });
                places.push((
                    caption,
                    Spot {
                        x,
                        y: top,
                        width: w,
                        height: h,
                    },
                ));
                x += w + gap;
            }
            y += tall;
        }
    }
    (places, y)
}

/// Một trang trong khung cao `height`: danh sách giãn ra hay thấp lại cho vừa khung.
/// Chiều cao trả về lớn hơn `height` thì phải cuộn.
pub(crate) fn page(
    face: &Face,
    rows: &[Row],
    (width, height): (i32, i32),
    bar: i32,
) -> (Vec<Place>, i32) {
    let (places, total) = page_in(face, rows, width, height);
    if total <= height {
        return (places, total);
    }
    // Thanh cuộn chiếm một phần bề ngang.
    page_in(face, rows, width - bar, height)
}

fn page_in(face: &Face, rows: &[Row], width: i32, height: i32) -> (Vec<Place>, i32) {
    let (side, above, below) = (face.px(SIDE), face.px(12), face.px(6));
    let inner = width - 2 * side;
    let room = height - above - below;
    let least = flow(face, rows, inner, &|min, _| face.px(min)).1;
    let want = flow(face, rows, inner, &|_, want| face.px(want)).1;
    let areas = items(rows)
        .filter(|i| matches!(i.kind, Kind::Text(..) | Kind::List(..)))
        .count() as i32;
    let (mut places, total) = flow(face, rows, inner, &|min, max| {
        let (min, max) = (face.px(min), face.px(max));
        if room >= want {
            max + (room - want) / areas.max(1)
        } else if room > least {
            min + (max - min) * (room - least) / (want - least)
        } else {
            min
        }
    });
    move_by(&mut places, side, above);
    (places, total + above + below)
}

/// Hàng nút cuối, toạ độ tính từ mép trên của nó.
pub(crate) fn footer(face: &Face, rows: &[Row], width: i32) -> (Vec<Place>, i32) {
    if rows.is_empty() {
        return (Vec::new(), face.px(6));
    }
    let (side, above, below) = (face.px(SIDE), face.px(8), face.px(12));
    let (mut places, total) = flow(face, rows, width - 2 * side, &|min, _| face.px(min));
    move_by(&mut places, side, above);
    (places, total + above + below)
}

fn move_by(places: &mut [Place], x: i32, y: i32) {
    for (caption, spot) in places {
        for spot in caption.iter_mut().chain([spot]) {
            spot.x += x;
            spot.y += y;
        }
    }
}

/// Kích thước phần trong của cửa sổ: đủ cho trang dài nhất, nhưng không quá `room`.
/// `strip`: chiều cao hàng thẻ.
pub(crate) fn size(form: &Form, face: &Face, strip: i32, room: (i32, i32)) -> (i32, i32) {
    let width = face.px(form.width).min(room.0);
    let inner = width - 2 * face.px(SIDE);
    let tallest = form
        .pages
        .iter()
        .map(|p| flow(face, &p.rows, inner, &|_, want| face.px(want)).1)
        .max()
        .unwrap_or(0);
    let content = tallest + face.px(12) + face.px(6);
    let total = strip + content + footer(face, &form.footer, width).1;
    (width, total.min(room.1))
}
