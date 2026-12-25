//! Nhận ra người dùng đang gõ cả một câu tiếng Anh mà quên đổi sang E.
//!
//! "is", "of", "this", "now" cũng là cách gõ "í", "ò", "thí", "nơ": riêng từng từ thì không đoán được.
//! Nhưng "the", "with", "from" thì chắc chắn là tiếng Anh, và người Việt chen từ Anh vào câu thường chỉ
//! chen danh từ ("cái app í", "team bên em"), không chen các từ nối đó. Vì vậy:
//!
//! - Chỉ từ nối tiếng Anh mới bắt đầu một câu Anh. Một từ tiếng Việt bất kỳ là hết.
//! - Từ hiếm trong tiếng Việt ("í", "ò") giữ nguyên phím khi đang trong câu Anh; từ hay dùng ("bên",
//!   "lát", "ít") còn phải đứng ngay sau một từ nối, hoặc câu Anh đã dài.
//! - Hết một vế câu thì phải chắc lại từ đầu: "Thank you for your email, bên em…".
//! - Người dùng xoá từ vừa bị trả nguyên phím rồi gõ lại đúng từ đó: lần này là tiếng Việt.
//! - Không chắc thì để như tiếng Việt: thà sót từ Anh còn hơn hỏng chữ Việt.

use crate::Options;
use crate::compose;

/// Từ nối, đại từ, trợ động từ tiếng Anh. Không có từ mà người Việt hay chen một mình (like, all, new,
/// next, only, need, via).
const LINKS: &[&str] = &[
    "about", "after", "also", "and", "another", "any", "are", "aren", "at", "because", "been",
    "before", "being", "between", "both", "but", "by", "could", "couldn", "didn", "does", "doesn",
    "each", "either", "every", "for", "from", "had", "has", "hasn", "have", "haven", "here", "how",
    "however", "if", "into", "is", "isn", "it", "its", "just", "might", "must", "neither", "not",
    "of", "or", "other", "our", "she", "should", "shouldn", "since", "some", "such", "that", "the",
    "their", "them", "then", "there", "these", "they", "this", "those", "through", "until", "was",
    "wasn", "we", "were", "weren", "what", "when", "where", "whether", "which", "while", "who",
    "whose", "why", "will", "with", "within", "without", "would", "wouldn", "you", "your",
];

/// Từ Anh trùng mặt chữ với âm tiết Việt không dấu: không nói lên điều gì.
const NEUTRAL: &[&str] = &[
    "a", "am", "an", "be", "bin", "can", "com", "day", "do", "go", "he", "hi", "him", "i", "in",
    "lay", "long", "man", "may", "me", "men", "my", "no", "on", "pay", "pen", "run", "say", "so",
    "song", "sun", "ten", "than", "tin", "to",
];

/// Từ nhỏ hay mở đầu một câu Anh, gõ vào thì ra chữ Việt hiếm gặp ("í", "ò", "ì", "nơ", "thí"): câu
/// ngay trước là tiếng Anh thì từ này mở đầu câu cũng là tiếng Anh.
const SMALL: &[&str] = &[
    "has", "here", "how", "if", "is", "most", "must", "nor", "now", "of", "off", "or", "see",
    "there", "these", "this", "us", "was",
];

/// Ra chữ Việt ít gặp ("ứa", "tét", "hót"): đang trong câu Anh là đủ.
const RARE: &[&str] = &[
    "arm", "arms", "bars", "bits", "box", "bus", "cars", "chars", "cost", "days", "docs", "far",
    "gets", "her", "his", "honor", "horn", "host", "keeps", "lets", "lose", "loses", "os", "owns",
    "ref", "refs", "room", "rooms", "row", "rows", "runs", "says", "seem", "seen", "terse", "test",
    "tips", "tree", "trees", "trust", "turn", "turns", "vast", "won",
];

