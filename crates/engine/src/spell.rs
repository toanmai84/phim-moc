//! Sửa chữ viết sai chính tả khi đã gõ xong từ: lẫn hỏi với ngã ("suy nghỉ", "sữa chữa"), s với x, tr với ch,
//! d với gi, n với ng, c với t, "ngh" với "ng"…
//!
//! Khác với [`mend`](crate::mend), ở đây phím gõ ra đúng một chữ có thật hoặc đúng vần, chỉ là chữ khác. Nhiều
//! chữ có cả hai cách viết ("nghỉ", "nghĩ"), nên phải nhìn từ đứng cạnh. Bảng [`TABLE`] ghi lại điều đó:
//!
//! - Có chữ sai dù đứng ở đâu ("cũa", "dể"): sửa ngay, trừ vài chỗ chữ đó đúng ("củng cố", "vớ vẩn").
//! - Có chữ chỉ sai khi đứng sau, hay đứng trước, một từ nào đó: "suy nghỉ", "nghĩ ngơi". Từ quyết định đứng
//!   sau thì gõ xong từ sau mới quay lại sửa (xem [`Earlier`](crate::Earlier)).
//! - Chữ không có trong bảng, hay cặp chưa chắc, thì để yên.
//!
//! Bảng rút ra từ việc đếm các cặp từ liền nhau trong hơn 60 triệu chữ (Wikipedia và phụ đề phim): một cặp
//! phải gặp nhiều gấp ít nhất hai trăm lần cặp viết sai; cặp kém chắc hơn thì đã được duyệt từng cặp một.
//! Chữ sai mà cũng là một từ hay dùng ("đặt", "tìm", "bảng") thì từ đứng cạnh còn phải gắn chặt với chữ đúng,
//! vì nó có thể mở đầu một cụm khác: "đặt | sản phẩm", "tìm | năng lượng".
//! Từ ghép thật mà một nửa trông như lỗi ("khẩn trương | trình", "thuế suất | hiện hành", "ngâm trong | mộc
//! nhĩ") thì nằm ở hai cột "không sửa": từ ghép đứng bên nào cũng thắng cặp ở bên kia.
//! Mỗi dòng: `sai|luôn là|không sửa khi đứng sau|không sửa khi đứng trước|đúng<sau các từ này>trước các từ này|…`,
//! xếp theo thứ tự byte. `^` là đầu câu, `.` là dấu câu hay hết dòng.

use crate::real;
use crate::syllable::{self, Letter, Word};
use crate::{Options, ToneStyle, compose};

const TABLE: &str = include_str!("spelling.txt");

/// Đầu câu, sau dấu câu.
const START: &str = "^";
/// Dấu câu, hết dòng.
const STOP: &str = ".";

/// Chữ sai duy nhất được sửa khi viết hoa giữa câu. Còn lại là tên người, tên đất: Nguyễn Thị Khã, ông Trãi.
const SURNAME: &str = "nguyển";

/// Họ thường gặp: "nguyễn thị khã", "TRẦN VĂN SỮ" không viết hoa kiểu tên mà vẫn là tên.
const SURNAMES: &[&str] = &[
    "nguyễn", "trần", "lê", "phạm", "hoàng", "huỳnh", "phan", "vũ", "võ", "đặng", "bùi", "đỗ",
    "hồ", "ngô", "dương", "lý", "đinh", "trương", "đoàn", "lâm", "trịnh", "cao", "mai", "đào",
    "lương", "hà", "tạ", "châu", "thái", "tô", "lưu", "quách", "tăng", "kiều", "từ", "triệu",
];

/// Đứng ngay trước thì đủ chắc chữ sau là sai, dù từ sau nữa là gì: "suy nghỉ việc", "vất vã quá".
const SURE: &[&str] = &["suy", "vất", "thư"];

/// Hai chữ này là một từ: chữ sau của nó không rủ rê chữ kế tiếp. "Khả năng | xuất 150 chuyến" không phải
/// "năng suất", "nhu cầu | than" không phải "cầu thang".
const ONE_WORD: &[&str] = &[
    "khả năng",
    "chức năng",
    "tính năng",
    "kỹ năng",
    "kĩ năng",
    "nhu cầu",
    "yêu cầu",
    "bị bắt",
    "nắm bắt",
    "truy bắt",
    "vây bắt",
    "đuổi bắt",
    "ngày có",
    "tháng có",
    "năm có",
    "tuổi có",
    "chục có",
    "trăm có",
];

/// Hai từ sau đi với nhau thì từ đầu lại đúng: sửa thành (cột một), chữ đã gõ, từ kế, rồi các từ sau nữa.
const TAKEN_BACK: &[(&str, &str, &str, &str)] = &[
    ("đặc", "đặt", "biệt", "danh hiệu thự"),
    (
        "gián",
        "dán",
        "đoạn",
        "băng chat chữ code ghi link mã nhạc nhật phim thơ trích từ văn đã đầu",
    ),
    ("truyền", "chuyền", "thông", "minh"),
];

/// Nhớ một chỗ trong văn bản bằng bấy nhiêu chữ đứng trước nó.
const TAIL: usize = 48;
/// Nhớ bao nhiêu lần sửa gần nhất, và bao nhiêu chữ người dùng không cho sửa.
const MEMORY: usize = 16;

