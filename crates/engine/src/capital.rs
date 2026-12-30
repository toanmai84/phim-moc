//! Tự viết hoa đầu câu: chữ cái sắp gõ có mở đầu một câu không, dựa vào chữ đứng trước con trỏ.
//!
//! Chỗ nào không chắc thì thôi: phải xoá một chữ hoa vô cớ khó chịu hơn phải tự giữ Shift.

use crate::{LetterStyle, restyle};

/// Chữ viết tắt có nguyên âm, hay gặp trong văn bản. Loại không có nguyên âm nào (TP, ThS, Mr, vs) thì khỏi kể.
const ABBREVIATIONS: &[&str] = &[
    "apr", "approx", "aug", "ave", "capt", "corp", "cty", "dec", "dept", "est", "etc", "ext",
    "feb", "fig", "gen", "inc", "jan", "oct", "prof", "rev", "sep", "sept",
];

/// Như trên, nhưng viết thường thì là một từ thật ("ăn no.", "co lại").
const CAPITAL_ABBREVIATIONS: &[&str] = &["Co", "No", "Tel", "Vol"];

/// Chữ cái gõ ngay sau `before` có mở đầu một câu không. `cut`: `before` không bắt đầu từ đầu ô.
pub fn starts_sentence(before: &str, cut: bool) -> bool {
    let before = before.trim_end_matches(opens);
    let rest = before.trim_end_matches(is_blank);
    if rest.is_empty() {
        return !cut;
    }
    if rest.ends_with(is_break) {
        return true;
    }
    // Không có dấu cách: "google.com", "3.a", "anh(".
    if rest.len() == before.len() {
        return false;
    }
    let word = rest
        .rsplit(|c: char| is_blank(c) || is_break(c))
        .next()
        .unwrap_or_default();
    if word.ends_with(['!', '?']) {
        // "x ? y : z" là mã.
        let word = word.trim_end_matches(['!', '?']);
        return word.ends_with(|c: char| c.is_alphanumeric() || closes(c));
    }
    // Sau dấu hai chấm, dấu ba chấm thì tuỳ người viết.
    word.strip_suffix('.').is_some_and(ends_sentence)
}

/// Dấu chấm ngay sau `word` là hết câu, chứ không phải viết tắt hay một phần của địa chỉ.
fn ends_sentence(word: &str) -> bool {
    let word = word.trim_start_matches(opens).trim_end_matches(closes);
    // "30/12/2026.", "2.1."
    let number = |c: char| c.is_ascii_digit() || ".,:/%-".contains(c);
    if word.ends_with(|c: char| c.is_ascii_digit()) && word.chars().all(number) {
        return true;
    }
    // "v.v.", "a.m.", "đ/c.", "C:\\tạm.", "an@vi.vn.", và dấu ba chấm.
    !word.is_empty()
        && !word.contains(['.', '…', '/', '\\', '@', ':', '_', '='])
        && !is_abbreviation(word)
}

fn is_abbreviation(word: &str) -> bool {
    let mut letters = word.chars();
    if let (Some(only), None) = (letters.next(), letters.next()) {
        // "P. Nam", "Ô. An"; còn "ạ.", "Ừ." là từ thật.
        return only.is_ascii_alphabetic() || "ĂÂĐÊÔƠƯ".contains(only);
    }
    let plain = restyle(word, LetterStyle::NoMarks).to_lowercase();
    CAPITAL_ABBREVIATIONS.contains(&word)
        || ABBREVIATIONS.contains(&plain.as_str())
        || !plain.contains(|c: char| "aeiouy".contains(c) || !c.is_alphabetic())
}

/// Dấu mở ngoặc, mở lời nói.
fn opens(c: char) -> bool {
    matches!(c, '(' | '[' | '{' | '"' | '\'' | '“' | '‘' | '«')
}

fn closes(c: char) -> bool {
    matches!(c, ')' | ']' | '}' | '"' | '\'' | '”' | '’' | '»')
}

fn is_break(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{2028}' | '\u{2029}')
}

