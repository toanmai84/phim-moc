//! Gõ tắt: bảng "chữ tắt → nội dung", tra khi người dùng kết thúc một từ.

use std::collections::BTreeMap;

use crate::{Options, convert};

/// Số ký tự tối đa của chữ tắt.
pub const MAX_MACRO_NAME: usize = 16;
/// Số ký tự tối đa của nội dung.
pub const MAX_MACRO_TEXT: usize = 500;

/// Lý do không nhận một mục gõ tắt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MacroError {
    /// Chữ tắt rỗng, quá dài, có khoảng trắng, hoặc có `:` `;` ở chỗ làm hỏng file xuất ra.
    Name,
    /// Nội dung rỗng.
    NoText,
    /// Nội dung quá [`MAX_MACRO_TEXT`] ký tự.
    LongText,
    /// Nội dung có ký tự điều khiển (Tab, xuống dòng…).
    ControlText,
}

/// Số dòng không nhận được khi đọc file, theo lý do.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Refused {
    /// Không có dấu `:` ngăn chữ tắt với nội dung.
    pub no_colon: usize,
    pub name: usize,
    pub no_text: usize,
    pub long_text: usize,
    pub control_text: usize,
}

impl Refused {
    pub fn total(&self) -> usize {
        self.no_colon + self.name + self.no_text + self.long_text + self.control_text
    }
}

/// Bảng gõ tắt. Chữ tắt không phân biệt hoa thường.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Macros(BTreeMap<String, String>);

impl Macros {
    /// Thêm hoặc thay một mục; trả về chữ tắt đã chuẩn hoá (viết thường).
    pub fn insert(&mut self, name: &str, text: &str) -> Result<String, MacroError> {
        let name = name.trim().to_lowercase();
        let count = name.chars().count();
        // Trong file, `;` đầu dòng là ghi chú và `:` ngăn chữ tắt với nội dung; ":)" thì vẫn đọc lại được.
        let written = !name.starts_with(';') && !name.chars().skip(1).any(|c| c == ':');
        let plain = |c: char| !c.is_whitespace() && !c.is_control();
        if count == 0 || count > MAX_MACRO_NAME || !written || !name.chars().all(plain) {
            return Err(MacroError::Name);
        }
        let text = text.trim();
        if text.is_empty() {
            return Err(MacroError::NoText);
        }
        if text.chars().count() > MAX_MACRO_TEXT {
            return Err(MacroError::LongText);
        }
        if text.chars().any(char::is_control) {
            return Err(MacroError::ControlText);
        }
        self.0.insert(name.clone(), text.to_string());
        Ok(name)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Các mục theo thứ tự chữ tắt.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }

    /// Nội dung của chữ tắt `name` (đã viết thường).
    pub fn get(&self, name: &str) -> Option<&str> {
        self.0.get(name).map(String::as_str)
    }