/// Dòng của một chữ trong [`TABLE`].
#[derive(Debug, Clone, Copy, Default)]
struct Entry {
    alone: &'static str,
    not_after: &'static str,
    not_before: &'static str,
    pairs: &'static str,
}

/// Chỗ bắt đầu của mỗi dòng trong [`TABLE`], tính sẵn lúc dịch.
static LINES: [u32; count_lines(TABLE.as_bytes())] = line_starts(TABLE.as_bytes());

const fn count_lines(text: &[u8]) -> usize {
    let (mut at, mut lines) = (0, 0);
    while at < text.len() {
        lines += (text[at] == b'\n') as usize;
        at += 1;
    }
    lines
}

const fn line_starts<const N: usize>(text: &[u8]) -> [u32; N] {
    let mut starts = [0; N];
    let (mut at, mut line) = (0, 1);
    while line < N {
        if text[at] == b'\n' {
            starts[line] = at as u32 + 1;
            line += 1;
        }
        at += 1;
    }
    starts
}

fn entry(word: &str) -> Option<Entry> {
    let rest = |start: u32| TABLE.get(start as usize..).unwrap_or_default();
    let key = |start: u32| {
        let bytes = rest(start).as_bytes();
        let end = bytes.iter().position(|&b| b == b'|').unwrap_or_default();
        &bytes[..end]
    };
    let at = LINES
        .binary_search_by(|&start| key(start).cmp(word.as_bytes()))
        .ok()?;
    let line = rest(*LINES.get(at)?).lines().next()?;
    let mut parts = line.splitn(5, '|').skip(1);
    Some(Entry {
        alone: parts.next()?,
        not_after: parts.next()?,
        not_before: parts.next()?,
        pairs: parts.next().unwrap_or_default(),
    })
}

fn has(list: &str, word: &str) -> bool {
    !word.is_empty() && list.split(' ').any(|w| w == word)
}

/// Một từ đứng cạnh: chữ thường, dấu đặt kiểu mới; rỗng là không rõ.
#[derive(Debug, Clone, Copy, Default)]
struct Beside<'a> {
    word: &'a str,
    /// Chữ của một tên riêng. Nó không cho biết từ thường đứng cạnh viết sai ("Hưng Yên | tỉnh", "thứ sử |
    /// Lý Thần"), chỉ cho biết từ đó viết đúng ("tỉnh | Sơn La").
    is_name: bool,
}

impl<'a> From<&'a str> for Beside<'a> {
    fn from(word: &'a str) -> Self {
        Self {
            word,
            is_name: false,
        }
    }
}

/// Chữ đúng của `word` khi đứng giữa `before` và `after`. `after` là `None`: chưa biết từ sau là gì.
fn right(before: Beside, word: &str, after: Option<Beside>) -> Option<&'static str> {
    let found = entry(word)?;
    let after_known = after.unwrap_or_default();
    if has(found.not_after, before.word) || has(found.not_before, after_known.word) {
        return None;
    }
    let pairs = || {
        found.pairs.split('|').filter_map(|pair| {
            let (right, sides) = pair.split_once('<')?;
            let (left, next) = sides.split_once('>')?;
            Some((right, left, next))
        })
    };
    if let Some((right, ..)) =
        pairs().find(|(_, left, _)| !before.is_name && has(left, before.word))
    {
        return Some(right);
    }
    if before.word.is_empty() && !found.not_after.is_empty() {
        return None;
    }
    if let Some((right, ..)) =
        pairs().find(|(.., next)| !after_known.is_name && has(next, after_known.word))
    {
        return Some(right);
    }
    let waits = after.is_none_or(|after| after.word.is_empty()) && !found.not_before.is_empty();
    (!found.alone.is_empty() && !waits).then_some(found.alone)
}

/// "nghành" → ngành, "ngề" → nghề, "gế" → ghế, "cính" → kính: sai luật viết phụ âm đầu.
fn with_right_initial(word: &str) -> Option<String> {
    let rest = |initial: &str| word.strip_prefix(initial).filter(|r| !r.is_empty());
    let is_front = |rest: &str| {
        let first = rest.chars().next().map(|c| syllable::take_apart(c).0);
        matches!(first, Some('e' | 'i'))
    };
    let fixed = if let Some(rest) = rest("ngh") {
        (!is_front(rest)).then(|| format!("ng{rest}"))
    } else if let Some(rest) = rest("ng") {
        is_front(rest).then(|| format!("ngh{rest}"))
    } else if let Some(rest) = rest("gh") {
        (!is_front(rest)).then(|| format!("g{rest}"))
    } else if let Some(rest) = rest("g") {
        // "Gét gô" là nói đùa, "gì" là "gi" rút gọn.
        (rest.starts_with(['ẻ', 'ẹ', 'ê', 'ế', 'ề', 'ể', 'ễ', 'ệ'])).then(|| format!("gh{rest}"))
    } else {
        rest("c")
            .filter(|rest| is_front(rest) && rest.chars().count() > 1)
            .map(|rest| format!("k{rest}"))
    }?;
    // "ngip", "cinh" không dấu thì có thể là chữ viết tắt, tên riêng.
    (!word.is_ascii() && real::is_attested(&read(&fixed))).then_some(fixed)
}

