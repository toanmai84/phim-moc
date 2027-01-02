//! Chữa câu vừa gõ: quên bật V ("hoom nay toi ddi hocj") hay quên tắt ("Thí í the bét").
//!
//! Người dùng phải bảo thì mới chữa, nên được đoán mạnh tay hơn lúc đang gõ; nhưng chữ đã đúng thì để yên,
//! và bảo thêm lần nữa thì trả lại như cũ.

use crate::sentence::is_link;
use crate::{Engine, InputMethod, Options, compose, words};

/// Chữ thay cho đoạn cuối của đoạn văn bản đã xem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rescue {
    /// Số ký tự cuối cần xoá.
    pub delete: usize,
    pub insert: String,
    /// Chữa xong thì nên gõ tiếp ở chế độ tiếng Việt.
    pub vietnamese: bool,
    /// Từ tiếng Anh vừa được trả lại ở cuối câu Việt, và có đúng là nên giữ như thế không (xem [`Engine::heed`]).
    pub(crate) lesson: Option<(String, bool)>,
}

/// Đoạn chữ đưa cho [`Rescuer::rescue`] lấy ở đâu ra.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Extent {
    /// Từ đầu dòng tới con trỏ.
    Line,
    /// Như trên, nhưng dòng dài quá nên bị cắt ngang ở đầu.
    Cut,
    /// Đúng phần người dùng bôi đen: xét hết, dài mấy cũng xét.
    Selection,
}

/// Nhớ lần chữa vừa rồi, để bảo thêm lần nữa thì trả lại như cũ.
#[derive(Debug, Default)]
pub struct Rescuer {
    last: Option<Last>,
}

#[derive(Debug)]
struct Last {
    before: String,
    after: String,
    /// Chế độ gõ trước khi chữa.
    vietnamese: bool,
    /// Từ tiếng Anh ở cuối câu Việt.
    word: Option<String>,
}

impl Rescuer {
    /// `text`: chữ đứng trước con trỏ trên dòng này, hoặc chữ đang bôi đen. `None`: không có gì để chữa.
    pub fn rescue(&mut self, text: &str, extent: Extent, options: &Options) -> Option<Rescue> {
        if let Some(last) = self.last.take().filter(|last| text.ends_with(&last.after)) {
            return Some(Rescue {
                delete: last.after.chars().count(),
                insert: last.before,
                vietnamese: last.vietnamese,
                lesson: last.word.map(|word| (word, false)),
            });
        }
        let line = Line::new(text, extent);
        // Sai cả hai kiểu thì chữa chỗ gần con trỏ hơn: đó mới là thứ vừa gõ.
        let to_vietnamese = line.to_vietnamese(options);
        let to_english = line.to_english(options);
        let nearer = line.last_change(&to_english) > line.last_change(&to_vietnamese);
        let (words, vietnamese, was, word) = to_vietnamese
            .filter(|_| !nearer)
            .map(|words| (words, true, false, None))
            .or_else(|| Some((to_english?, false, true, None)))
            .or_else(|| {
                let (words, last) = line.last_to_english(options)?;
                Some((words, true, true, Some(last)))
            })
            .or_else(|| Some((line.last_to_vietnamese(options)?, true, false, None)))?;
        let old: String = line.words.concat();
        let new: String = words.concat();
        // Chỉ thay phần thật sự khác: phần đầu giữ nguyên thì định dạng ở đó cũng còn nguyên.
        let same = words
            .iter()
            .zip(&line.words)
            .take_while(|(new, old)| new == *old)
            .map(|(word, _)| word.len())
            .sum();
        let (before, insert) = (old.get(same..)?, new.get(same..)?);
        if before == insert {
            return None;
        }
        self.last = Some(Last {
            before: before.to_owned(),
            after: insert.to_owned(),
            vietnamese: was,
            word: word.clone(),
        });
        Some(Rescue {
            delete: before.chars().count(),
            insert: insert.to_owned(),
            vietnamese,
            lesson: word.map(|word| (word, true)),
        })
    }

