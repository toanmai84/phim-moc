//! Tự viết hoa đầu câu, cả ở V lẫn E.
//!
//! Chỉ dựa vào chữ thật đứng trước con trỏ (xem [`starts_sentence`]): ô nào không cho đọc, ô khai là để nhập địa chỉ,
//! tên file, mật khẩu, tìm kiếm… thì để nguyên chữ thường. Ở V thì chữ hoa vào từ đang gõ như thể người dùng giữ
//! Shift; ở E thì bộ gõ chỉ gõ hộ đúng một chữ ấy.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use phimmoc_engine::starts_sentence;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_PACKET;
use windows::Win32::UI::TextServices::{
    IS_CHAT, IS_CHAT_WITHOUT_EMOJI, IS_DEFAULT, IS_NATIVE_SCRIPT, IS_PRIVATE, IS_TEXT, ITfContext,
    ITfEditSession, ITfEditSession_Impl, InputScope, TF_CONTEXT_EDIT_CONTEXT_FLAGS, TF_ES_READ,
    TF_ES_READWRITE, TF_ES_SYNC,
};
use windows::Win32::UI::WindowsAndMessaging::GetMessageTime;
use windows::core::{Result, implement};

use crate::service::{
    Busy, LOOK_BACK, Shared, caret, field_id, held, is_busy, is_imm32, is_read_only,
    keyboard_disabled, open_word, scopes, selected, units_before, update_or_give_up,
};
use crate::thread::ThreadBound;
use crate::{boxes, coding, guard};

#[derive(Default)]
pub(crate) struct Capitals {
    /// Người dùng bật, và ứng dụng này không bị loại.
    pub(crate) on: bool,
    /// Chữ vừa tự viết hoa, và chữ thường người dùng đã gõ: xoá lùi ngay sau đó thì trả lại nó.
    pub(crate) raised: Option<(char, char)>,
    /// Vừa trả lại chữ thường: ở đây người dùng không muốn viết hoa.
    refused: bool,
    /// Ô không cho thấy chữ vừa gõ vào nó (Google Docs, cửa sổ dòng lệnh trên web): ô trông rỗng chưa chắc đã rỗng.
    silent: bool,
    /// Ở E: phím nào, bấm lúc nào, đã hứa với Windows là sẽ nhận để viết hoa. Hỏi lại lúc phím tới thật mà câu trả lời
    /// khác đi thì mất phím.
    promised: Option<(u32, i32, char)>,
    /// Lúc phím chữ gần nhất đi thẳng tới ứng dụng.
    passed_at: Option<Instant>,
    /// Vài ký tự vừa đi thẳng tới ứng dụng: chữ trong ô chưa kết thúc bằng chúng thì ứng dụng còn đang chậm.
    tail: String,
}

impl Capitals {
    /// Phím `last` (`None`: không ra ký tự) vừa đi thẳng tới ứng dụng. `alone`: ngay sau phím trước, trong cùng một ô,
    /// không phải vừa kết thúc từ bộ gõ đang ghép. `back`: xoá lùi.
    pub(crate) fn passed(&mut self, last: Option<char>, alone: bool, back: bool) {
        const TAIL: usize = 4;
        if last.is_none() || !alone || self.tail.chars().count() >= TAIL {
            self.tail.clear();
        }
        self.tail.extend(last.filter(|_| self.on));
        self.raised = None;
        self.refused &= back || last.is_some_and(char::is_alphabetic);
        self.passed_at = self.on.then(Instant::now);
    }
}

/// Việc phải làm với một phím ở E.
pub(crate) enum Act {
    /// Gõ hộ chữ hoa này.
    Type(char),
    /// Trả lại chữ thường của chữ vừa viết hoa.
    Lower,
}

/// Phím `vk`, ra ký tự `c`, vừa tới ở E.
pub(crate) fn in_english(
    state: &Shared,
    ctx: &ITfContext,
    (vk, c): (u32, Option<char>),
    back: bool,
    repeat: bool,
) -> Option<Act> {
    /// Ứng dụng nhận chữ gõ thẳng ở một tiến trình khác thì lúc này chưa chắc đã cho thấy chữ ấy.
    const SHOWS: Duration = Duration::from_millis(500);
    let time = unsafe { GetMessageTime() };
    {
        let s = state.borrow();
        if !s.capitals.on {
            return None;
        }
        if let Some((key, at, capital)) = s.capitals.promised
            && (key, at) == (vk, time)
        {
            return Some(Act::Type(capital));
        }
        let inside = s.last_char.is_some_and(char::is_alphabetic)
            && s.last_field == field_id(Some(ctx))
            && s.capitals.passed_at.is_some_and(|at| at.elapsed() < SHOWS);
        if inside && !back || repeat || vk == u32::from(VK_PACKET.0) {
            return None;
        }
    }
    if keyboard_disabled(ctx) || is_read_only(ctx) {
        return None;
    }
    if back {
        let (capital, _) = state.borrow().capitals.raised?;
        let before = before_caret(state, ctx).ok().flatten()?;
        return before.0.ends_with(capital).then_some(Act::Lower);
    }
    let capital = raise(state, ctx, c?).ok().flatten()?;
    state.borrow_mut().capitals.promised = Some((vk, time, capital));
    Some(Act::Type(capital))
}