/// Chữ trong văn bản, tách thành các chữ cái và dấu thanh.
fn read(text: &str) -> Word {
    let mut word = Word::default();
    for c in text.chars() {
        let (base, mark, tone) = syllable::take_apart(c);
        if tone != syllable::Tone::None {
            word.tone = tone;
        }
        let mut letter = Letter::from_key(base);
        letter.mark = mark;
        word.letters.push(letter);
    }
    word
}

/// Chữ thường, dấu thanh đặt kiểu mới, như trong [`TABLE`].
fn plain(text: &str) -> String {
    let mut word = read(text);
    word.letters.iter_mut().for_each(|l| l.upper = false);
    syllable::render(&word, ToneStyle::Modern)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Case {
    Lower,
    Title,
    Upper,
}

impl Case {
    /// `None`: hoa thường lẫn lộn, là tên hay mã.
    fn of(text: &str) -> Option<Self> {
        let mut letters = text.chars();
        let first = letters.next()?.is_uppercase();
        let rest = letters.as_str();
        if rest.chars().all(char::is_lowercase) {
            Some(if first { Self::Title } else { Self::Lower })
        } else {
            (first && rest.chars().all(char::is_uppercase)).then_some(Self::Upper)
        }
    }

    fn apply(self, text: &str) -> String {
        match self {
            Self::Lower => text.to_owned(),
            Self::Upper => text.to_uppercase(),
            Self::Title => {
                let mut letters = text.chars();
                letters
                    .next()
                    .map(|c| c.to_uppercase().chain(letters).collect())
                    .unwrap_or_default()
            }
        }
    }
}

/// Dấu câu ngắt vế: từ sau nó không đi với từ trước nó.
fn is_break(c: char) -> bool {
    matches!(
        c,
        '.' | ',' | '!' | '?' | ';' | ':' | '"' | '-' | '“' | '”' | '…'
    ) || c.is_control()
}

fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\u{a0}')
}

/// Ký tự có thể đứng sát trước một từ thường. Sau dấu gạch nối, dấu chấm, chữ số thì là tên hay địa chỉ.
fn starts_word(c: char) -> bool {
    is_space(c)
        || c.is_control()
        || (is_break(c) && !matches!(c, '.' | '-'))
        || matches!(c, '(' | '[' | '‘')
}

/// Từ đứng cuối `text`, ngay trước một dấu cách, và phần chữ trước nó.
fn last_word(text: &str) -> Option<(&str, &str)> {
    let rest = text.strip_suffix(is_space)?;
    let at = rest.rfind(|c: char| !c.is_alphabetic()).map_or(0, |at| {
        at + rest[at..].chars().next().map_or(1, char::len_utf8)
    });
    let (before, word) = rest.split_at(at);
    // "x2 ", "a_b ", "đẹp@ngon ": không phải một từ.
    let alone = before
        .chars()
        .next_back()
        .is_none_or(|c| is_space(c) || is_break(c) || matches!(c, '(' | '[' | '‘'));
    (!word.is_empty() && alone).then_some((before, word))
}

/// Ngữ cảnh mà một từ sắp gõ sau `text` nhìn thấy.
fn side(text: &str, known: bool) -> String {
    if let Some((before, word)) = last_word(text) {
        let word = plain(word);
        // Phần lớn các từ dừng ở đây.
        if !ONE_WORD.iter().any(|two| two.ends_with(word.as_str())) {
            return word;
        }
        let two = last_word(before).map(|(_, first)| format!("{} {word}", plain(first)));
        return two
            .filter(|two| ONE_WORD.contains(&two.as_str()))
            .unwrap_or(word);
    }
    match text.trim_end_matches(is_space).chars().next_back() {
        None if known => START.to_owned(),
        Some(c) if is_break(c) => START.to_owned(),
        _ => String::new(),
    }
}

fn is_upper(text: &str) -> bool {
    text.chars().next().is_some_and(char::is_uppercase)
}

/// `text` dừng sau một tên riêng: "thành phố Hưng Yên ", "công nghệ SAN ". Một chữ viết hoa đứng lẻ thì chưa
/// chắc: "Ngân hàn", "Bệnh viện Chia sẽ".
fn ends_with_capital(text: &str) -> bool {
    last_word(text).is_some_and(|(before, word)| {
        Case::of(word) == Some(Case::Upper)
            || is_upper(word) && last_word(before).is_some_and(|(_, word)| is_upper(word))
    })
}

/// Mấy từ liền trước đều không dấu: người dùng đang gõ không dấu, hay gõ tiếng nước ngoài.
fn is_bare(text: &str) -> bool {
    const WORDS: usize = 4;
    let words = text
        .rsplit(|c: char| !c.is_alphabetic())
        .filter(|word| !word.is_empty());
    words.take(WORDS).filter(|word| word.is_ascii()).count() == WORDS
}

/// `text` dừng giữa một họ tên: "nguyễn thị ", "TRẦN VĂN ".
fn ends_with_name(text: &str) -> bool {
    let Some((before, middle)) = last_word(text) else {
        return false;
    };
    matches!(plain(middle).as_str(), "thị" | "văn")
        && last_word(before).is_some_and(|(_, w)| SURNAMES.contains(&plain(w).as_str()))
}