    /// Đã sang ô khác, hay người dùng đã gõ tiếp: không trả lại nữa.
    pub fn forget(&mut self) {
        self.last = None;
    }
}

/// Đi lùi mà gặp chừng này từ đúng liền nhau thì trước đó không phải thứ vừa gõ sai. Chưa thấy chữ sai nào thì
/// tìm xa hơn: có khi gõ đúng lại một lúc rồi mới để ý.
const SETTLED: usize = 12;
const FAR: usize = 24;

struct Line<'a> {
    /// Các cụm chữ, mỗi cụm kèm khoảng trắng ngay sau nó: ghép lại là đúng đoạn văn bản.
    words: Vec<&'a str>,
    whole: bool,
}

/// Một cụm chữ, khi đang tìm chữ gõ nhầm lúc để E.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Look {
    /// Đã có dấu.
    Accented,
    /// Từ nối tiếng Anh.
    Link,
    /// Phím tiếng Việt chứ không thể là gì khác ("ddi", "nhaf").
    Keys,
    /// Chữ không dấu đúng âm tiết tiếng Việt ("toi", "nay").
    Plain,
    Other,
}

impl<'a> Line<'a> {
    fn new(text: &'a str, extent: Extent) -> Self {
        let start = text
            .rfind(|c: char| c.is_control() && c != '\t')
            .map_or(0, |at| at + 1);
        let mut line = &text[start..];
        if extent == Extent::Cut && start == 0 {
            line = line.find(char::is_whitespace).map_or("", |at| &line[at..]);
        }
        Self {
            words: line.split_inclusive(char::is_whitespace).collect(),
            whole: extent == Extent::Selection,
        }
    }

    /// Từ cuối cùng khác với chữ đang có.
    fn last_change(&self, fixed: &Option<Vec<String>>) -> Option<usize> {
        let fixed = fixed.as_ref()?;
        fixed.iter().zip(&self.words).rposition(|(a, b)| a != b)
    }

    /// Gõ nhầm lúc để E: gõ lại các phím ấy, từng câu một. Chữ đã có dấu thì để yên. Câu, hay nhóm từ nằm giữa
    /// hai chữ có dấu, mà không từ nào chắc chắn là phím tiếng Việt thì cũng để yên ("cái list này").
    fn to_vietnamese(&self, options: &Options) -> Option<Vec<String>> {
        let (start, looks) = self.typed_in_english_mode(options);
        let (before, words) = self.words.split_at(start);
        let count = |looks: &[Look], look| looks.iter().filter(|l| **l == look).count();
        let mostly_english =
            |looks: &[Look]| count(looks, Look::Keys) * 2 < count(looks, Look::Link);
        let few = mostly_english(&looks);
        let mut typist = Typist::new(options);
        typist.copy(&before.concat());
        let mut fixed: Vec<String> = before.iter().map(|word| (*word).to_owned()).collect();
        let mut found = 0;
        let mut at = 0;
        for group in words.chunk_by(|a, b| is_accented(a) == is_accented(b)) {
            let look = &looks[at..at + group.len()];
            at += group.len();
            // Một câu Anh đúng mà có một từ trông như phím tiếng Việt thì thôi.
            let is_typed = |look: &[Look]| {
                let keys = count(look, Look::Keys);
                let enough = keys > 1
                    || look.len() > 1 && (keys + count(look, Look::Plain)) * 2 > look.len()
                    || !few;
                keys > 0 && !mostly_english(look) && enough
            };
            let sentences = || {
                let mut at = 0;
                group
                    .split_inclusive(|word| ends_sentence(word))
                    .map(move |words| {
                        at += words.len();
                        (words, &look[at - words.len()..at])
                    })
            };
            let any = sentences().any(|(_, look)| is_typed(look));
            for (words, look) in sentences() {
                // Câu không rõ là gì thì theo các câu đứng cạnh ("cos car.").
                let unclear = count(look, Look::Keys) + count(look, Look::Link) == 0;
                if is_typed(look) || any && unclear {
                    found += typist.type_again(words, &mut fixed);
                } else {
                    typist.copy(&words.concat());
                    fixed.extend(words.iter().map(|word| (*word).to_owned()));
                }
            }
        }
        (found > 0).then_some(fixed)
    }