/// Ra chữ Việt hay dùng ("bên", "lát", "ít", "môn"): phải chắc hơn.
const COMMON: &[&str] = &[
    "air", "as", "been", "best", "car", "cast", "did", "hair", "hits", "its", "last", "list",
    "lost", "lots", "low", "max", "mix", "moon", "nest", "own", "rest", "roots", "rust", "sets",
    "six", "tar", "tax", "theme", "thus", "too", "vary",
];

/// Hai từ mở đầu câu chỉ có thể là tiếng Anh, dù từ đầu đã lỡ hiện chữ Việt ("Thí í" là "This is").
const PAIRS: &[(&str, &[&str])] = &[
    ("as", &["if", "is", "of"]),
    ("has", &["been", "its"]),
    ("here", &["is", "was"]),
    ("how", &["has", "is", "was"]),
    ("if", &["there", "these", "this"]),
    ("is", &["there", "these", "this"]),
    ("now", &["is"]),
    ("see", &["how", "if", "this"]),
    ("there", &["has", "is", "must", "was"]),
    ("this", &["has", "is", "must", "was"]),
    ("was", &["there", "this"]),
];

/// Từ Anh hay đứng một mình trong câu chat tiếng Việt: "ò", "ì" theo sau vẫn là tiếng Việt.
const CHAT: &[&str] = &[
    "bye", "cute", "haha", "hehe", "hello", "hihi", "huhu", "oke", "okay", "okie", "wow", "yeah",
    "yep", "yes",
];

/// Đuôi sau dấu nháy: don't, we're, I've, they'll, I'm, he'd.
const CONTRACTIONS: &[&str] = &["d", "ll", "m", "re", "t", "ve"];

/// Vế câu ngay trước là tiếng Anh, vế này thì chưa biết.
const HINT: u8 = 1;
/// Đang trong câu Anh: vế này đã có ít nhất một từ nối.
const STARTED: u8 = 2;
/// Câu Anh đã đủ dài để tin cả với chữ Việt hay dùng.
const SURE: u8 = 6;

/// Từ vừa gõ xong, để hiểu từ tiếp theo.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
enum Last {
    #[default]
    Other,
    /// Từ nối tiếng Anh, liền ngay trước.
    Link,
    /// Từ khác chắc chắn không phải tiếng Việt ("issue", "number").
    Foreign,
    /// Mở đầu câu, hiện chữ Việt, nhưng phím gõ cũng là từ này trong [`PAIRS`].
    Maybe(&'static str),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Sentence {
    /// Mức chắc chắn là câu tiếng Anh; 0 là chưa biết hoặc tiếng Việt.
    score: u8,
    last: Last,
    /// Chưa có từ nào từ đầu câu.
    start: bool,
    /// Chưa có từ nào từ đầu vế câu.
    clause: bool,
    /// Ký tự ngay trước từ đang gõ là dấu nháy.
    quote: bool,
    /// Phím của từ vừa bị người dùng xoá đi.
    deleted: Vec<char>,
}

impl Default for Sentence {
    fn default() -> Self {
        Self {
            score: 0,
            last: Last::Other,
            start: true,
            clause: true,
            quote: false,
            deleted: Vec::new(),
        }
    }
}

impl Sentence {
    /// Từ gõ bằng các phím này ra chữ Việt, nhưng trong câu đang gõ thì là tiếng Anh.
    pub(crate) fn wants_raw(&self, keys: &[char]) -> bool {
        if self.quote || self.deleted == keys {
            return false;
        }
        match self.last {
            Last::Maybe(first) => PAIRS
                .iter()
                .any(|(w, next)| *w == first && is_in(next, keys)),
            Last::Foreign if is_in(&["of"], keys) => true,
            _ if is_in(SMALL, keys) => self.score >= STARTED || self.score == HINT && self.clause,
            _ if is_in(RARE, keys) => self.score >= STARTED,
            _ => {
                let link = self.score >= STARTED && self.last == Last::Link;
                is_in(COMMON, keys) && (link || self.score >= SURE)
            }
        }
    }