/// Những chữ đứng ngay trước từ đang gõ, và những gì người dùng đã không cho sửa.
#[derive(Debug, Default, Clone)]
pub(crate) struct Nearby {
    /// Chữ trước từ đang gõ; có thể chỉ là đoạn cuối.
    text: String,
    /// Đọc được đủ chữ đứng trước: trống nghĩa là đầu văn bản thật.
    known: bool,
    /// Từ cuối của `text` do người dùng vừa gõ, còn sửa được.
    own: bool,
    /// Từ cuối của `text` trước khi được sửa ngay lúc gõ xong nó.
    before_fix: Option<String>,
    /// Vừa xoá lùi về tới một chữ đã được sửa.
    went_back: bool,
    fixed: Vec<Fixed>,
    /// Người dùng đã gõ lại đúng chữ vừa bị sửa: để yên chữ đó.
    kept: Vec<String>,
}

/// Một lần sửa gần đây: chữ đứng trước, chữ sai và chữ đã thay vào.
#[derive(Debug, Clone, PartialEq)]
struct Fixed {
    place: String,
    wrong: String,
    right: String,
}

fn remember<T: PartialEq>(list: &mut Vec<T>, item: T) {
    list.retain(|old| *old != item);
    if list.len() >= MEMORY {
        list.remove(0);
    }
    list.push(item);
}

impl Nearby {
    /// Chữ thật trong văn bản, đứng ngay trước từ sắp gõ. `own`: từ cuối là từ người dùng vừa gõ.
    pub(crate) fn read(&mut self, text: &str, own: bool, is_final: bool) {
        let last = |text: &str| last_word(text).map(|(_, word)| plain(word));
        self.own &= own && last(text).is_some_and(|word| Some(word) == last(&self.text));
        self.known = !is_final || !text.is_empty();
        text.clone_into(&mut self.text);
    }

    /// Từ đứng ngay trước, cách một dấu cách: chữ thường, dấu đặt kiểu mới. Rỗng là không có hay không rõ.
    pub(crate) fn last(&self) -> String {
        last_word(&self.text).map_or_else(String::new, |(_, word)| plain(word))
    }

    /// Ngay trước là một từ rồi dấu chấm, không có dấu cách: "anh.", "backup.tar.".
    pub(crate) fn ends_with_file_name(&self) -> bool {
        let name = self.text.strip_suffix('.');
        name.is_some_and(|name| name.ends_with(|c: char| c.is_alphanumeric() || c == ')'))
    }

    /// Không có chữ nào đứng trước.
    pub(crate) fn open(&mut self) {
        self.known |= self.text.is_empty();
    }

    /// Không còn biết chữ đứng trước là gì.
    pub(crate) fn forget(&mut self) {
        self.text.clear();
        self.known = false;
        self.own = false;
        self.went_back = false;
    }

    /// Ứng dụng tự xoá chữ đứng trước.
    pub(crate) fn pop(&mut self) {
        self.text.pop();
        self.own = false;
        // Xoá chữ khác thì không phải là đòi lại chữ sai.
        if !self.fixed.is_empty() {
            let here = self.text.trim_end_matches(is_space);
            let start = here.trim_end_matches(char::is_alphabetic).len();
            let word = plain(&here[start..]);
            self.went_back |= self.fixed.iter().any(|f| f.right == word);
        }
    }

    /// Gõ xong một từ (`word` có thể rỗng) rồi tới ký tự `next`. `typed`: chữ trước khi được sửa.
    pub(crate) fn push(&mut self, typed: &str, word: &str, next: char, own: bool) {
        if !word.is_empty() {
            if typed != word {
                let fixed = Fixed {
                    place: tail(&self.text),
                    wrong: plain(typed),
                    right: plain(word),
                };
                remember(&mut self.fixed, fixed);
            } else if self.went_back
                && !self.fixed.is_empty()
                && self.is_same_place(&self.text, &plain(word))
            {
                remember(&mut self.kept, plain(word));
            }
            self.went_back = false;
        }
        self.own = own && !word.is_empty() && is_space(next);
        self.before_fix = (typed != word).then(|| typed.to_owned());
        self.text.push_str(word);
        self.text.push(next);
        if self.text.len() > 8 * TAIL {
            self.text = tail(&self.text);
        }
    }

    /// Chữ này vừa được sửa ở đúng chỗ này mà giờ lại gõ y như cũ.
    fn is_same_place(&self, before: &str, word: &str) -> bool {
        // Chưa xoá lùi thì chữ đứng trước phải đủ dài mới biết là cùng một chỗ: tin nhắn nào cũng có thể bắt
        // đầu như nhau.
        let sure = self.went_back || before.chars().count() > 12;
        sure && self.fixed.iter().any(|f| {
            // Lần sửa từ liền trước chỉ nhớ được đoạn ngắn hơn.
            let part = f.place.chars().count() > 12 && before.ends_with(f.place.as_str());
            f.wrong == word && (f.place == before || part)
        })
    }

    fn allows(&self, before: &str, word: &str) -> bool {
        !self.kept.iter().any(|w| w == word) && !self.is_same_place(before, word)
    }

    /// Chữ đúng của `text`, là từ vừa gõ xong. `next`: ký tự kết thúc nó.
    pub(crate) fn fix(&self, text: &str, next: char, options: &Options) -> Option<String> {
        let after = match next {
            c if is_space(c) => None,
            '.' | ',' | '!' | '?' | ';' | ':' => Some(STOP.into()),
            c if c.is_control() => Some(STOP.into()),
            ')' | ']' | '"' | '”' | '’' | '…' => Some("".into()),
            // "cũa-", "cũa/", "cũa@": có thể là một phần của tên, địa chỉ.
            _ => return None,
        };
        self.fix_after(&self.text, text, after, options)
    }