    /// Đoạn có thể đã gõ lúc để E: bắt đầu từ cụm chữ nào, và từng cụm từ đó trở đi là gì.
    fn typed_in_english_mode(&self, options: &Options) -> (usize, Vec<Look>) {
        let mut looks = Vec::new();
        let (mut right, mut enough) = (0, FAR);
        for word in self.words.iter().rev() {
            let look = look_at(word, options);
            looks.push(look);
            match look {
                Look::Accented | Look::Link => right += 1,
                Look::Keys => (right, enough) = (0, SETTLED),
                Look::Plain | Look::Other => {}
            }
            if right >= enough && !self.whole {
                break;
            }
        }
        looks.reverse();
        (self.words.len() - looks.len(), looks)
    }

    /// Gõ nhầm lúc để V: câu có từ nối tiếng Anh và hầu hết chữ có dấu đều là một từ Anh gõ ra. Đứng sau chữ Việt
    /// đã đúng thì chỉ xét phần sau nó.
    fn to_english(&self, options: &Options) -> Option<Vec<String>> {
        /// Chừng này chữ Việt liền nhau thì không còn là câu Anh có chen tên riêng.
        const VIETNAMESE: usize = 3;
        let mut words: Vec<String> = Vec::new();
        let (mut found, mut english, mut vietnamese) = (0, 0, 0);
        // Phần sau chữ Việt cuối cùng: dài bao nhiêu, và có đáng chữa không.
        let mut tail = None;
        let mut sure = false;
        let mut run = 0;
        for word in self.words.iter().rev() {
            let keys = letters(word);
            let fixed = english_word(word, options);
            if fixed.is_none() && (is_accented(word) || is_vietnamese(&keys, options)) {
                let worth = english > 0 && found > 0 && (sure || ends_sentence(word));
                tail.get_or_insert((words.len(), worth));
                vietnamese += 1;
                run += 1;
                if run >= VIETNAMESE && !self.whole {
                    break;
                }
            } else if let Some(fixed) = &fixed {
                found += 1;
                // "Hôm", "cả" cũng là chữ Việt ngày nào cũng gõ: không nói lên điều gì.
                if !words::has_everyday_twin(&letters(fixed)) {
                    sure = true;
                    run = 0;
                }
            }
            english += usize::from(is_link(&keys));
            words.push(fixed.unwrap_or_else(|| (*word).to_owned()));
        }
        if !(found > 0 && english > 0 && english >= vietnamese * 4) {
            let (len, _) = tail.filter(|(_, worth)| *worth)?;
            words.truncate(len);
        }
        let kept = &self.words[..self.words.len() - words.len()];
        words.extend(kept.iter().rev().map(|word| (*word).to_owned()));
        words.reverse();
        Some(words)
    }

    /// Chỉ từ cuối cùng là tiếng Anh: "gửi lít" → "gửi list". Chữ Việt hay dùng thì không động vào.
    fn last_to_english(&self, options: &Options) -> Option<(Vec<String>, String)> {
        let last = self
            .words
            .iter()
            .rposition(|word| !letters(word).is_empty())?;
        let word = english_word(self.words[last], options)?;
        let keys = letters(&word);
        if words::has_everyday_twin(&keys) {
            return None;
        }
        let mut words: Vec<String> = self.words.iter().map(|w| (*w).to_owned()).collect();
        words[last] = word;
        Some((words, keys.into_iter().collect()))
    }