    /// Đọc bảng từ file chữ, mỗi dòng một mục `chữ tắt:nội dung` (kiểu file của UniKey).
    /// Dòng trống và dòng bắt đầu bằng `;` là ghi chú. Trùng chữ tắt thì lấy dòng sau.
    /// Trả về thêm số dòng không nhận được.
    pub fn from_lines(text: &str) -> (Self, Refused) {
        let mut table = Self::default();
        let mut refused = Refused::default();
        for line in text.trim_start_matches('\u{feff}').lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with(';') {
                continue;
            }
            let first = line.chars().next().map_or(0, char::len_utf8);
            let Some(at) = line[first..].find(':') else {
                refused.no_colon += 1;
                continue;
            };
            let (name, text) = line.split_at(first + at);
            let count = match table.insert(name, &text[1..]) {
                Ok(_) => continue,
                Err(MacroError::Name) => &mut refused.name,
                Err(MacroError::NoText) => &mut refused.no_text,
                Err(MacroError::LongText) => &mut refused.long_text,
                Err(MacroError::ControlText) => &mut refused.control_text,
            };
            *count += 1;
        }
        (table, refused)
    }

    /// Nội dung file để [`from_lines`](Self::from_lines) đọc lại. Dòng đầu là dấu hiệu
    /// "file UTF-8" mà UniKey dùng.
    pub fn to_lines(&self) -> String {
        let mut out = String::from(";DO NOT DELETE THIS LINE*** version=1 ***\r\n");
        for (name, text) in self.iter() {
            out.extend([name, ":", text, "\r\n"]);
        }
        out
    }

    /// Các chữ tắt có dấu câu hay chữ số, kèm chữ hiện ra khi gõ chúng bằng kiểu gõ này.
    pub fn symbols(&self, options: &Options) -> Symbols {
        let symbols = self
            .iter()
            .filter(|(name, _)| !name.chars().all(char::is_alphabetic))
            .map(|(name, text)| Symbol {
                name: name.to_owned(),
                shown: convert(name, options).to_lowercase(),
                text: text.to_owned(),
            });
        Symbols(symbols.collect())
    }

    /// Nội dung thay cho từ vừa gõ. So với chữ đang hiện trước ("đc"), rồi tới các phím đã
    /// gõ ("ddc", hay "os" dù màn hình hiện "ó"). Kiểu hoa thường đi theo cách gõ:
    /// `ko` → không, `Ko` → Không, `KO` → KHÔNG.
    pub fn expand(&self, shown: &str, keys: &str) -> Option<String> {
        [shown, keys].into_iter().find_map(|typed| {
            let text = self.0.get(&typed.to_lowercase())?;
            Some(match_case(typed, text))
        })
    }

    /// Chữ tắt nằm ở cuối `before`, gõ thẳng không qua bộ gõ (ô email), và nội dung thay cho nó. Chữ tắt có dấu câu
    /// hay chữ số thì hỏi [`Symbols::expand`].
    pub fn expand_before(&self, before: &str, options: &Options) -> Option<(String, String)> {
        let start = before.rfind(|c: char| !c.is_alphabetic()).map_or(0, |at| {
            at + before[at..].chars().next().map_or(0, char::len_utf8)
        });
        let (ahead, typed) = before.split_at(start);
        if typed.is_empty() || ahead.chars().next_back().is_some_and(glues_word) {
            return None;
        }
        let text = self.expand(&convert(typed, options), typed)?;
        // Vừa thay xong mà ứng dụng hỏi lại cùng một phím.
        (!before.ends_with(&text)).then(|| (typed.to_owned(), text))
    }
}

/// Chữ tắt có dấu câu hay chữ số: "g.h", "h2o", "->".
#[derive(Debug, Clone, PartialEq, Eq)]
struct Symbol {
    name: String,
    /// "l.as" hiện ra là "l.á".
    shown: String,
    text: String,
}

/// Các chữ tắt không gói gọn trong một từ, nên phải tìm trong chữ đứng trước con trỏ.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Symbols(Vec<Symbol>);

impl Symbols {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Có chữ tắt nào tận cùng bằng dấu câu hay chữ số: gõ xong nó thì không còn từ nào đang gõ dở.
    pub fn end_in_symbol(&self) -> bool {
        self.0
            .iter()
            .any(|s| !s.name.ends_with(char::is_alphabetic))
    }

    /// Chữ tắt dài nhất nằm ở cuối `before`, và nội dung thay cho nó. `next`: ký tự của phím kết thúc,
    /// `None` là Enter.
    pub fn expand(&self, before: &str, next: Option<char>) -> Option<(String, String)> {
        let (symbol, typed) = self
            .0
            .iter()
            .filter_map(|s| Some((s, s.at_end_of(before)?)))
            .max_by_key(|(s, _)| s.name.chars().count())?;
        // Vừa thay xong mà ứng dụng hỏi lại cùng một phím: "1)" → "(1)" thì cũng tận cùng bằng "1)".
        if before.ends_with(&symbol.text) {
            return None;
        }
        // "chờ...." là gõ kéo dài, không phải "..." rồi dấu chấm hết câu.
        if next.is_some_and(|c| !c.is_alphanumeric() && symbol.name.ends_with(c)) {
            return None;
        }
        // Đang gõ dở một chữ tắt khác dài hơn: ".." rồi "...".
        let longer = |c: char| {
            let more = format!("{}{c}", symbol.name);
            self.0.iter().any(|s| s.name.starts_with(&more))
        };
        if next.is_some_and(longer) {
            return None;
        }
        Some((typed.to_owned(), match_case(typed, &symbol.text)))
    }
}