    /// Gõ xong một từ: `keys` là các phím, `text` là chữ đã chốt.
    pub(crate) fn finish(&mut self, keys: &[char], text: &str, options: &Options) {
        let was_start = std::mem::replace(&mut self.start, false);
        self.clause = false;
        let after_quote = std::mem::replace(&mut self.quote, false);
        if after_quote && is_in(&["s"], keys) {
            // "it's", "McDonald's": như chính từ đứng trước.
            return;
        }
        if !text.is_ascii() {
            // Ứng dụng chỉ cho xem lại chữ "Thí", không còn biết phím gốc: dạng gõ khác của nó hiếm.
            let this = text.to_lowercase() == "thí";
            let maybe = PAIRS
                .iter()
                .find(|(w, _)| was_start && (is_in(&[w], keys) || this && *w == "this"));
            self.score = 0;
            self.last = maybe.map_or(Last::Other, |(w, _)| Last::Maybe(w));
            return;
        }
        let link = after_quote && is_in(CONTRACTIONS, keys) || is_in(LINKS, keys) || keys == ['I'];
        // "IT", "AND" viết hoa cả, hay "The Face Shop" giữa câu Việt, là tên riêng.
        let capital = keys.first().is_some_and(char::is_ascii_uppercase);
        let shouting = keys.len() > 1 && keys.iter().all(char::is_ascii_uppercase);
        if link && !shouting && (self.score > 0 || !capital || was_start) {
            self.score = self.score.saturating_add(2);
            self.last = Last::Link;
            return;
        }
        let neutral = is_in(NEUTRAL, keys);
        let plain = !neutral && compose::is_plain_syllable(keys, options);
        if plain {
            self.score = 0;
        }
        let foreign = !neutral && !plain && keys.len() > 2 && !is_in(CHAT, keys);
        if self.score >= STARTED {
            self.score = self.score.saturating_add(1);
        } else if foreign && self.last == Last::Maybe("this") {
            // "Thí option": "thí" chỉ đi với chữ Việt ("thí dụ", "thí sinh").
            self.score = STARTED;
        }
        self.last = if neutral && self.score >= STARTED {
            Last::Link
        } else if foreign {
            Last::Foreign
        } else {
            Last::Other
        };
    }

    /// Đọc cả đoạn chữ đứng trước con trỏ (xem [`Engine::read_before`](crate::Engine::read_before)).
    pub(crate) fn read(&mut self, text: &str, cut: bool, keys: Option<&str>, options: &Options) {
        let mut rest = text;
        if cut {
            rest = rest.trim_start_matches(char::is_alphabetic);
            self.start = false;
            self.clause = false;
        }
        while let Some(c) = rest.chars().next() {
            if !c.is_alphabetic() {
                self.separate(c);
                rest = &rest[c.len_utf8()..];
                continue;
            }
            let end = rest
                .find(|c: char| !c.is_alphabetic())
                .unwrap_or(rest.len());
            let (word, after) = rest.split_at(end);
            rest = after;
            // Chỉ từ cuối cùng mới còn nhớ phím gốc, và chỉ đúng nếu con trỏ chưa đi đâu.
            let typed: Vec<char> = keys
                .filter(|k| !rest.contains(char::is_alphabetic) && is_typed_as(k, word, options))
                .unwrap_or(word)
                .chars()
                .collect();
            self.finish(&typed, word, options);
        }
        let last = text.trim_end_matches(|c: char| !c.is_alphabetic());
        let last = &last[last.rfind(|c: char| !c.is_alphabetic()).map_or(0, |i| {
            i + last[i..].chars().next().map_or(1, char::len_utf8)
        })..];
        self.deleted = keys
            .filter(|k| !is_typed_as(k, last, options))
            .map_or_else(Vec::new, |k| k.chars().collect());
    }