    /// Chỉ từ cuối cùng gõ nhầm lúc để E, mà nó trùng với một từ tiếng Anh: "trong danh sachs" → "trong danh sách",
    /// "bấm nuts" → "bấm nút". Đứng ngay sau chữ Việt, và chữ Việt cùng phím phải là chữ hay dùng.
    fn last_to_vietnamese(&self, options: &Options) -> Option<Vec<String>> {
        let last = self
            .words
            .iter()
            .rposition(|word| !letters(word).is_empty())?;
        let before = self.words[last.checked_sub(1)?];
        let word = self.words[last];
        let keys = letters(word);
        let follows = is_accented(before) || is_vietnamese(&letters(before), options);
        if !follows || ends_sentence(before) || !words::has_everyday_twin(&keys) {
            return None;
        }
        let typed: String = keys.iter().collect();
        let shown = compose::transform(&keys, options);
        let mut words: Vec<String> = self.words.iter().map(|w| (*w).to_owned()).collect();
        words[last] = word.replacen(&typed, &shown, 1);
        (shown != typed).then_some(words)
    }
}

/// Số ký tự đứng trước mà mỗi từ được xem, như lúc gõ thật.
const CONTEXT: usize = 128;

/// Gõ lại từng cụm chữ, mỗi từ đều xem các từ đứng trước.
struct Typist<'a> {
    engine: Engine,
    options: &'a Options,
    out: String,
    /// Phím của từ đang gõ, và của từ ngay trước nó.
    keys: String,
    before: Option<String>,
}

impl<'a> Typist<'a> {
    fn new(options: &'a Options) -> Self {
        Self {
            engine: Engine::new(options.clone()),
            options,
            out: String::new(),
            keys: String::new(),
            before: None,
        }
    }

    fn copy(&mut self, text: &str) {
        self.out.push_str(text);
        self.before = None;
    }

    /// Gõ lại các cụm chữ này rồi thêm vào `fixed`. Trả về số từ chắc chắn đã gõ nhầm.
    fn type_again(&mut self, words: &[&str], fixed: &mut Vec<String>) -> usize {
        let start = self.out.len();
        words.iter().for_each(|word| self.type_word(word));
        let typed = self.out.split_off(start);
        let mut found = 0;
        let kept = words
            .iter()
            .zip(typed.split_inclusive(char::is_whitespace))
            .map(|(&old, new)| {
                // Gõ đúp để huỷ dấu ("carr" → car) thì lúc để E không ai gõ.
                if old == new || !is_accented(new) && !is_accented(&spelled(old, self.options)) {
                    return old.to_owned();
                }
                found += usize::from(is_surely_typed(old));
                new.to_owned()
            });
        let first = fixed.len();
        fixed.extend(kept);
        let kept = fixed[first..].concat();
        self.out.push_str(&typed);
        self.replace_from(start, &kept);
        found
    }

    fn replace_from(&mut self, start: usize, text: &str) {
        if self.out.get(start..) != Some(text) {
            let kept: String = self.out.get(..start).unwrap_or_default().to_owned();
            self.out = kept + text;
            self.before = None;
        }
    }

    fn type_word(&mut self, word: &str) {
        if !is_typeable(word, self.options) {
            self.copy(word);
            return;
        }
        for key in word.chars() {
            if self.engine.accepts_key(key) {
                if self.keys.is_empty() {
                    let start = self.out.char_indices().rev().nth(CONTEXT);
                    let start = start.map_or(0, |(at, _)| at);
                    let text = &self.out[start..];
                    self.engine
                        .read_before(text, start > 0, self.before.as_deref());
                }
                self.keys.push(key);
            } else {
                self.end_word();
            }
            self.engine.push_key(key).apply_to(&mut self.out);
        }
        // Từ cuối cùng chưa có gì theo sau.
        if !self.engine.current_word().is_empty() {
            let shown = self.engine.current_word().to_owned();
            let last = self.engine.restored(None).unwrap_or_else(|| shown.clone());
            let rest = self.out.strip_suffix(shown.as_str()).map(str::len);
            self.out.truncate(rest.unwrap_or(self.out.len()));
            if let Some(earlier) = self.engine.revised_by(&last)
                && let Some(right) = earlier.replaces(&self.out)
            {
                let kept = self.out.chars().count() - earlier.shown.chars().count() - 1;
                self.out = self.out.chars().take(kept).chain(right.chars()).collect();
            }
            self.out.push_str(&last);
        }
        self.engine.reset();
        self.end_word();
    }

