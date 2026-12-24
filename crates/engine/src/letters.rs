//! Đổi kiểu chữ của một đoạn văn bản Unicode: bỏ dấu tiếng Việt, chữ hoa, chữ thường.

use crate::syllable::take_apart;

/// Kiểu chữ cần đổi sang.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LetterStyle {
    #[default]
    Keep,
    /// "Tiếng Việt" → "Tieng Viet", tiện đặt tên file.
    NoMarks,
    Upper,
    Lower,
    /// Viết hoa chữ đầu mỗi từ: "NGUYỄN VĂN AN" → "Nguyễn Văn An".
    Title,
}

/// Đổi kiểu chữ. Chữ không phải tiếng Việt vẫn được đổi hoa thường, còn dấu của nó thì giữ.
pub fn restyle(text: &str, style: LetterStyle) -> String {
    match style {
        LetterStyle::Keep => text.to_string(),
        LetterStyle::NoMarks => text
            .chars()
            .filter(|c| !is_combining(*c))
            .map(|c| take_apart(c).0)
            .collect(),
        LetterStyle::Upper => text.to_uppercase(),
        LetterStyle::Lower => text.to_lowercase(),
        LetterStyle::Title => title(text),
    }
}

/// Dấu tiếng Việt đứng rời (huyền, sắc, ngã, hỏi, nặng, mũ, trăng, móc).
fn is_combining(c: char) -> bool {
    matches!(
        c,
        '\u{300}'
            | '\u{301}'
            | '\u{302}'
            | '\u{303}'
            | '\u{306}'
            | '\u{309}'
            | '\u{31B}'
            | '\u{323}'
    )
}

fn title(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut inside = false;
    for c in text.to_lowercase().chars() {
        if inside {
            out.push(c);
        } else {
            // "ŉ" viết hoa thành hai chữ: để nguyên.
            let mut upper = c.to_uppercase();
            out.push(if upper.len() == 1 {
                upper.next().unwrap_or(c)
            } else {
                c
            });
        }
        // Dấu nháy giữa từ không mở từ mới ("don't", "l’amour").
        inside = c.is_alphanumeric() || is_combining(c) || inside && matches!(c, '\'' | '\u{2019}');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_style() {
        let text = "Tiếng Việt: ĐƯỜNG số 5, đẹp – don't!\r\nỶ ỵ";
        let as_ = |style| restyle(text, style);
        assert_eq!(as_(LetterStyle::Keep), text);
        assert_eq!(
            as_(LetterStyle::NoMarks),
            "Tieng Viet: DUONG so 5, dep – don't!\r\nY y"
        );
        assert_eq!(
            as_(LetterStyle::Upper),
            "TIẾNG VIỆT: ĐƯỜNG SỐ 5, ĐẸP – DON'T!\r\nỶ Ỵ"
        );
        assert_eq!(
            as_(LetterStyle::Lower),
            "tiếng việt: đường số 5, đẹp – don't!\r\nỷ ỵ"
        );
        assert_eq!(
            as_(LetterStyle::Title),
            "Tiếng Việt: Đường Số 5, Đẹp – Don't!\r\nỶ Ỵ"
        );
    }

    #[test]
    fn loose_marks_and_foreign_letters() {
        // Dấu rời cũng được bỏ; chữ nước khác và biểu tượng thì giữ nguyên.
        assert_eq!(
            restyle("vie\u{302}\u{323}t ñ 中 😀", LetterStyle::NoMarks),
            "viet ñ 中 😀"
        );
        assert_eq!(restyle("e\u{301}M ẤY", LetterStyle::Title), "E\u{301}m Ấy");
        assert_eq!(restyle("", LetterStyle::Title), "");
    }
}
