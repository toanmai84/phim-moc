//! Bấm phím đổi V/E hai lần liền: chữa câu vừa gõ sai chế độ, ngay trước con trỏ.
//!
//! Chữa thế nào là việc của [`phimmoc_engine::Rescuer`]; ở đây chỉ đọc chữ trong ô nhập và thay đoạn đã đổi.

use std::cell::Cell;
use std::mem::ManuallyDrop;
use std::rc::Rc;
use std::time::Instant;

use phimmoc_engine::Extent;
use windows::Win32::UI::TextServices::{
    ITfContext, ITfEditSession, ITfEditSession_Impl, ITfRange, TF_ANCHOR_END, TF_ANCHOR_START,
    TF_CONTEXT_EDIT_CONTEXT_FLAGS, TF_DEFAULT_SELECTION, TF_ES_READWRITE, TF_ES_SYNC, TF_SELECTION,
};
use windows::core::{Result, implement};

use crate::service::{
    Shared, edit_when_free, focused_context, is_busy, is_imm32, open_word, same_object,
    set_english, settle_word, show_mode, takes_text, update_or_give_up,
};
use crate::thread::ThreadBound;
use crate::trace::trace;
use crate::{boxes, coding, guard, late};

/// Đọc nhiều nhất bao nhiêu đơn vị UTF-16 trước con trỏ. Ô nào có thứ không phải chữ trong đoạn dài thì thử
/// lại với đoạn ngắn.
const READ: [usize; 2] = [1000, 128];

/// Chữa câu ở ô đang gõ rồi đổi sang chế độ nên dùng tiếp. `false`: không có gì để chữa, hay phải đợi ứng dụng rảnh.
pub(crate) fn run(state: &Shared, ctx: Option<&ITfContext>) -> bool {
    let Some(ctx) = ctx.cloned().or_else(|| focused_context(state)) else {
        return false;
    };
    settle_word(state, Some(&ctx));
    if !takes_text(state, &ctx) {
        return false;
    }
    let fixed = if is_imm32(&ctx) {
        boxes::rescue(state)
    } else {
        in_context(state, &ctx)
    };
    trace!("chữa câu: {fixed:?}");
    if let Some(vietnamese) = fixed {
        set_english(state, !vietnamese);
    }
    fixed.is_some()
}

fn in_context(state: &Shared, ctx: &ITfContext) -> Option<bool> {
    let tid = state.borrow().client_id;
    let fixed = Answer::default();
    let session = |later: bool| -> ITfEditSession {
        RescueSession {
            inner: ThreadBound::new((state.clone(), ctx.clone(), fixed.clone())),
            later,
        }
        .into()
    };
    let flags = TF_CONTEXT_EDIT_CONTEXT_FLAGS(TF_ES_SYNC.0 | TF_ES_READWRITE.0);
    let asked = unsafe { ctx.RequestEditSession(tid, &session(false), flags) };
    if is_busy(&asked) {
        state.borrow_mut().rescue_asked = Some(Instant::now());
        let later = edit_when_free(ctx, tid, &session(true));
        trace!("ứng dụng đang bận, chữa câu sau: {later:?}");
        return fixed.get();
    }
    let Some(vietnamese) = fixed.get() else {
        trace!("không chữa: {asked:?}");
        return None;
    };
    update_or_give_up(state, ctx, true);
    Some(vietnamese)
}

/// Chữa xong thì nên gõ tiếp ở chế độ tiếng Việt không; `None` là không có gì để chữa.
type Answer = Rc<Cell<Option<bool>>>;

/// Mở lại đoạn cần thay thành từ đang gõ, với chữ đã chữa; người gọi chốt nó như mọi từ khác.
#[implement(ITfEditSession)]
struct RescueSession {
    inner: ThreadBound<(Shared, ITfContext, Answer)>,
    /// Đã phải xếp hàng đợi ứng dụng: người gọi không đợi, nên tự chốt và tự đổi chế độ.
    later: bool,
}

/// Đợi tới giờ thì người dùng còn muốn chữa không: chưa bấm phím nào khác, vẫn ở ô ấy, và chưa quá lâu.
fn is_still_wanted(state: &Shared, ctx: &ITfContext) -> bool {
    let asked = state.borrow_mut().rescue_asked.take();
    asked.is_some_and(|asked| asked.elapsed() <= late::BEHIND)
        && state.borrow().composed.is_empty()
        && focused_context(state).is_some_and(|now| same_object(&now, ctx))
}