    fn fix_after(
        &self,
        before: &str,
        text: &str,
        after: Option<Beside>,
        options: &Options,
    ) -> Option<String> {
        let word = plain(text);
        let spelled = with_right_initial(&word);
        // Phần lớn các từ dừng ở đây.
        if spelled.is_none() && entry(&word).is_none() || !self.allows(before, &word) {
            return None;
        }
        if !before.chars().next_back().is_none_or(starts_word) {
            return None;
        }
        // "Tac gia lang man" đang gõ không dấu, "giá XAU" là chữ viết tắt: không dấu ở đó không phải là thiếu.
        let is_code = || {
            Case::of(text) == Some(Case::Upper)
                && last_word(before).is_some_and(|(_, w)| Case::of(w) != Some(Case::Upper))
        };
        if text.is_ascii() && (is_bare(before) || is_code()) {
            return None;
        }
        let case = Case::of(text)?;
        let side = side(before, self.known);
        let name = case == Case::Title && side != START;
        let spelled = spelled.filter(|_| !name);
        let word = spelled.as_deref().unwrap_or(&word);
        let found = if name {
            // Tên riêng giữa câu: từ đứng cạnh không nói lên gì.
            entry(word).filter(|_| word == SURNAME).map(|e| e.alone)
        } else if ends_with_name(before) {
            None
        } else {
            let side = Beside {
                word: &side,
                is_name: case == Case::Lower && ends_with_capital(before),
            };
            right(side, word, after)
        };
        let fixed = found.map(str::to_owned).or(spelled)?;
        let wanted = case.apply(&fixed);
        let shown = compose::transform(&compose::keys_for(&[], &wanted, options), options);
        (syllable::fold_tone(&shown) == syllable::fold_tone(&wanted)).then_some(shown)
    }

    /// Từ `word` vừa gõ xong cho biết từ ngay trước nó viết sai: chữ đang hiện, và chữ đúng.
    pub(crate) fn revise(&mut self, word: &str, options: &Options) -> Option<(String, String)> {
        if !self.own {
            return None;
        }
        let (before, earlier) = last_word(&self.text)?;
        let plain_word = plain(word);
        let after = Beside {
            word: &plain_word,
            is_name: is_upper(word) && !is_upper(earlier),
        };
        let back = (!after.is_name).then(|| self.take_back(before, earlier, after.word));
        if let Some((shown, typed)) = back.flatten() {
            let front = last_word(before).map_or("", |(front, _)| front);
            self.text = format!("{front}{typed} ");
            self.before_fix = None;
            return Some((shown, typed));
        }
        // "RAM giữ mã", "CAM kết nối": viết hoa cả mà từ sau viết thường thì là chữ viết tắt, không phải thiếu dấu.
        if earlier.is_ascii()
            && Case::of(earlier) == Some(Case::Upper)
            && Case::of(word) != Some(Case::Upper)
        {
            return None;
        }
        // "Lẫn trốn": lúc sửa "lẩn" chỉ mới thấy từ trước, giờ từ sau cho biết chữ gốc đúng.
        let restored = self.before_fix.take().filter(|typed| {
            entry(&plain(typed)).is_some_and(|e| {
                has(e.not_before, after.word)
                    && last_word(before).is_none_or(|(_, w)| !SURE.contains(&plain(w).as_str()))
            })
        });
        if let Some(typed) = restored {
            let earlier = earlier.to_owned();
            self.text = format!("{before}{typed} ");
            return Some((earlier, typed));
        }
        let fixed = self.fix_after(before, earlier, Some(after), options)?;
        let (before, earlier) = (before.to_owned(), earlier.to_owned());
        if fixed == earlier {
            return None;
        }
        let place = Fixed {
            place: tail(&before),
            wrong: plain(&earlier),
            right: plain(&fixed),
        };
        remember(&mut self.fixed, place);
        self.text = format!("{before}{fixed} ");
        Some((earlier, fixed))
    }
}

impl Nearby {
    /// "Đặt biệt" đã sửa thành "đặc biệt", rồi `after` cho biết là "đặt | biệt danh".
    fn take_back(&self, before: &str, middle: &str, after: &str) -> Option<(String, String)> {
        let (front, first) = last_word(before)?;
        let (shown, next) = (plain(first), plain(middle));
        let (right, wrong, ..) = TAKEN_BACK.iter().find(|(right, _, second, thirds)| {
            *right == shown && *second == next && has(thirds, after)
        })?;
        let place = tail(front);
        let ours = |f: &Fixed| f.right == *right && f.wrong == *wrong && f.place == place;
        if !self.fixed.iter().any(ours) {
            return None;
        }
        let typed = Case::of(first)?.apply(wrong);
        let space = before.chars().next_back()?;
        Some((
            format!("{first}{space}{middle}"),
            format!("{typed}{space}{middle}"),
        ))
    }
}

