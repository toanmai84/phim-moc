//! Ứng dụng đang khựng (trang web nặng) chưa kịp xoá chữ mà người dùng đã xoá lùi rồi gõ tiếp.
//!
//! "Vieet", dấu cách, xoá lùi, "j" là "Việt": phím "j" mở lại từ vừa chốt. Nhưng trình duyệt xoá dấu cách ở một
//! tiến trình khác; "j" tới trước thì trong văn bản vẫn còn "Viêt ", và chữ thành "Viêtj". Đếm số lần xoá lùi
//! thì biết văn bản còn cũ, khi đó phím đứng đợi một chút (xem [`late`](crate::late)).

use std::cell::Cell;
use std::rc::Rc;

use phimmoc_engine::{MAX_WORD_KEYS, glues_word};
use windows::Win32::UI::TextServices::{
    ITfContext, ITfEditSession, ITfEditSession_Impl, TF_CONTEXT_EDIT_CONTEXT_FLAGS, TF_ES_READ,
    TF_ES_SYNC,
};
use windows::Win32::UI::WindowsAndMessaging::GetMessageTime;
use windows::core::{Result, implement};

use crate::guard;
use crate::service::{Shared, caret};
use crate::thread::ThreadBound;

/// Ứng dụng này không xoá lùi theo cách đã đếm: đợi hụt chừng ấy lần thì thôi hẳn.
const MAX_MISSES: u32 = 3;
/// Số ký tự đứng trước con trỏ được xem lại khi mở lại từ.
pub(crate) const SEEN: usize = MAX_WORD_KEYS + 1;

/// Từ vừa chốt, và số ký tự người dùng đã gõ thêm hay xoá bớt sau nó.
#[derive(Default)]
pub(crate) struct Behind {
    /// Chữ đứng trước từ ấy, đủ dài bằng phần [`notice`](Self::notice) được xem.
    ahead: Vec<char>,
    word: Vec<char>,
    after: isize,
    /// Lúc bấm phím đã đếm. Windows hỏi mỗi phím có khi hai lần: cùng một lúc mà chưa thả ra là cùng một phím.
    time: Option<i32>,
    /// Phím vừa rồi phải đợi.
    late: bool,
    misses: u32,
}

impl Behind {
    /// Từ sắp gõ, hay vừa mở lại, đứng sau `text`.
    pub(crate) fn stands_after(&mut self, text: &str) {
        let skipped = text.chars().count().saturating_sub(SEEN);
        self.ahead.clear();
        self.ahead.extend(text.chars().skip(skipped));
    }

    /// Vừa chốt `word` cùng một dấu cách hay dấu câu; `None`: không có từ nào để mở lại.
    pub(crate) fn start(&mut self, word: Option<&str>) {
        self.word.clear();
        self.word.extend(word.unwrap_or_default().chars());
        self.after = 1;
        self.time = Some(unsafe { GetMessageTime() });
    }

    /// Vừa thả một phím: phím sau là phím khác, dù tới cùng một nhịp đồng hồ.
    pub(crate) fn released(&mut self) {
        self.time = None;
    }

    /// Một phím vừa đi thẳng tới ứng dụng khi không gõ dở từ nào. `times`: phím giữ lâu thì Windows gộp lại.
    pub(crate) fn passed(&mut self, back: bool, times: isize) {
        let time = Some(unsafe { GetMessageTime() });
        if !self.word.is_empty() && self.time != time {
            self.after += if back { -times } else { times };
            self.time = time;
        }
    }

    /// `text`, chữ đứng trước con trỏ, không phải những gì phải còn lại. `was`: từ vừa chốt có lúc hiện ra như
    /// thế này trong khi gõ không.
    pub(crate) fn notice(&mut self, text: &[char], was: impl Fn(&str) -> bool) -> bool {
        self.late = self.misses < MAX_MISSES
            && !is_expected(text, &self.ahead, &self.word, self.after)
            && is_old(text, &self.word, self.after, was);
        self.late
    }

    /// Lần xem gần nhất thấy văn bản còn cũ. Chỉ trả lời một lần.
    pub(crate) fn take_late(&mut self) -> bool {
        std::mem::take(&mut self.late)
    }

    /// Đợi mãi mà văn bản không đổi.
    pub(crate) fn missed(&mut self) {
        self.misses += 1;
        self.word.clear();
    }
}

/// Sắp xoá lùi: nếu đang có vùng bôi đen (thanh địa chỉ tự điền phần gợi ý) thì phím ấy chỉ xoá vùng đó, chữ gõ
/// trước nó vẫn còn, không có gì để đợi.
pub(crate) fn before_backspace(state: &Shared, ctx: &ITfContext) {
    let tid = {
        let s = state.borrow();
        if s.behind.word.is_empty() || !s.reads_text {
            return;
        }
        s.client_id
    };
    let selected = Rc::new(Cell::new(false));
    let session: ITfEditSession = LookAtSelection {
        inner: ThreadBound::new((ctx.clone(), selected.clone())),
    }
    .into();
    let flags = TF_CONTEXT_EDIT_CONTEXT_FLAGS(TF_ES_SYNC.0 | TF_ES_READ.0);
    let _ = unsafe { ctx.RequestEditSession(tid, &session, flags) };
    if selected.get() {
        state.borrow_mut().behind.start(None);
    }
}

#[implement(ITfEditSession)]
struct LookAtSelection {
    inner: ThreadBound<(ITfContext, Rc<Cell<bool>>)>,
}