    fn end_word(&mut self) {
        if !self.keys.is_empty() {
            self.before = Some(std::mem::take(&mut self.keys));
        }
    }
}

/// Địa chỉ, tên tệp, mã, số thì không phải chữ gõ nhầm.
fn is_typeable(word: &str, options: &Options) -> bool {
    let word = word.trim();
    let core = word.trim_matches(|c: char| !c.is_alphanumeric() && !matches!(c, '[' | ']'));
    let vni = options.input_method == InputMethod::Vni;
    let brackets = options.bracket_vowels;
    core.chars().any(|c| c.is_ascii_alphabetic())
        && core.chars().all(|c| {
            c.is_ascii_alphabetic()
                || vni && c.is_ascii_digit()
                || brackets && matches!(c, '[' | ']')
                || matches!(c, '-' | '/' | '(' | ')' | ',')
        })
        && !word.contains(['@', '\\', '_', '#', '=', '&'])
}

/// Chữ do các phím này gõ ra, chưa sửa chính tả.
fn spelled(keys: &str, options: &Options) -> String {
    let as_typed = Options {
        fix_spelling: false,
        ..options.clone()
    };
    crate::convert(keys, &as_typed)
}

fn look_at(word: &str, options: &Options) -> Look {
    if is_accented(word) {
        return Look::Accented;
    }
    let keys = letters(word);
    if is_link(&keys) {
        Look::Link
    } else if is_typeable(word, options)
        && is_surely_typed(word)
        && is_accented(&spelled(word, options))
    {
        Look::Keys
    } else if is_vietnamese(&keys, options) {
        Look::Plain
    } else {
        Look::Other
    }
}

/// "Rồi." "Thật à?" "(xong)." Dấu phẩy thì chưa hết câu.
fn ends_sentence(word: &str) -> bool {
    word.trim_end()
        .trim_end_matches(['"', '\'', ')', ']', '”', '’', '»'])
        .ends_with(['.', '?', '!', ';', ':', '…'])
}

/// Có chữ mang dấu tiếng Việt (chữ Hán, chữ Nga thì không).
fn is_accented(word: &str) -> bool {
    word.chars()
        .any(|c| matches!(c, '\u{c0}'..='\u{1b0}' | '\u{1ea0}'..='\u{1ef9}') && c.is_alphabetic())
}

/// Phím tiếng Việt chứ không thể là một từ tiếng Anh ("ddi", "nhaf").
fn is_surely_typed(word: &str) -> bool {
    word.split(|c: char| !c.is_alphanumeric())
        .filter(|part| part.len() > 1)
        .any(|part| {
            let keys: Vec<char> = part.chars().collect();
            !words::looks_vietnamese(&keys) && !keys.iter().all(char::is_ascii_uppercase)
        })
}

/// Các chữ cái của một cụm chữ, bỏ dấu câu hai đầu. Trống nếu bên trong còn thứ khác.
fn letters(word: &str) -> Vec<char> {
    let core = word.trim_matches(|c: char| !c.is_alphabetic());
    if core.chars().all(char::is_alphabetic) {
        core.chars().collect()
    } else {
        Vec::new()
    }
}

/// Chữ Việt không dấu, viết thường ("anh", "em").
fn is_vietnamese(keys: &[char], options: &Options) -> bool {
    keys.len() > 1
        && keys.iter().all(char::is_ascii_lowercase)
        && !is_link(keys)
        && !crate::sentence::is_neutral(keys)
        && compose::is_plain_syllable(keys, options)
}