fn is_blank(c: char) -> bool {
    c.is_whitespace() && !is_break(c)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Engine, Options};

    #[test]
    fn sentences_start_after_a_full_stop_or_a_new_line() {
        for before in [
            "",
            "  ",
            "Xong rồi. ",
            "Xong rồi.  ",
            "Xong rồi.\u{a0}",
            "Thật à? ",
            "Đẹp quá! ",
            "Hả?! ",
            "dòng trên\n",
            "dòng trên\r\n\t",
            "dòng trên\u{b}",
            "hết trang\u{c}",
            "đoạn trên\u{2029}",
            "“",
            "(",
            "Xong. “",
            "Xong. (",
            "Dạ vâng ạ. ",
            "Ừ. ",
            "ăn no. ",
            "(xem hình.) Đẹp. ",
            "Năm 2026. ",
            "Ngày 30/12/2026. ",
            "1. ",
            "2.1. ",
            "Giảm 50%. ",
            "ở TP Huế. ",
            "It is done. ",
        ] {
            let sure = !before.trim().is_empty() && !matches!(before, "“" | "(");
            assert!(starts_sentence(before, false), "{before:?}");
            // Đầu đoạn đọc được mà không phải đầu ô thì không biết trước đó là gì.
            assert_eq!(starts_sentence(before, true), sure, "{before:?} bị cắt");
        }
    }

    #[test]
    fn everything_else_is_left_alone() {
        for before in [
            "xin ",
            "xin",
            "Xong rồi.",
            "Xong rồi, ",
            "Xong rồi; ",
            "Nó nói: ",
            "Nó nói: “",
            "Ừ thì... ",
            "Ừ thì… ",
            "Ừ thì.. ",
            // Viết tắt.
            "chó, mèo, v.v. ",
            "v.v... ",
            "TP. ",
            "Tp. ",
            "ThS. ",
            "PGS. ",
            "BS. ",
            "Q. ",
            "Ô. ",
            "đ/c ",
            "đ/c. ",
            "đt. ",
            "Mr. ",
            "Dr. ",
            "St. ",
            "vs. ",
            "etc. ",
            "Prof. ",
            "No. ",
            "e.g. ",
            "10 a.m. ",
            "(TP. ",
            "Cty. ",
            // Địa chỉ web, email, đường dẫn, tên file, mã.
            "google.",
            "https://phimmoc.vn/?",
            "https://phimmoc.vn. ",
            "an@phimmoc.vn. ",
            "an@phimmoc.",
            r"C:\tạm.",
            r"C:\Program Files\an. ",
            "main.",
            "x ? ",
            "a != ",
            " . ",
            "Xong.\"",
            "“Đi đi!” ",
            "- ",
        ] {
            assert!(!starts_sentence(before, false), "{before:?}");
        }
    }

    /// Chữ đầu câu được viết hoa thì cả câu vẫn ra đúng như khi gõ thường, chỉ khác chữ ấy: sửa chính tả, từ tiếng
    /// Anh, gõ nhanh… không được hiểu khác đi, và chữ đã viết hoa thì không trở lại chữ thường.
    #[test]
    fn the_first_word_is_not_a_name() {
        let typed = |opens: bool| {
            let mut engine = Engine::new(Options::default());
            let mut shown = String::new();
            engine.set_final(true);
            engine.read_before("", false, None);
            if opens {
                engine.opens_text();
            }
            "Cuxa"
                .chars()
                .for_each(|key| engine.push_key(key).apply_to(&mut shown));
            engine.restored(Some(' ')).unwrap_or(shown)
        };
        assert_eq!((typed(false), typed(true)), ("Cũa".into(), "Của".into()));
    }

    #[test]
    fn a_capital_changes_nothing_else() {
        let quick = Options {
            quick_consonants: true,
            ..Options::default()
        };
        for (keys, options) in [
            ("nghix ngowi ddi ", Options::default()),
            ("suwr lys ", Options::default()),
            ("suwar chuwax mays ", Options::default()),
            ("cungx vaayj thooi ", Options::default()),
            ("cuungr vaayj thooi ", Options::default()),
            ("nghanhf naof ", Options::default()),
            ("boor xung theem ", Options::default()),
            ("khoong bieets ", Options::default()),
            ("khoogn bieets ", Options::default()),
            ("vietj nam ", Options::default()),
            ("ddaauf caau ", Options::default()),
            ("this option is new ", Options::default()),
            ("office cuar em ", Options::default()),
            ("password laf gif ", Options::default()),
            ("wow hay quas ", Options::default()),
            ("ccaof em ", quick.clone()),
            ("ffair roofi ", quick),
        ] {
            let mut capital = String::new();
            for (i, c) in keys.chars().enumerate() {
                capital.extend(c.to_uppercase().filter(|_| i == 0));
                capital.extend((i > 0).then_some(c));
            }
            let plain = type_all(keys, &options);
            let mut want = plain.chars();
            let first: String = want
                .next()
                .into_iter()
                .flat_map(char::to_uppercase)
                .collect();
            assert_eq!(
                type_all(&capital, &options),
                first + want.as_str(),
                "{keys}"
            );
        }
    }

    /// Gõ cả câu từ đầu ô, thay cả từ đứng trước khi engine bảo.
    fn type_all(keys: &str, options: &Options) -> String {
        let mut engine = Engine::new(options.clone());
        let (mut text, mut word) = (String::new(), String::new());
        for key in keys.chars() {
            if engine.accepts_key(key) {
                if word.is_empty() {
                    engine.read_before(&text, false, None);
                }
                engine.push_key(key).apply_to(&mut word);
                continue;
            }
            if let Some(raw) = engine.restored(Some(key)) {
                word = raw;
            }
            if let Some(put) = engine.end_word(key).and_then(|e| e.replaces(&text)) {
                let words = text.trim_end().rsplit_once(' ');
                text = words.map_or(String::new(), |(head, _)| format!("{head} ")) + &put;
            }
            text.push_str(&std::mem::take(&mut word));
            text.push(key);
            engine.reset();
        }
        text
    }
}