impl ITfEditSession_Impl for LookAtSelection_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        guard(|| {
            let (ctx, selected) = self.inner.get()?;
            selected.set(caret(ctx, ec)?.is_none());
            Ok(())
        })
    }
}

/// Văn bản đã đúng như phải còn lại. "đi đi", xoá cả từ sau: còn "đi ", giống hệt lúc ứng dụng chưa xoá gì sau một từ
/// "đi" duy nhất, nên phải xem cả chữ đứng trước.
fn is_expected(text: &[char], ahead: &[char], word: &[char], after: isize) -> bool {
    let left = word.len() as isize + after;
    if ahead.is_empty() || after > 0 || left < 0 {
        return false;
    }
    // Trang web đổi qua đổi lại giữa dấu cách thường và dấu cách không ngắt.
    let plain = |c: &char| if c.is_whitespace() { ' ' } else { *c };
    let all: Vec<char> = (ahead.iter().chain(&word[..left as usize]).map(plain)).collect();
    let text: Vec<char> = text.iter().map(plain).collect();
    all.ends_with(&text) && (all.len() == text.len() || text.len() >= SEEN)
}

fn is_old(text: &[char], word: &[char], after: isize, was: impl Fn(&str) -> bool) -> bool {
    let left = word.len() as isize + after;
    if word.is_empty() || after > 0 || left < 0 {
        return false;
    }
    let gap = text.iter().rev().take_while(|c| !glues_word(**c)).count();
    let text = &text[..text.len() - gap];
    let len = text.iter().rev().take_while(|c| glues_word(**c)).count();
    let last = &text[text.len() - len..];
    if gap > 0 {
        return last == word;
    }
    // Dài hơn: chưa xoá xong. Ngắn hơn, hay còn thiếu dấu: ngay cả từ vừa chốt cũng chưa tới nơi.
    len > 0
        && !word.iter().take(left as usize).eq(last)
        && (word.starts_with(last) || was(&last.iter().collect::<String>()))
}

#[cfg(test)]
mod tests {
    use super::{SEEN, is_expected, is_old};

    fn old(text: &str, word: &str, after: isize) -> bool {
        let chars = |s: &str| s.chars().collect::<Vec<_>>();
        let was = |s: &str| ["V", "Vi", "Vie"].contains(&s);
        is_old(&chars(text), &chars(word), after, was)
    }

    #[test]
    fn a_deleted_space_that_is_still_there_means_old_text() {
        assert!(old("xin Viêt ", "Viêt", 0));
        assert!(old("Viêt\u{a0}", "Viêt", 0));
        // Đã xoá cả dấu cách lẫn chữ "t" mà mới mất dấu cách, hoặc chưa mất gì.
        assert!(old("Viêt", "Viêt", -1));
        assert!(old("Viêt ", "Viêt", -1));
        assert!(old("Viê", "Viêt", -2));
        assert!(old("xin Vi", "Viêt", 0));
        assert!(old("xin Vie", "Viêt", 0));
        // Đã xoá hết cả từ.
        assert!(old("nh V", "Viêt", -4));
    }

    #[test]
    fn a_word_typed_twice_and_deleted_once_is_not_old() {
        let expected = |text: &str, ahead: &str, word: &str, after: isize| {
            let chars = |s: &str| s.chars().collect::<Vec<_>>();
            is_expected(&chars(text), &chars(ahead), &chars(word), after)
        };
        // "đi đi ", xoá cả "đi " sau.
        assert!(old("đi ", "đi", -2) && expected("đi ", "đi ", "đi", -2));
        assert!(expected("đi\u{a0}", "đi ", "đi", -2));
        assert!(expected("đi, ", "đi, ", "đi", -2));
        // Chưa xoá gì, hay mới xoá dấu cách.
        assert!(!expected("đi đi ", "đi ", "đi", -2));
        assert!(!expected("đi đi", "đi ", "đi", -2));
        assert!(!expected("xin Viêt ", "xin ", "Viêt", 0));
        assert!(!expected("đi ", "", "đi", -2));
        // Chỉ thấy phần cuối của đoạn dài.
        let long = "chúng ta cùng nhau ra biển chơi đi ";
        let seen: String = long.chars().skip(long.chars().count() - SEEN).collect();
        assert!(expected(&seen, &seen, "đi", -2));
        let more: String = format!("{long}đi ")
            .chars()
            .skip(long.chars().count() + 3 - SEEN)
            .collect();
        assert!(!expected(&more, &seen, "đi", -2));
    }

    #[test]
    fn text_that_caught_up_is_not_old() {
        assert!(!old("xin Viêt", "Viêt", 0));
        assert!(!old("Viê", "Viêt", -1));
        // Hai dấu cách, mới xoá một.
        assert!(!old("Viêt ", "Viêt", 1));
        // Con trỏ đã sang chỗ khác, hoặc ứng dụng đã đổi chữ, hoặc không cho đọc.
        assert!(!old("chỗ khác ", "Viêt", 0));
        assert!(!old("khác", "Viêt", -1));
        // Ứng dụng đã viết hoa.
        assert!(!old("VIÊT", "Viêt", 0));
        assert!(!old("", "Viêt", 0));
        assert!(!old("Viêt ", "", 0));
        assert!(!old("xin ", "Viêt", -4));
        assert!(!old("Vi ", "Viêt", -4));
        assert!(!old("Vi", "Viêt", -5));
    }
}