/// Chữ hoa của `c`, nếu nó sắp mở đầu một câu. `Busy`: ứng dụng còn bận với phím trước nên chưa đọc được.
pub(crate) fn raise(
    state: &Shared,
    ctx: &ITfContext,
    c: char,
) -> std::result::Result<Option<char>, Busy> {
    {
        let s = state.borrow();
        if !s.capitals.on || s.capitals.refused || !c.is_lowercase() {
            return Ok(None);
        }
    }
    let mut upper = c.to_uppercase();
    let (Some(capital), None) = (upper.next(), upper.next()) else {
        return Ok(None);
    };
    // Đang bật Caps Lock mà giữ Shift: cố ý viết thường.
    let [_, shift, _] = held();
    if shift {
        return Ok(None);
    }
    let Some((before, cut)) = before_caret(state, ctx)? else {
        return Ok(None);
    };
    let s = &mut *state.borrow_mut();
    if !shows(&before, &s.capitals.tail) {
        return Ok(None);
    }
    let same_field = s.last_field == field_id(Some(ctx));
    s.capitals.silent &= same_field;
    if before.trim_matches([' ', '\u{a0}']).is_empty() {
        let typed = s.last_char.is_some_and(|c| !c.is_control());
        s.capitals.silent |= typed && same_field;
        if s.capitals.silent {
            return Ok(None);
        }
    } else {
        s.capitals.silent = false;
    }
    Ok(starts_sentence(&before, cut).then_some(capital))
}

/// Ở E: gõ hộ `capital`. `false`: ô không nhận, để phím đi thẳng.
pub(crate) fn type_out(state: &Shared, ctx: &ITfContext, capital: char, typed: char) -> bool {
    let done = if is_imm32(ctx) {
        // Chữ chốt qua vùng ghép tới ô chậm hơn phím được thả qua: chữ sau sẽ vượt lên trước nó.
        boxes::type_char(capital)
    } else {
        state.borrow_mut().composed = capital.to_string();
        update_or_give_up(state, ctx, true)
    };
    let mut s = state.borrow_mut();
    s.capitals.promised = None;
    if done {
        s.capitals.raised = Some((capital, typed));
        s.capitals.tail.clear();
        s.capitals.tail.push(capital);
        s.capitals.passed_at = Some(Instant::now());
        // Như mọi chữ cái gõ ở E.
        s.engine.reset();
        s.engine.forget_sentence();
        s.went_back = false;
        s.last_char = Some(capital);
        s.last_field = field_id(Some(ctx));
        s.recent = None;
    }
    done
}

/// Ở E: thay chữ vừa viết hoa bằng chữ thường.
pub(crate) fn lower(state: &Shared, ctx: &ITfContext) -> bool {
    let Some((capital, typed)) = refuse(state) else {
        return false;
    };
    if is_imm32(ctx) {
        return boxes::replace_last(&capital.to_string(), &typed.to_string());
    }
    let session: ITfEditSession = Reopen {
        inner: ThreadBound::new((state.clone(), ctx.clone(), capital, typed)),
    }
    .into();
    let tid = state.borrow().client_id;
    let flags = TF_CONTEXT_EDIT_CONTEXT_FLAGS(TF_ES_SYNC.0 | TF_ES_READWRITE.0);
    let _ = unsafe { ctx.RequestEditSession(tid, &session, flags) };
    let opened = !state.borrow().composed.is_empty();
    opened && update_or_give_up(state, ctx, true)
}

/// Chữ `text` trong ô đã có `tail`, là các ký tự vừa gõ, ở cuối. Ứng dụng có thể tự đổi chữ hoa, chữ thường, hay dùng
/// dấu cách không ngắt.
fn shows(text: &str, tail: &str) -> bool {
    let plain = |c: char| match c {
        '\u{a0}' => ' ',
        c => c.to_lowercase().next().unwrap_or(c),
    };
    let mut text = text.chars().rev().map(plain);
    tail.chars().rev().all(|c| text.next() == Some(plain(c)))
}