impl Symbol {
    /// Đoạn cuối của `before` đúng là chữ tắt này, theo phím ("l.as") hay theo chữ hiện ra ("l.á"). Hai cách viết
    /// có thể dài ngắn khác nhau.
    fn at_end_of<'a>(&self, before: &'a str) -> Option<&'a str> {
        // Bảng có thể dài hàng nghìn mục: nhìn ký tự cuối trước đã.
        let last = before.chars().next_back()?;
        let same = |c: char| c == last || c.to_lowercase().eq(last.to_lowercase());
        let typed = [&self.name, &self.shown].into_iter().find_map(|form| {
            let typed = Some(form.as_str())
                .filter(|form| form.ends_with(same))
                .map(|form| last_chars(before, form.chars().count()))?;
            (typed.to_lowercase() == *form).then_some(typed)
        })?;
        let ahead = before[..before.len() - typed.len()].chars().next_back();
        let alone = match self.name.chars().next() {
            Some(first) if first.is_alphanumeric() => !ahead.is_some_and(glues_word),
            // "xong->" thì được, "-->" thì là chuỗi khác.
            first => ahead != first,
        };
        alone.then_some(typed)
    }
}

/// Nhiều nhất `count` ký tự cuối của `text`.
fn last_chars(text: &str, count: usize) -> &str {
    let start = text.char_indices().rev().take(count).last();
    &text[start.map_or(text.len(), |(at, _)| at)..]
}

/// Thay `{ngày}`, `{giờ}` trong nội dung gõ tắt bằng ngày giờ lúc gõ. `now`: (năm, tháng, ngày, giờ,
/// phút). Viết không dấu hoặc viết hoa (gõ tắt bằng chữ hoa) cũng nhận.
pub fn fill_time(text: &str, now: impl FnOnce() -> [u16; 5]) -> String {
    if !text.contains('{') {
        return text.to_string();
    }
    let [year, month, day, hour, minute] = now();
    let date = format!("{day:02}/{month:02}/{year}");
    let time = format!("{hour:02}:{minute:02}");
    [
        ("{ngày}", &date),
        ("{NGÀY}", &date),
        ("{ngay}", &date),
        ("{NGAY}", &date),
        ("{giờ}", &time),
        ("{GIỜ}", &time),
        ("{gio}", &time),
        ("{GIO}", &time),
    ]
    .into_iter()
    .fold(text.to_string(), |text, (name, value)| {
        text.replace(name, value)
    })
}

fn match_case(typed: &str, text: &str) -> String {
    let mut chars = typed.chars().filter(|c| c.is_alphabetic());
    let first_upper = chars.next().is_some_and(char::is_uppercase);
    let mut rest = chars.peekable();
    if !first_upper {
        text.to_string()
    } else if rest.peek().is_some() && rest.all(char::is_uppercase) {
        text.to_uppercase()
    } else {
        let mut out = text.chars();
        out.next()
            .map(|c| c.to_uppercase().chain(out).collect())
            .unwrap_or_default()
    }
}

/// Phím kết thúc từ mà gõ tắt có tác dụng: dấu cách và dấu câu đứng ngay sau từ.
pub fn ends_macro(key: char) -> bool {
    matches!(
        key,
        ' ' | ',' | '.' | ';' | ':' | '!' | '?' | ')' | ']' | '}' | '"' | '\''
    )
}

/// Ký tự đứng ngay trước từ cho biết từ là một phần của chuỗi khác (`vnexpress.vn`,
/// `ten@vn`, `C:\vn`, `2vn`): không phải gõ tắt.
pub fn glues_word(before: char) -> bool {
    !before.is_whitespace()
        && !before.is_control()
        && !matches!(
            before,
            '(' | '['
                | '{'
                | '"'
                | '\''
                | '“'
                | '‘'
                | '«'
                | ','
                | ';'
                | '!'
                | '?'
                | '\u{200b}'
                | '\u{feff}'
                | '\u{fffc}'
        )
}