fn tail(text: &str) -> String {
    let skip = text.chars().count().saturating_sub(TAIL);
    text.chars().skip(skip).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Engine, InputMethod, convert};

    fn typed(text: &str, method: InputMethod) -> String {
        let options = Options {
            input_method: method,
            ..Options::default()
        };
        let mut keys = String::new();
        for part in text.split_inclusive(|c: char| !c.is_alphabetic()) {
            let word = part.trim_end_matches(|c: char| !c.is_alphabetic());
            keys.extend(compose::keys_for(&[], word, &options));
            keys.push_str(&part[word.len()..]);
        }
        convert(&keys, &options)
    }

    fn check(cases: &[(&str, &str)]) {
        for method in [InputMethod::Telex, InputMethod::Vni] {
            for (wrong, right) in cases {
                assert_eq!(typed(wrong, method), *right, "{method:?}: {wrong}");
            }
        }
    }

    fn keeps(cases: &[&str]) {
        let same: Vec<_> = cases.iter().map(|text| (*text, *text)).collect();
        check(&same);
    }

    #[test]
    fn the_table_is_sorted_and_well_formed() {
        assert!(TABLE.ends_with('\n') && !TABLE.contains('\r'));
        let mut last = "";
        for (line, &start) in TABLE.lines().zip(&LINES) {
            assert_eq!(TABLE[start as usize..].lines().next(), Some(line));
            let word = line.split('|').next().unwrap_or_default();
            assert!(last.as_bytes() < word.as_bytes(), "{last} rồi tới {word}");
            last = word;
            let entry = entry(word).unwrap_or_default();
            let mut rights = vec![entry.alone];
            for pair in entry.pairs.split('|').filter(|p| !p.is_empty()) {
                let (right, sides) = pair.split_once('<').unwrap_or_default();
                assert!(sides.contains('>'), "{line}");
                rights.push(right);
            }
            for text in rights.into_iter().filter(|r| !r.is_empty()).chain([word]) {
                assert_eq!(plain(text), text, "{line}");
            }
            assert!(!entry.alone.is_empty() || !entry.pairs.is_empty(), "{word}");
        }
        assert_eq!(LINES.len(), TABLE.lines().count());
        assert!(entry("không").is_none() && entry("").is_none() && entry("ỹỹỹỹ").is_none());
    }

    /// Văn bản dùng để đếm có lẫn chữ Hán, chữ Hy Lạp và chữ hỏng bảng mã. Chúng không được lọt vào bảng.
    #[test]
    fn the_table_holds_only_vietnamese_letters() {
        const LETTERS: &str = "abcdefghijklmnopqrstuvwxyzàáâãèéêìíòóôõùúýăđĩũơưạảấầẩẫậắằẳẵặẹẻẽếềểễệỉịọỏốồổỗộớờởỡợụủứừửữựỳỵỷỹ";
        for line in TABLE.lines() {
            let strange = line
                .chars()
                .find(|&c| !LETTERS.contains(c) && !" |<>^.*".contains(c));
            assert_eq!(strange, None, "{line}");
        }
    }

    /// Bài Wikipedia ngắn lặp đi lặp lại "được Ruiz mô tả", "Diels miêu tả": tên riêng cũng thành cặp hay gặp.
    #[test]
    fn every_right_word_is_a_vietnamese_syllable() {
        for line in TABLE.lines() {
            let entry = entry(line.split('|').next().unwrap_or_default()).unwrap_or_default();
            let pairs = entry.pairs.split('|').filter_map(|p| p.split_once('<'));
            let rights = pairs.map(|(right, _)| right).chain([entry.alone]);
            for right in rights.filter(|right| !right.is_empty()) {
                assert!(real::is_attested(&read(right)), "{line}");
            }
        }
    }

    /// Sửa rồi thì thôi: chữ đã sửa đứng đúng chỗ đó không được đổi tiếp.
    #[test]
    fn a_corrected_word_stays_corrected() {
        for line in TABLE.lines() {
            let word = line.split('|').next().unwrap_or_default();
            for pair in entry(word).unwrap_or_default().pairs.split('|') {
                let Some((fixed, sides)) = pair.split_once('<') else {
                    continue;
                };
                let (left, next) = sides.split_once('>').unwrap_or_default();
                for before in left.split(' ').filter(|w| !w.is_empty()) {
                    let again = right(before.into(), fixed, None);
                    assert!(again.is_none(), "{before} {word} → {fixed} → {again:?}");
                }
                for after in next.split(' ').filter(|w| !w.is_empty()) {
                    let again = right("".into(), fixed, Some(after.into()));
                    assert!(again.is_none(), "{word} {after} → {fixed} → {again:?}");
                }
            }
        }
    }

    #[test]
    fn hook_and_tilde_are_told_apart() {
        check(&[
            ("em suy nghỉ mãi ", "em suy nghĩ mãi "),
            ("nghĩ ngơi đi anh ", "nghỉ ngơi đi anh "),
            ("sữa chữa nhà cửa ", "sửa chữa nhà cửa "),
            ("chia sẽ với em ", "chia sẻ với em "),
            ("anh sẻ đến ", "anh sẽ đến "),
            ("vui vẽ lắm ", "vui vẻ lắm "),
            ("cũa tôi, dể thương ", "của tôi, dễ thương "),
            ("nữa đêm rồi ", "nửa đêm rồi "),
            ("còn gì nửa không ", "còn gì nữa không "),
            ("kỷ thuật, kỹ niệm ", "kỹ thuật, kỷ niệm "),
            ("SUY NGHỈ CŨA TÔI ", "SUY NGHĨ CỦA TÔI "),
            ("Củng vậy thôi. ", "Cũng vậy thôi. "),
            ("Nguyển Văn A ", "Nguyễn Văn A "),
            ("anh Nguyển ", "anh Nguyễn "),
        ]);
    }

    #[test]
    fn other_common_misspellings_are_corrected() {
        check(&[
            ("sử lý dữ liệu ", "xử lý dữ liệu "),
            ("xử dụng ", "sử dụng "),
            ("bổ xung thêm ", "bổ sung thêm "),
            ("sản suất ", "sản xuất "),
            ("câu truyện này ", "câu chuyện này "),
            ("trân thành cảm ơn ", "chân thành cảm ơn "),
            ("dải quyết xong ", "giải quyết xong "),
            ("tôi khôn biết ", "tôi không biết "),
            ("cảnh sác ", "cảnh sát "),
            ("nghành nghề ", "ngành nghề "),
            ("Nghành y ", "Ngành y "),
            ("cái gế ", "cái ghế "),
            ("ngề nghiệp ", "nghề nghiệp "),
            ("uống riệu ", "uống rượu "),
        ]);
    }

    #[test]
    fn words_that_are_right_stay() {
        keeps(&[
            "củng cố kiến thức ",
            "lủng củng, vớ vẩn, vẩn vơ ",
            "đả đảo, ẩu đả, đả kích ",
            "em đang nghỉ ở nhà, anh nghĩ gì ",
            "một nửa, hơn nửa, lần nữa ",
            "chim sẻ, chia sẻ ",
            "sữa tươi, sửa xe ",
            "Nguyễn Trãi, ông Trãi, Chử Đồng Tử ",
            "cơn bão, bảo vệ ",
            "thay tã cho bé, mặc tã ",
            "kẽ hở, khe kẽ ",
            "đỗ xe, đổ rác ",
            "Hồng Kông, gét gô ",
            "bửa củi ",
            "gây gổ, mâm cỗ, xanh biếc ",
            "những cảm xúc tích cực ",
            "thứ sử Lý Thần ",
            "Nguyễn-Trãi, bán lẻ là chính ",
            "quy hoạch chung thành phố ",
            "tự ý nghỉ việc ",
            "nửa đùa nửa thật ",
            "bạn bè đặt biệt danh ",
            "hai kẽ nứt, mồ mả ông bà ",
        ]);
    }

    /// Từ sau có thể mở đầu một cụm khác: "đặt | sản phẩm" không phải là "đặc sản".
    #[test]
    fn the_next_word_may_start_another_phrase() {
        keeps(&[
            "khách muốn đặt sản phẩm này ",
            "luôn đặt quyền lợi khách hàng lên đầu ",
            "cần đặt điểm dừng ở đây ",
            "đi tìm năng lượng mới ",
            "tìm ẩn số của phương trình ",
            "nhớ ghi chuyển khoản cho em ",
            "mở bảng địa chỉ ra ",
            "thêm bảng quyền vào ",
            "bảng chất lượng sản phẩm ",
            "dành quyền chọn cho khách ",
            "dành giải pháp cho anh ",
            "đọc giả thuyết này đi ",
            "hàng giao động vật sống ",
            "sở hữu chung quốc gia ",
        ]);
    }

    #[test]
    fn either_spelling_makes_sense() {
        keeps(&[
            "mai em nghỉ anh nhé ",
            "tuần sau nghỉ em về quê ",
            "lớp mình được nghỉ thế nào ",
            "em vẽ như trong sách ",
            "anh vẽ là em thấy vui ",
            "hôm nay bão ông ạ ",
            "đêm bão mẹ con ôm nhau ",
            "lấy cho em nửa đi anh ",
            "giá này rẻ phải không ",
            "quả chín mùi thơm ",
            "nước mắc lắm ",
            "bà ấy chửa được ba tháng ",
        ]);
    }

    /// Cụm hay gặp ở màn hình, tài liệu mà bảng từng sửa nhầm.
    #[test]
    fn everyday_office_phrases_stay() {
        keeps(&[
            "cập nhật bảng giá, cập nhật bảng lương",
            "cho phép tắt phím nóng, cho phép tắt máy",
            "dán đoạn văn vào đây, dán đoạn mã này",
            "ở cuối đầu vào",
            "có vẽ khung quanh ô",
            "RAM giữ mã, CAM kết nối",
        ]);
        check(&[
            ("dán đoạn liên lạc ", "gián đoạn liên lạc "),
            ("quy tắt ", "quy tắc "),
            ("có vẽ như ", "có vẻ như "),
            ("cuối đầu chào ", "cúi đầu chào "),
        ]);
    }

    #[test]
    fn rare_words_are_words() {
        keeps(&[
            "tiếng chim lảnh lót ",
            "người bải hoải ",
            "ăn nói bỗ bã ",
            "dẩu môi lên ",
            "ngồi tẽ ngô ",
            "tãi thóc ra sân ",
            "thụt bễ lò rèn ",
            "vận bĩ cực ",
            "nói nhỏ nhẻ ",
            "nước lõng bõng ",
        ]);
    }

    #[test]
    fn names_are_never_corrected() {
        keeps(&[
            "Nguyễn Thị Khã ",
            "Trần Văn Sữ ",
            "Lê Thị Lữa ",
            "Phan Văn Tữu ",
            "gặp anh Khã ở chợ ",
            "NGUYỄN THỊ KHÃ ",
            "nguyễn thị khã ",
        ]);
        check(&[
            ("Nguyển Thị Khã ", "Nguyễn Thị Khã "),
            ("gặp Nguyển Văn A ", "gặp Nguyễn Văn A "),
        ]);
    }

    /// Như ô nhập thật: đọc lại chữ đứng trước, gõ một từ rồi kết thúc nó.
    fn word(engine: &mut Engine, doc: &mut String, keys: &str, recent: Option<&str>) {
        engine.read_before(doc, false, recent);
        for key in keys.chars() {
            engine.push_key(key);
        }
        let shown = engine
            .restored(Some(' '))
            .unwrap_or_else(|| engine.current_word().to_owned());
        if let Some(text) = engine.end_word(' ').and_then(|e| e.replaces(doc)) {
            let keep = doc.chars().count() - text.chars().count();
            *doc = doc.chars().take(keep).collect::<String>() + &text;
        }
        doc.push_str(&shown);
        doc.push(' ');
        engine.reset();
    }

    #[test]
    fn typing_the_word_again_keeps_it() {
        let mut engine = Engine::default();
        let mut doc = String::new();
        word(&mut engine, &mut doc, "cuxa", None);
        assert_eq!(doc, "của ");
        while doc.pop().is_some() {
            engine.backspace();
        }
        word(&mut engine, &mut doc, "cuxa", Some("cuxa"));
        assert_eq!(doc, "cũa ");
        // Từ đó về sau thì để yên.
        word(&mut engine, &mut doc, "cuxa", Some("cuxa"));
        assert_eq!(doc, "cũa cũa ");
    }

    #[test]
    fn a_name_after_the_word_does_not_hide_the_mistake() {
        check(&[
            ("chính phũ Việt Nam", "chính phủ Việt Nam"),
            ("cộng sãn Việt Nam", "cộng sản Việt Nam"),
        ]);
        keeps(&["thứ sử Lý Thần ", "Thật phũ Lan ạ"]);
    }

    #[test]
    fn the_next_word_can_undo_a_correction() {
        keeps(&[
            "làm cho ôn dịch lan ra",
            "đang lẩn trốn.",
            "ngày lẩn trốn.",
            "quân ngủ say.",
        ]);
        check(&[
            ("ngày lẩn lộn.", "ngày lẫn lộn."),
            ("suy nghỉ việc đó", "suy nghĩ việc đó"),
        ]);
    }

    #[test]
    fn deleting_something_else_is_not_insisting() {
        let mut engine = Engine::default();
        for _ in 0..3 {
            // Mỗi lượt một ô trống mới, lỡ bấm xoá lùi rồi mới gõ.
            let mut doc = String::new();
            engine.read_before("", false, None);
            engine.backspace();
            word(&mut engine, &mut doc, "cuxa", None);
            assert_eq!(doc, "của ");
            word(&mut engine, &mut doc, "em", Some("cuxa"));
        }
    }

    #[test]
    fn the_word_before_can_be_insisted_on() {
        let mut engine = Engine::default();
        let mut doc = String::new();
        word(&mut engine, &mut doc, "nghix", None);
        word(&mut engine, &mut doc, "ngowi", Some("nghix"));
        assert_eq!(doc, "nghỉ ngơi ");
        while doc.pop().is_some() {
            engine.backspace();
        }
        word(&mut engine, &mut doc, "nghix", None);
        word(&mut engine, &mut doc, "ngowi", Some("nghix"));
        assert_eq!(doc, "nghĩ ngơi ");
    }

    #[test]
    fn words_the_user_did_not_just_type_are_left_alone() {
        let mut engine = Engine::default();
        let mut doc = "nghĩ ".to_owned();
        word(&mut engine, &mut doc, "ngowi", None);
        assert_eq!(doc, "nghĩ ngơi ");
    }

    #[test]
    fn a_corrected_word_can_be_edited_again() {
        let mut engine = Engine::default();
        engine.read_before("", false, None);
        for key in "cuxa".chars() {
            engine.push_key(key);
        }
        assert_eq!(engine.restored(Some(' ')).as_deref(), Some("của"));
        engine.end_word(' ');
        engine.reset();
        engine.backspace();
        assert!(engine.resume("cuxa", "của"));
        engine.push_key('s');
        assert_eq!(engine.current_word(), "cúa");
    }

    #[test]
    fn it_can_be_turned_off() {
        let options = Options {
            fix_spelling: false,
            ..Options::default()
        };
        assert_eq!(convert("suy nghir cuxa ", &options), "suy nghỉ cũa ");
        let options = Options {
            spell_check: false,
            ..Options::default()
        };
        assert_eq!(convert("suy nghir cuxa ", &options), "suy nghỉ cũa ");
    }

    #[test]
    fn a_field_that_cannot_be_corrected_waits_for_nothing() {
        let mut engine = Engine::default();
        engine.set_final(true);
        engine.read_before("em ", false, None);
        for key in "cungr".chars() {
            engine.push_key(key);
        }
        assert_eq!(engine.restored(Some(' ')), None, "có thể là củng cố");
        assert_eq!(engine.restored(Some('.')).as_deref(), Some("cũng"));
    }

    #[test]
    fn old_tone_style_is_kept() {
        let options = Options {
            tone_style: ToneStyle::Old,
            ..Options::default()
        };
        assert_eq!(
            convert("thoar thuaajn, khoex ", &options),
            "thỏa thuận, khỏe "
        );
    }
}