/// Từ tiếng Anh gõ ra chữ này, giữ nguyên dấu câu hai bên và kiểu viết hoa.
fn english_word(word: &str, options: &Options) -> Option<String> {
    let shown: String = letters(word).into_iter().collect();
    if shown.is_empty() || shown.is_ascii() {
        return None;
    }
    let keys = words::twin(&shown, options)?;
    Some(word.replacen(&shown, &keys, 1))
}

#[cfg(test)]
mod tests {
    use super::{Extent, Rescue, Rescuer};
    use crate::{InputMethod, Options};

    fn apply(text: &str, rescue: &Rescue) -> String {
        let keep = text.chars().count() - rescue.delete;
        text.chars()
            .take(keep)
            .chain(rescue.insert.chars())
            .collect()
    }

    fn check(options: &Options, cases: &[(&str, &str, bool)]) {
        for (text, expected, vietnamese) in cases {
            let mut rescuer = Rescuer::default();
            let rescue = rescuer.rescue(text, Extent::Line, options);
            let rescue = rescue.unwrap_or_else(|| panic!("{text}: không chữa"));
            assert_eq!(apply(text, &rescue), *expected, "{text}");
            assert_eq!(rescue.vietnamese, *vietnamese, "{text}");
            // Bảo thêm lần nữa thì trả lại như cũ.
            let back = rescuer.rescue(expected, Extent::Line, options);
            let back = back.unwrap_or_else(|| panic!("{text}: không trả lại"));
            assert_eq!(apply(expected, &back), *text);
        }
    }

    /// Sửa chính tả ra một chữ không dấu thì vẫn là chữ đã đổi, không phải dấu bị huỷ.
    #[test]
    fn a_spelling_fix_without_marks_is_kept() {
        let text = "ddi thawm quan nhaf mays";
        let rescue = Rescuer::default().rescue(text, Extent::Line, &Options::default());
        assert_eq!(
            rescue.map(|rescue| apply(text, &rescue)).as_deref(),
            Some("đi tham quan nhà máy")
        );
    }

    #[test]
    fn vietnamese_typed_in_english_mode() {
        check(
            &Options::default(),
            &[
                (
                    "hoom nay toi ddi hocj tieengs Vieetj",
                    "hôm nay toi đi học tiếng Việt",
                    true,
                ),
                ("Xin chaof car nhaf, ", "Xin chào cả nhà, ", true),
                ("Em gửi file roofi nhes", "Em gửi file rồi nhé", true),
                (
                    "Thank you so much, beens em nhaanj ddwowcj rooif",
                    "Thank you so much, bến em nhận được rồi",
                    true,
                ),
                // Chữ người dùng đã sửa tay thì không đụng tới.
                (
                    "cái list này toi ddang lamf",
                    "cái list này toi đang làm",
                    true,
                ),
                ("xem google.com nhes", "xem google.com nhé", true),
                (
                    "dòng một\nddaay laf dongf hai",
                    "dòng một\nđây là dòng hai",
                    true,
                ),
                ("toi ddang lamf việc", "toi đang làm việc", true),
                ("Car nhaf ddi Huế chowi", "Cả nhà đi Huế chơi", true),
                ("triều Ngụy (魏) ddanhs", "triều Ngụy (魏) đánh", true),
            ],
        );
        check(
            &Options {
                input_method: InputMethod::Vni,
                ..Options::default()
            },
            &[(
                "ho6m nay to6i d9i ho5c 2 tie61ng",
                "hôm nay tôi đi học 2 tiếng",
                true,
            )],
        );
    }

    #[test]
    fn english_typed_in_vietnamese_mode() {
        check(
            &Options::default(),
            &[
                ("Thí í the bét ", "This is the best ", false),
                ("the lát song, ", "the last song, ", false),
                // Một từ ở cuối câu Việt.
                ("gửi em cái lít", "gửi em cái list", true),
                ("đặt rôm ", "đặt room ", true),
            ],
        );
    }

    /// Từ cuối gõ nhầm lúc để E mà trùng với một từ tiếng Anh.
    #[test]
    fn a_last_word_that_looks_english() {
        check(
            &Options::default(),
            &[
                ("xoá khỏi danh sachs.", "xoá khỏi danh sách.", true),
                ("sau đó bấm nuts ", "sau đó bấm nút ", true),
                ("Cập nhật tất car", "Cập nhật tất cả", true),
            ],
        );
    }