    /// Một ký tự không thuộc từ nào (dấu cách, dấu câu), hoặc phím kết thúc từ vừa [`finish`](Self::finish).
    pub(crate) fn separate(&mut self, c: char) {
        self.quote = matches!(c, '\'' | '’');
        match c {
            ' ' | '\'' | '’' | '-' | '/' => {}
            _ => {
                self.last = Last::Other;
                self.score = self.score.min(HINT);
                self.clause = true;
                self.start |= c.is_control() || matches!(c, '.' | '!' | '?');
            }
        }
    }
}

/// `word` là chữ do các phím này gõ ra, hoặc chính các phím đó. Ứng dụng có thể đã viết hoa chữ đầu.
fn is_typed_as(keys: &str, word: &str, options: &Options) -> bool {
    let typed: Vec<char> = keys.chars().collect();
    let same = |text: &str| text.to_lowercase() == word.to_lowercase();
    same(keys) || same(&compose::transform(&typed, options))
}

fn is_in(words: &[&str], keys: &[char]) -> bool {
    words.iter().any(|w| {
        w.len() == keys.len() && w.chars().zip(keys).all(|(w, k)| k.eq_ignore_ascii_case(&w))
    })
}

#[cfg(test)]
mod tests {
    use crate::{Engine, InputMethod, Options, convert};

    /// Gõ như trong ứng dụng thật: trước mỗi từ chỉ biết đoạn chữ đứng trước con trỏ.
    fn type_like_an_app(input: &str, options: &Options) -> String {
        let mut engine = Engine::new(options.clone());
        let mut text = String::new();
        let mut recent: Option<String> = None;
        for key in input.chars() {
            if engine.accepts_key(key) {
                if engine.current_keys().is_empty() {
                    engine.read_before(&text, false, recent.as_deref());
                }
            } else if !engine.current_keys().is_empty() {
                recent = Some(engine.current_keys());
            }
            engine.push_key(key).apply_to(&mut text);
        }
        text
    }

    fn check(cases: &[(&str, &str)]) {
        let options = Options::default();
        for (keys, text) in cases {
            assert_eq!(convert(keys, &options), *text, "{keys}");
            assert_eq!(type_like_an_app(keys, &options), *text, "{keys}");
        }
    }

    #[test]
    fn english_sentences_keep_their_small_words() {
        check(&[
            (
                "the list is on the last page of this book ",
                "the list is on the last page of this book ",
            ),
            (
                "I think this is what you see now. ",
                "I think this is what you see now. ",
            ),
            (
                "we must see if it has been turned off, or not ",
                "we must see if it has been turned off, or not ",
            ),
            ("it's been too long ", "it's been too long "),
            ("don't use this one ", "don't use this one "),
            ("a number of files ", "a number of files "),
            ("and there's more here ", "and there's more here "),
            ("What is this? ", "What is this? "),
            // Từ đầu câu chưa có gì để đoán, nhưng câu sau đó thì hiểu.
            ("This is the best of them ", "Thí is the best of them "),
            (
                "If this is right, let me know ",
                "Ì this is right, let me know ",
            ),
            (
                "This option is the best of all ",
                "Thí option is the best of all ",
            ),
        ]);
    }