impl ITfEditSession_Impl for RescueSession_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        guard(|| {
            let (state, ctx, fixed) = self.inner.get()?;
            if self.later && !is_still_wanted(state, ctx) {
                trace!("thôi chữa câu: đã gõ tiếp, đã sang ô khác hay đợi quá lâu");
                return Ok(());
            }
            let mut selection = [TF_SELECTION::default()];
            let mut fetched = 0u32;
            unsafe { ctx.GetSelection(ec, TF_DEFAULT_SELECTION, &mut selection, &mut fetched)? };
            let [first] = selection;
            let Some(range) = ManuallyDrop::into_inner(first.range) else {
                return Ok(());
            };
            let read = if unsafe { range.IsEmpty(ec)? }.as_bool() {
                READ.iter().find_map(|&size| read_before(&range, ec, size))
            } else {
                read_selected(&range, ec)
            };
            let Some((text, extent)) = read else {
                return Ok(());
            };
            let rescue = state.borrow_mut().rescue(&text, extent);
            let Some(rescue) = rescue else { return Ok(()) };
            let old = tail(&text, rescue.delete);
            let opened = select_tail(&range, ec, old).and_then(|found| {
                if found {
                    open_word(state, ctx, ec, &range, rescue.insert.clone())?;
                }
                Ok(found)
            });
            if matches!(opened, Ok(true)) {
                state.borrow_mut().rescued(&rescue);
                fixed.set(Some(rescue.vietnamese));
                if self.later {
                    update_or_give_up(state, ctx, true);
                    set_english(state, !rescue.vietnamese);
                    show_mode(state);
                }
            } else {
                state.borrow_mut().rescuer.forget();
            }
            opened.map(drop)
        })
    }
}

/// Thu `range` về đoạn `old` ở cuối nó; `false` nếu chữ trong ô không đúng như vậy.
fn select_tail(range: &ITfRange, ec: u32, old: &str) -> Result<bool> {
    let old = coding::wide(old);
    let back = -(old.len() as i32);
    let mut moved = 0;
    unsafe {
        range.Collapse(ec, TF_ANCHOR_END)?;
        range.ShiftStart(ec, back, &mut moved, std::ptr::null())?;
    }
    Ok(moved == back && read_all(range, ec, old.len())? == old)
}

/// `count` ký tự cuối của `text`.
pub(crate) fn tail(text: &str, count: usize) -> &str {
    let start = text.char_indices().rev().take(count).last();
    start.map_or("", |(at, _)| &text[at..])
}

/// Chữ trước con trỏ. `None`: đoạn ấy có thứ không phải chữ, vị trí bị lệch.
fn read_before(caret: &ITfRange, ec: u32, size: usize) -> Option<(String, Extent)> {
    let read = || {
        let mut moved = 0;
        let before = unsafe {
            let before = caret.Clone()?;
            before.Collapse(ec, TF_ANCHOR_START)?;
            before.ShiftStart(ec, -(size as i32), &mut moved, std::ptr::null())?;
            before
        };
        let moved = moved.unsigned_abs() as usize;
        let text = read_all(&before, ec, size)?;
        let whole = text.len() == moved;
        let extent = if moved >= size {
            Extent::Cut
        } else {
            Extent::Line
        };
        Ok::<_, windows::core::Error>(whole.then(|| (coding::read(&text), extent)))
    };
    read().ok().flatten()
}

/// Chữ đang bôi đen, nếu nằm gọn trong một dòng.
fn read_selected(range: &ITfRange, ec: u32) -> Option<(String, Extent)> {
    let units = read_all(range, ec, READ[0] + 1).ok()?;
    let text = coding::read(&units);
    let fits = units.len() <= READ[0] && !text.contains(is_break);
    fits.then_some((text, Extent::Selection))
}

/// Hết một dòng, một đoạn hay một ô của bảng.
pub(crate) fn is_break(c: char) -> bool {
    c.is_control() && c != '\t'
}

/// Tối đa `size` đơn vị đầu của `range`.
fn read_all(range: &ITfRange, ec: u32, size: usize) -> Result<Vec<u16>> {
    let mut buf = vec![0u16; size];
    let mut read = 0;
    unsafe { range.GetText(ec, 0, &mut buf, &mut read)? };
    buf.truncate(read as usize);
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::tail;

    #[test]
    fn the_tail_is_counted_in_letters() {
        assert_eq!(tail("chào em", 2), "em");
        assert_eq!(tail("gửi 😀 lít", 5), "😀 lít");
        assert_eq!(tail("ai", 9), "ai");
        assert_eq!(tail("ai", 0), "");
    }
}