/// Từ đứng sau `before` mà kết thúc bằng "(" là tên hàm (`=if(`, `=1+max(`, `x=max(`) chứ không
/// phải tiếng Việt: đang gõ công thức Excel, hoặc ngay sau một phép tính.
pub fn is_function_name(before: &str) -> bool {
    let line = before.rsplit(['\r', '\n']).next().unwrap_or_default();
    // Trong chuỗi của công thức (`="Hà Nội(`) vẫn là chữ thường.
    let in_string = line.matches('"').count() % 2 == 1;
    let formula = line.trim_start().starts_with('=');
    !in_string && (formula || line.ends_with(['=', '(', '+', '*', '^', '&', '<', '>']))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_typed_straight_is_found_before_the_caret() {
        let mut macros = Macros::default();
        for (name, text) in [
            ("dc", "ten@vi.du"),
            ("đc", "được"),
            ("os", "hệ"),
            ("mix", "mix"),
        ] {
            assert!(macros.insert(name, text).is_ok());
        }
        let options = Options::default();
        let look = |before: &str| macros.expand_before(before, &options).map(|(_, put)| put);
        assert_eq!(look("dc").as_deref(), Some("ten@vi.du"));
        assert_eq!(look("a, Dc").as_deref(), Some("Ten@vi.du"));
        assert_eq!(look("ddc").as_deref(), Some("được"));
        assert_eq!(look("os").as_deref(), Some("hệ"));
        for before in ["", " ", "adc", "a.dc", "a@dc", "2dc", "dc ", "mix", "viec"] {
            assert_eq!(look(before), None, "{before}");
        }
    }

    #[test]
    fn function_names() {
        for before in [
            "=",
            "=1+",
            "=A1-",
            "=if(1>0;",
            "x=",
            "a\n= ",
            "\r=sum(1,2)/",
        ] {
            assert!(is_function_name(before), "{before:?}");
        }
        for before in ["", "Thủ đô ", "Hà-", "và/", "=\"Hà ", "=1\nHà "] {
            assert!(!is_function_name(before), "{before:?}");
        }
    }

    fn table() -> Macros {
        let mut m = Macros::default();
        for (k, v) in [
            ("vn", "Việt Nam"),
            ("ko", "không"),
            ("ĐC", "được"),
            ("os", "hệ điều hành"),
        ] {
            assert!(m.insert(k, v).is_ok());
        }
        m
    }

    #[test]
    fn expands_shown_text_or_keys_and_follows_case() {
        let m = table();
        for (shown, keys, expected) in [
            ("vn", "vn", Some("Việt Nam")),
            ("VN", "VN", Some("VIỆT NAM")),
            ("ko", "ko", Some("không")),
            ("Ko", "Ko", Some("Không")),
            ("KO", "KO", Some("KHÔNG")),
            ("kO", "kO", Some("không")),
            ("đc", "ddc", Some("được")),
            ("Đc", "Ddc", Some("Được")),
            ("ó", "os", Some("hệ điều hành")),
            ("vna", "vna", None),
            ("", "", None),
        ] {
            assert_eq!(m.expand(shown, keys).as_deref(), expected, "{shown}/{keys}");
        }
    }

    #[test]
    fn date_and_time_are_filled_in() {
        let now = || [2026, 2, 3, 7, 5];
        assert_eq!(
            fill_time("Ngày {ngày}, {giờ}", now),
            "Ngày 03/02/2026, 07:05"
        );
        assert_eq!(fill_time("{NGAY} {gio}", now), "03/02/2026 07:05");
        assert_eq!(fill_time("{a} {ngày", now), "{a} {ngày");
        let never = || unreachable!("không có ngoặc thì không hỏi giờ");
        assert_eq!(fill_time("không", never), "không");
    }

    /// Thêm "mix" → "mix" để giữ nguyên một từ tiếng Anh.
    #[test]
    fn a_word_can_be_kept_as_typed() {
        let mut m = Macros::default();
        assert!(m.insert("mix", "mix").is_ok());
        assert_eq!(m.expand("mĩ", "mix").as_deref(), Some("mix"));
        assert_eq!(m.expand("Mĩ", "Mix").as_deref(), Some("Mix"));
        assert_eq!(m.expand("mĩ", "mix").as_deref(), Some("mix"));
    }

    #[test]
    fn names_with_symbols_are_found_before_the_caret() {
        let mut m = Macros::default();
        for (name, text) in [
            ("g.h", "GitHub"),
            ("h2o", "nước"),
            ("->", "→"),
            ("..", "‥"),
            ("...", "…"),
            ("l.as", "lát"),
            ("dd/c", "địa chỉ"),
            ("t7", "thứ Bảy"),
            ("ko", "không"),
        ] {
            assert!(m.insert(name, text).is_ok(), "{name}");
        }
        let symbols = m.symbols(&Options::default());
        assert!(symbols.end_in_symbol());
        let expand = |before: &str, next| {
            let (typed, text) = symbols.expand(before, next)?;
            let kept = before.strip_suffix(typed.as_str())?;
            Some(format!("{kept}{text}"))
        };
        for (before, after) in [
            ("g.h", Some("GitHub")),
            ("xem g.h", Some("xem GitHub")),
            ("(H2o", Some("(Nước")),
            ("H2O", Some("NƯỚC")),
            ("a ->", Some("a →")),
            ("a->", Some("a→")),
            ("l.á", Some("lát")),
            ("gọi l.á", Some("gọi lát")),
            ("gọi l.as", Some("gọi lát")),
            ("(L.á", Some("(Lát")),
            ("ghi đ/c", Some("ghi địa chỉ")),
            ("Đ/c", Some("Địa chỉ")),
            ("T7", Some("Thứ Bảy")),
            ("chờ...", Some("chờ…")),
            // Một phần của chuỗi khác.
            ("ag.h", None),
            ("xem kl.á", None),
            ("kl.as", None),
            ("ađ/c", None),
            ("x.g.h", None),
            ("ch2o", None),
            ("-->", None),
            ("ko", None),
            ("", None),
        ] {
            assert_eq!(expand(before, Some(' ')).as_deref(), after, "{before}");
        }
        assert_eq!(expand("chờ..", Some('.')), None);
        assert_eq!(expand("chờ..", None).as_deref(), Some("chờ‥"));
        assert_eq!(expand("chờ...", Some('.')), None);
        assert_eq!(expand("a → →", Some(' ')), None);
        assert!(Macros::default().symbols(&Options::default()).is_empty());
    }

    #[test]
    fn single_upper_letter_only_capitalizes() {
        let mut m = Macros::default();
        assert!(m.insert("k", "không").is_ok());
        assert_eq!(m.expand("K", "K").as_deref(), Some("Không"));
    }

    #[test]
    fn bad_entries_are_refused() {
        let mut m = Macros::default();
        for name in ["", " ", "a b", "a:b", ";)", &"a".repeat(17)] {
            assert_eq!(m.insert(name, "x"), Err(MacroError::Name), "{name}");
        }
        let long = "a".repeat(501);
        for (text, why) in [
            ("", MacroError::NoText),
            ("  ", MacroError::NoText),
            ("a\nb", MacroError::ControlText),
            ("a\tb", MacroError::ControlText),
            (&long, MacroError::LongText),
        ] {
            assert_eq!(m.insert("a", text), Err(why));
        }
        assert!(m.is_empty());
        assert_eq!(m.insert(" Vn ", " Việt Nam "), Ok("vn".to_string()));
        assert_eq!(m.iter().collect::<Vec<_>>(), [("vn", "Việt Nam")]);
    }

    #[test]
    fn file_round_trips_and_counts_bad_lines() {
        let m = table();
        assert_eq!(Macros::from_lines(&m.to_lines()), (m, Refused::default()));
        let file = "\u{feff};ghi chú\r\n\r\nVN: Việt Nam \nko:cũ\nko:không\ntg:12:30\n1a:số\n:):vui\nthiếu hai chấm\nx:\n";
        let (m, refused) = Macros::from_lines(file);
        let expected = Refused {
            no_colon: 1,
            no_text: 1,
            ..Refused::default()
        };
        assert_eq!(refused, expected);
        assert_eq!(
            m.iter().collect::<Vec<_>>(),
            [
                ("1a", "số"),
                (":)", "vui"),
                ("ko", "không"),
                ("tg", "12:30"),
                ("vn", "Việt Nam")
            ]
        );
        assert_eq!(
            Macros::from_lines(&m.to_lines()),
            (m.clone(), Refused::default())
        );
        assert_eq!(m.get("ko"), Some("không"));
        assert_eq!(m.get("KO"), None);
    }

    #[test]
    fn glue_and_end_characters() {
        for c in ['.', '@', '/', '\\', '-', '_', '2', 'a', 'ế'] {
            assert!(glues_word(c), "{c}");
        }
        for c in [' ', '\r', '\t', '(', '"', ',', '\u{a0}'] {
            assert!(!glues_word(c), "{c}");
        }
        assert!(ends_macro(' ') && ends_macro('.') && !ends_macro('1') && !ends_macro('@'));
    }
}