/// Người dùng xoá lùi ngay sau chữ vừa viết hoa: lấy ra chữ hoa ấy và chữ thường đã gõ, ở đây thôi không viết hoa nữa.
pub(crate) fn refuse(state: &Shared) -> Option<(char, char)> {
    let mut s = state.borrow_mut();
    let raised = s.capitals.raised.take()?;
    s.capitals.refused = true;
    Some(raised)
}

/// Chữ đứng trước con trỏ, và nó có bị cắt ở đầu không. `None`: không đọc được, hoặc ô không phải để viết câu.
fn before_caret(
    state: &Shared,
    ctx: &ITfContext,
) -> std::result::Result<Option<(String, bool)>, Busy> {
    if is_imm32(ctx) {
        return Ok(boxes::before_caret().map(|text| (text, false)));
    }
    let tid = state.borrow().client_id;
    let found = Rc::new(Cell::new(None));
    let session: ITfEditSession = Look {
        inner: ThreadBound::new((ctx.clone(), found.clone())),
    }
    .into();
    let flags = TF_CONTEXT_EDIT_CONTEXT_FLAGS(TF_ES_SYNC.0 | TF_ES_READ.0);
    if is_busy(&unsafe { ctx.RequestEditSession(tid, &session, flags) }) {
        return Err(Busy);
    }
    Ok(found.take())
}

type Found = Rc<Cell<Option<(String, bool)>>>;

#[implement(ITfEditSession)]
struct Look {
    inner: ThreadBound<(ITfContext, Found)>,
}

impl ITfEditSession_Impl for Look_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        guard(|| {
            let (ctx, found) = self.inner.get()?;
            let Some(range) = selected(ctx, ec)? else {
                return Ok(());
            };
            // Ô không khai gì thì coi như ô thường.
            if !scopes(ctx, ec, &range)
                .unwrap_or_default()
                .iter()
                .all(takes_sentences)
            {
                return Ok(());
            }
            let (units, moved) = units_before(&range, ec)?;
            let text = coding::read(&units);
            // Ảnh, đối tượng nhúng, hay chữ không thuộc bảng mã đã chọn: không biết đứng trước là gì.
            if units.len() != moved || text.is_empty() != units.is_empty() {
                return Ok(());
            }
            // Khung soạn thảo trên web hay để sẵn một ký tự vô hình trong đoạn rỗng.
            let text = text.replace(['\u{200b}', '\u{2060}', '\u{feff}'], "");
            found.set(Some((text, moved >= LOOK_BACK)));
            Ok(())
        })
    }
}

fn takes_sentences(scope: &InputScope) -> bool {
    [
        IS_DEFAULT,
        IS_TEXT,
        IS_CHAT,
        IS_CHAT_WITHOUT_EMOJI,
        IS_NATIVE_SCRIPT,
        // Cửa sổ ẩn danh.
        IS_PRIVATE,
    ]
    .contains(scope)
}

/// Mở lại chữ vừa viết hoa thành từ đang gõ, với chữ thường thay vào.
#[implement(ITfEditSession)]
struct Reopen {
    inner: ThreadBound<(Shared, ITfContext, char, char)>,
}

impl ITfEditSession_Impl for Reopen_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        guard(|| {
            let (state, ctx, capital, typed) = self.inner.get()?;
            let Some(range) = caret(ctx, ec)? else {
                return Ok(());
            };
            let (units, _) = units_before(&range, ec)?;
            if !coding::read(&units).ends_with(*capital) {
                return Ok(());
            }
            let mut moved = 0;
            let back = -(coding::units(&capital.to_string()) as i32);
            unsafe { range.ShiftStart(ec, back, &mut moved, std::ptr::null())? };
            if moved != back {
                return Ok(());
            }
            open_word(state, ctx, ec, &range, typed.to_string())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slow_app_is_not_trusted() {
        assert!(shows("Xin chào. ", " "));
        assert!(shows("Xin chào.\u{a0}", ". "));
        assert!(shows("ONE. TWO ", "two "));
        assert!(shows("", ""));
        // Vừa gõ "a. b " mà ô mới có "a. ".
        assert!(!shows("a. ", ". b "));
        assert!(!shows("", "a"));
    }

    #[test]
    fn the_tail_holds_only_what_went_straight_to_the_app() {
        let mut capitals = Capitals {
            on: true,
            ..Default::default()
        };
        let mut tail = |last, alone| {
            capitals.passed(last, alone, false);
            capitals.tail.clone()
        };
        assert_eq!(tail(Some('a'), true), "a");
        assert_eq!(tail(Some('.'), true), "a.");
        assert_eq!(tail(Some(' '), false), " ");
        assert_eq!(tail(None, true), "");
        for c in "abcdefgh".chars() {
            assert!(tail(Some(c), true).ends_with(c));
        }
        assert_eq!(tail(Some('x'), true), "x");
    }
}