    #[test]
    fn a_right_sentence_stays() {
        let options = Options::default();
        for text in [
            "",
            " ",
            "Tôi đi học",
            "Anh ở bên em",
            "Em quên mất",
            "team bên em có list",
            "xoá khỏi danh sách.",
            "ảnh đã quét",
            "gỡ bản vá",
            "shop car",
            "This is the best song",
            "Check the list",
            "cả nhà",
            "hôm qua í",
            "chỗ T-ara ở",
            "123 456",
            "C:\\DEV\\Phim user_name a@b.com",
        ] {
            assert_eq!(
                Rescuer::default().rescue(text, Extent::Line, &options),
                None,
                "{text}"
            );
        }
    }

    /// Đoạn vừa gõ sai đứng sau chữ đã đúng, kể cả đúng ở ngôn ngữ kia.
    #[test]
    fn only_the_part_just_typed_is_looked_at() {
        check(
            &Options::default(),
            &[
                (
                    "Hôm nay anh đi học ở trường của em. Thí í the bét ",
                    "Hôm nay anh đi học ở trường của em. This is the best ",
                    false,
                ),
                (
                    "Hôm qua cả nhà mình đi chơi rất vui thí í the bét ",
                    "Hôm qua cả nhà mình đi chơi rất vui this is the best ",
                    false,
                ),
                (
                    "Thank you for the update on it and for the rest of it. It is one of the best. \
                     And it is for you and for all of us. hoom nay ddi hocj",
                    "Thank you for the update on it and for the rest of it. It is one of the best. \
                     And it is for you and for all of us. hôm nay đi học",
                    true,
                ),
                (
                    "Hôm qua cả nhà mình đi chơi rất vui. Let me know ì you ",
                    "Hôm qua cả nhà mình đi chơi rất vui. Let me know if you ",
                    false,
                ),
                // Hai chỗ sai, giữa là một câu đúng ngắn thì chữa cả hai, dài thì chỉ chỗ gần con trỏ.
                (
                    "ddaau roofi. Hôm nay anh đi học. ddi thooi",
                    "đâu rồi. Hôm nay anh đi học. đi thôi",
                    true,
                ),
                (
                    "ddaau roofi. Hôm nay anh đi học ở trường của em, chiều về sẽ đón cả nhà đi chơi. ddi thooi",
                    "ddaau roofi. Hôm nay anh đi học ở trường của em, chiều về sẽ đón cả nhà đi chơi. đi thôi",
                    true,
                ),
            ],
        );
    }

    /// Chữ sai nằm xa phía trước một đoạn đúng thì không phải thứ vừa gõ.
    #[test]
    fn an_old_slip_far_behind_stays() {
        let options = Options::default();
        for text in [
            "ddi thooi. Hôm nay anh đi học ở trường của em, chiều về sẽ đón cả nhà đi chơi, tối \
             đến thì cùng nhau nấu cơm, rửa bát rồi ngồi kể chuyện cũ cho các cháu nhỏ nghe",
            "Thí í the bét. Hôm nay anh đi học ở trường của em, chiều về sẽ đón cả nhà đi chơi",
            "And it is one of the best of all of them for the team and for the forr",
        ] {
            let found = Rescuer::default().rescue(text, Extent::Line, &options);
            assert_eq!(found, None, "{text}");
        }
    }

    #[test]
    fn a_word_cut_in_half_is_left_alone() {
        let mut rescuer = Rescuer::default();
        let options = Options::default();
        assert_eq!(rescuer.rescue("ddi", Extent::Cut, &options), None);
        let rescue = rescuer.rescue("ddi hocj", Extent::Cut, &options);
        assert_eq!(
            rescue.map(|r| (r.delete, r.insert)),
            Some((4, "học".into()))
        );
    }
}
