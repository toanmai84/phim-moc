//! Gõ tắt: bảng "chữ tắt → nội dung", tra khi người dùng kết thúc một từ.

use std::collections::BTreeMap;

/// Số ký tự tối đa của chữ tắt.
pub const MAX_MACRO_NAME: usize = 16;
/// Số ký tự tối đa của nội dung.
pub const MAX_MACRO_TEXT: usize = 500;

/// Lý do không nhận một mục gõ tắt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MacroError {
    /// Chữ tắt rỗng, quá dài hoặc có ký tự không phải chữ cái.
    Name,
    /// Nội dung rỗng, quá dài hoặc có ký tự điều khiển (xuống dòng…).
    Text,
}

/// Bảng gõ tắt. Chữ tắt không phân biệt hoa thường.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Macros(BTreeMap<String, String>);

impl Macros {
    /// Thêm hoặc thay một mục; trả về chữ tắt đã chuẩn hoá (viết thường).
    pub fn insert(&mut self, name: &str, text: &str) -> Result<String, MacroError> {
        let name = name.trim().to_lowercase();
        let count = name.chars().count();
        if count == 0 || count > MAX_MACRO_NAME || !name.chars().all(char::is_alphabetic) {
            return Err(MacroError::Name);
        }
        let text = text.trim();
        if text.is_empty()
            || text.chars().count() > MAX_MACRO_TEXT
            || text.chars().any(char::is_control)
        {
            return Err(MacroError::Text);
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
    pub fn from_lines(text: &str) -> (Self, usize) {
        let mut table = Self::default();
        let mut refused = 0;
        for line in text.trim_start_matches('\u{feff}').lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with(';') {
                continue;
            }
            let added = line
                .split_once(':')
                .is_some_and(|(name, text)| table.insert(name, text).is_ok());
            refused += usize::from(!added);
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

    /// Nội dung thay cho từ vừa gõ. So với chữ đang hiện trước ("đc"), rồi tới các phím đã
    /// gõ ("ddc", hay "os" dù màn hình hiện "ó"). Kiểu hoa thường đi theo cách gõ:
    /// `ko` → không, `Ko` → Không, `KO` → KHÔNG.
    pub fn expand(&self, shown: &str, keys: &str) -> Option<String> {
        [shown, keys].into_iter().find_map(|typed| {
            let text = self.0.get(&typed.to_lowercase())?;
            Some(match_case(typed, text))
        })
    }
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
    let mut chars = typed.chars();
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
    fn single_upper_letter_only_capitalizes() {
        let mut m = Macros::default();
        assert!(m.insert("k", "không").is_ok());
        assert_eq!(m.expand("K", "K").as_deref(), Some("Không"));
    }

    #[test]
    fn bad_entries_are_refused() {
        let mut m = Macros::default();
        for name in ["", " ", "a b", "a1", "a.b", &"a".repeat(17)] {
            assert_eq!(m.insert(name, "x"), Err(MacroError::Name), "{name}");
        }
        for text in ["", "  ", "a\nb", &"a".repeat(501)] {
            assert_eq!(m.insert("a", text), Err(MacroError::Text));
        }
        assert!(m.is_empty());
        assert_eq!(m.insert(" Vn ", " Việt Nam "), Ok("vn".to_string()));
        assert_eq!(m.iter().collect::<Vec<_>>(), [("vn", "Việt Nam")]);
    }

    #[test]
    fn file_round_trips_and_counts_bad_lines() {
        let m = table();
        assert_eq!(Macros::from_lines(&m.to_lines()), (m, 0));
        let file = "\u{feff};ghi chú\r\n\r\nVN: Việt Nam \nko:cũ\nko:không\ntg:12:30\n1a:số\nthiếu hai chấm\nx:\n";
        let (m, refused) = Macros::from_lines(file);
        assert_eq!(refused, 3);
        assert_eq!(
            m.iter().collect::<Vec<_>>(),
            [("ko", "không"), ("tg", "12:30"), ("vn", "Việt Nam")]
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