    #[test]
    fn vietnamese_with_english_words_stays_vietnamese() {
        check(&[
            ("cais app is ddepj as ", "cái app í đẹp á "),
            (
                "team been em last nuwax meeting ",
                "team bên em lát nữa meeting ",
            ),
            (
                "anh nhow check mail been kia ",
                "anh nhơ check mail bên kia ",
            ),
            ("The Coffee House been kia ", "The Coffee House bên kia "),
            ("ddi The Coffee House is ", "đi The Coffee House í "),
            ("IT been em own anh nhieefu ", "IT bên em ơn anh nhiều "),
            ("ok of, cute of ", "ok ò, cute ò "),
            ("lab this nghieemj ", "lab thí nghiệm "),
            ("update its thooi ", "update ít thôi "),
            ("like been nayf own ", "like bên này ơn "),
            ("send for anh been kees toans ", "send for anh bên kế toán "),
            ("love you nhieefu own em ", "love you nhiều ơn em "),
            ("cos this sinh naof ", "có thí sinh nào "),
            ("thees is ", "thế í "),
            ("ddax dduwowcj of ", "đã được ò "),
            ("with ddepj is been em ", "with đẹp í bên em "),
            ("cuj there is ", "cụ thể í "),
            ("server if achj ", "server ì ạch "),
            ("he he been em ", "he he bên em "),
            (
                "Thank you for your email, been em last nuwax gọi ",
                "Thank you for your email, bên em lát nữa gọi ",
            ),
            (
                "We will do it with them. Been em own anh ",
                "We will do it with them. Bên em ơn anh ",
            ),
        ]);
    }

    /// Một chữ Việt là hết câu Anh; hết câu, xuống dòng thì chỉ còn tin các từ nhỏ đứng đầu.
    #[test]
    fn a_vietnamese_word_ends_the_english_sentence() {
        check(&[
            ("the one of anh last nuwax ", "the one of anh lát nữa "),
            (
                "with that. chieefu last nuwax ",
                "with that. chiều lát nữa ",
            ),
            ("with that\nlast nuwax ", "with that\nlát nữa "),
            ("with that. Do been em ", "with that. Do bên em "),
            ("with that. Moon toans ", "with that. Môn toán "),
            ("with that. App is ddepj ", "with that. App í đẹp "),
            (
                "with that\nThis is all of it ",
                "with that\nThis is all of it ",
            ),
            ("with that\nEm is nhes ", "with that\nEm í nhé "),
        ]);
    }

    #[test]
    fn vni_and_no_spell_check_are_left_alone() {
        let off = Options {
            spell_check: false,
            ..Options::default()
        };
        assert_eq!(convert("the list is ", &off), "the lít í ");
        let vni = Options {
            input_method: InputMethod::Vni,
            ..Options::default()
        };
        assert_eq!(convert("the last i1 ", &vni), "the last í ");
    }

    /// Chữ trước con trỏ là của chỗ khác thì phím gốc của từ vừa gõ không nói lên điều gì.
    #[test]
    fn stale_keys_are_ignored() {
        let mut engine = Engine::new(Options::default());
        engine.read_before("cho anh ", false, Some("this"));
        "is".chars().for_each(|c| drop(engine.push_key(c)));
        assert_eq!(engine.restored(Some(' ')), None);
        engine.reset();
        engine.read_before("Thí ", false, Some("This"));
        "is".chars().for_each(|c| drop(engine.push_key(c)));
        assert_eq!(engine.restored(Some(' ')).as_deref(), Some("is"));
    }

    /// Từ bị trả nguyên phím oan: xoá đi gõ lại thì ra chữ Việt.
    #[test]
    fn typing_the_word_again_means_vietnamese() {
        let mut engine = Engine::new(Options::default());
        let mut again = |before: &str, last: &str, keys: &str| {
            engine.reset();
            engine.read_before(before, false, Some(last));
            keys.chars().for_each(|c| drop(engine.push_key(c)));
            engine.restored(Some(' '))
        };
        assert_eq!(
            again("we go with ", "with", "been").as_deref(),
            Some("been")
        );
        assert_eq!(again("we go with ", "been", "been"), None);
        assert_eq!(again("we go with ", "been", "of").as_deref(), Some("of"));
        // Gõ hai lần liền thì không phải xoá đi gõ lại; Word tự viết hoa chữ đầu cũng vậy.
        assert_eq!(again("the list of ", "of", "of").as_deref(), Some("of"));
        assert_eq!(again("Thí ", "this", "is").as_deref(), Some("is"));
    }
}
