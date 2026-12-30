//! Chuyển mã văn bản tiếng Việt cũ: TCVN3 (font .VnTime, ABC) và VNI Windows (font VNI-Times)
//! ↔ Unicode dựng sẵn.
//!
//! Văn bản cũ là mã 8 bit nhưng được chép ra dưới dạng ký tự Latin-1 ("ViÖt", "Vieät"), nên
//! đầu vào và đầu ra ở đây đều là chuỗi Unicode bình thường. Bảng mã lấy từ tiêu chuẩn
//! TCVN 5712:1993 và bảng ký tự do VNI công bố.

use crate::syllable::{self, Letter, Mark, Tone, Word, take_apart, vowel_char};

/// Bảng mã của một đoạn văn bản.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Charset {
    Unicode,
    /// TCVN3, còn gọi là ABC. Chữ hoa có dấu thanh không có mã riêng: phải dùng font chữ hoa.
    Tcvn3,
    /// VNI cho Windows.
    Vni,
}

/// Mã TCVN3: (mã đầu của một dãy liền nhau, các chữ).
const TCVN3: &[(u32, &str)] = &[
    (0xA1, "ĂÂÊÔƠƯĐăâêôơưđ"),
    (0xB5, "àảãáạ"),
    (0xBB, "ằẳẵắ"),
    (0xC6, "ặầẩẫấậè"),
    (0xCE, "ẻẽéẹềểễếệìỉ"),
    (0xDC, "ĩíịò"),
    (0xE1, "ỏõóọồổỗốộờởỡớợù"),
    (0xF1, "ủũúụừửữứựỳỷỹýỵ"),
];

/// Ký tự dấu của VNI đứng sau chữ gốc: dấu thanh thường, rồi dấu mũ và dấu trăng kèm thanh.
/// Mỗi dãy theo thứ tự không, huyền, sắc, hỏi, ngã, nặng (dấu cách: không có).
const VNI_MARKS: [(Mark, &str); 3] = [
    (Mark::None, " øùûõï"),
    (Mark::Hat, "âàáåãä"),
    (Mark::Breve, "êèéúüë"),
];

/// Chữ VNI chỉ gồm một ký tự.
const VNI_SINGLE: &[(char, char)] = &[
    ('ñ', 'đ'),
    ('ô', 'ơ'),
    ('ö', 'ư'),
    ('ì', 'ì'),
    ('í', 'í'),
    ('æ', 'ỉ'),
    ('ó', 'ĩ'),
    ('ò', 'ị'),
    ('î', 'ỵ'),
];

const TONES: [Tone; 6] = [
    Tone::None,
    Tone::Grave,
    Tone::Acute,
    Tone::Hook,
    Tone::Tilde,
    Tone::Dot,
];

/// Chuyển `text` từ bảng mã này sang bảng mã khác. Chữ không có trong bảng thì giữ nguyên.
pub fn convert_charset(text: &str, from: Charset, to: Charset) -> String {
    if from == to && from != Charset::Unicode {
        return text.to_string();
    }
    let unicode = match from {
        Charset::Unicode => compose(text),
        Charset::Tcvn3 => from_tcvn3(text),
        Charset::Vni => from_vni(text),
    };
    match to {
        Charset::Unicode => unicode,
        Charset::Tcvn3 => unicode.chars().map(to_tcvn3).collect(),
        Charset::Vni => to_vni(&unicode),
    }
}

/// Đoán bảng mã: cách đọc nào cho ra nhiều âm tiết tiếng Việt đúng nhất. Không rõ thì Unicode.
pub fn detect_charset(text: &str) -> Charset {
    // Chỉ đổi khi đọc được nhiều hơn hỏng: ký hiệu lẻ (°C, µm) không phải văn bản cũ.
    let mut best = (Charset::Unicode, score(text, Charset::Unicode).max(0));
    for charset in [Charset::Tcvn3, Charset::Vni] {
        let points = score(text, charset);
        if points > best.1 {
            best = (charset, points);
        }
    }
    best.0
}

/// Đọc chữ của một ô được cho là dùng bảng mã `charset`. `None` khi không chắc: có bảng mã khác đọc hợp hơn, hoặc
/// ghi lại thì không ra đúng như cũ.
pub fn read_charset(text: &str, charset: Charset) -> Option<String> {
    if charset == Charset::Unicode || text.is_ascii() {
        return Some(text.to_string());
    }
    let own = score(text, charset);
    let likely = [Charset::Unicode, Charset::Tcvn3, Charset::Vni]
        .into_iter()
        .all(|other| score(text, other) <= own);
    let unicode = convert_charset(text, charset, Charset::Unicode);
    let same = own > 0 && likely && convert_charset(&unicode, Charset::Unicode, charset) == text;
    same.then_some(unicode)
}

/// Số từ có dấu đọc được trừ số từ có dấu không đọc được, khi đọc theo bảng mã `charset`.
fn score(text: &str, charset: Charset) -> i64 {
    // Chữ cái ngoài Latin-1 (ạ, ế, ơ, đ) hay dấu rời: không thể là văn bản 8 bit.
    let modern = |c: char| c > '\u{FF}' && c.is_alphabetic() || ('\u{300}'..'\u{370}').contains(&c);
    let ends = |c: char| c.is_whitespace() || (c.is_ascii() && !c.is_ascii_alphabetic());
    let mut points = 0;
    let mut before = ' ';
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        if ends(first) {
            before = first;
            rest = &rest[first.len_utf8()..];
            continue;
        }
        let (word, after) = rest.split_at(rest.find(ends).unwrap_or(rest.len()));
        rest = after;
        let next = after.chars().next().unwrap_or(' ');
        // "5×20", "2½": phép tính, không phải chữ "ì", "ẵ" của TCVN3.
        let number = before.is_ascii_digit() || next.is_ascii_digit();
        if word.is_ascii() || number && !word.chars().any(char::is_alphabetic) {
            continue;
        }
        let read = convert_charset(word, charset, Charset::Unicode);
        if !read.chars().any(char::is_alphanumeric) || read.is_ascii() {
            continue;
        }
        let possible = charset == Charset::Unicode || !word.chars().any(modern);
        points += if possible && is_syllable(&read) {
            1
        } else {
            -1
        };
    }
    points
}

fn is_syllable(text: &str) -> bool {
    let mut word = Word::default();
    for c in text.chars() {
        let (base, mark, tone) = take_apart(c);
        if !base.is_ascii_alphabetic() || (tone != Tone::None && word.tone != Tone::None) {
            return false;
        }
        if tone != Tone::None {
            word.tone = tone;
        }
        word.letters.push(Letter {
            base: base.to_ascii_lowercase(),
            upper: false,
            mark,
            from_w: false,
            paired: false,
            from_bracket: false,
        });
    }
    syllable::is_valid(&word)
}

/// Dựng lại một nguyên âm; tổ hợp không có trong tiếng Việt thì `None`.
fn vowel(base: char, mark: Mark, tone: Tone) -> Option<char> {
    let lower = base.to_ascii_lowercase();
    let made = vowel_char(lower, mark, tone);
    if take_apart(made) != (lower, mark, tone) || !syllable::is_vowel(lower) {
        return None;
    }
    Some(same_case(base, made))
}

fn same_case(model: char, c: char) -> char {
    if model.is_uppercase() { upper(c) } else { c }
}

fn upper(c: char) -> char {
    c.to_uppercase().next().unwrap_or(c)
}

fn lower(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// Gộp Unicode tổ hợp (chữ + dấu rời) thành chữ dựng sẵn.
fn compose(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        let joined = out.chars().next_back().and_then(|last| {
            let (base, mark, tone) = take_apart(last);
            let (mark, tone) = match c {
                '\u{0302}' if mark == Mark::None => (Mark::Hat, tone),
                '\u{0306}' if mark == Mark::None => (Mark::Breve, tone),
                '\u{031B}' if mark == Mark::None => (Mark::Horn, tone),
                '\u{0300}' if tone == Tone::None => (mark, Tone::Grave),
                '\u{0301}' if tone == Tone::None => (mark, Tone::Acute),
                '\u{0309}' if tone == Tone::None => (mark, Tone::Hook),
                '\u{0303}' if tone == Tone::None => (mark, Tone::Tilde),
                '\u{0323}' if tone == Tone::None => (mark, Tone::Dot),
                _ => return None,
            };
            vowel(base, mark, tone)
        });
        if joined.is_some() {
            out.pop();
        }
        out.push(joined.unwrap_or(c));
    }
    out
}

fn tcvn3_letters() -> impl Iterator<Item = (char, char)> {
    TCVN3
        .iter()
        .flat_map(|&(first, letters)| (first..).filter_map(char::from_u32).zip(letters.chars()))
}

fn from_tcvn3(text: &str) -> String {
    text.split_inclusive('\n').flat_map(tcvn3_line).collect()
}

/// Một dòng TCVN3. Chữ hoa có dấu ("CéNG HßA") mang mã chữ thường vì font tự vẽ thành chữ
/// hoa, mà chép ra thì mất font: từ có hai chữ cái hoa trở lên và không có chữ thường nào thì
/// viết hoa hết. Cả dòng như vậy thì từ ngắn trong dòng ("Hµ" trong "Hµ NéI") cũng viết hoa.
fn tcvn3_line(line: &str) -> Vec<char> {
    let mut chars: Vec<char> = line
        .chars()
        .map(|c| {
            tcvn3_letters()
                .find(|&(code, _)| code == c)
                .map_or(c, |(_, letter)| letter)
        })
        .collect();
    let has_small = |w: &[char]| w.iter().any(char::is_ascii_lowercase);
    let shouted = |w: &[char]| {
        !has_small(w)
            && w.iter().filter(|c| c.is_uppercase()).count() >= 2
            && w.iter().any(|c| c.is_lowercase())
    };
    let whole = !has_small(&chars) && chars.split(|c| !c.is_alphabetic()).any(shouted);
    for word in chars.split_mut(|c| !c.is_alphabetic()) {
        if whole || shouted(word) {
            word.iter_mut().for_each(|c| *c = upper(*c));
        }
    }
    chars
}

fn to_tcvn3(c: char) -> char {
    let code = |c: char| tcvn3_letters().find(|&(_, l)| l == c).map(|(code, _)| code);
    code(c).or_else(|| code(lower(c))).unwrap_or(c)
}

fn from_vni(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        // "ô", "ö" là ơ, ư và còn nhận thêm dấu thanh như chữ gốc.
        let (base, horn) = match lower(c) {
            'ô' => (same_case(c, 'o'), Mark::Horn),
            'ö' => (same_case(c, 'u'), Mark::Horn),
            _ => (c, Mark::None),
        };
        let pair = chars.peek().and_then(|&next| {
            let next = lower(next);
            VNI_MARKS.iter().find_map(|&(mark, codes)| {
                let (_, tone) = codes
                    .chars()
                    .zip(TONES)
                    .find(|&(m, _)| m == next && m != ' ')?;
                match (horn, mark) {
                    (Mark::None, _) => vowel(base, mark, tone),
                    (_, Mark::None) => vowel(base, horn, tone),
                    _ => None,
                }
            })
        });
        if let Some(letter) = pair {
            chars.next();
            out.push(letter);
        } else {
            let single = VNI_SINGLE.iter().find(|&&(code, _)| code == lower(c));
            out.push(single.map_or(c, |&(_, letter)| same_case(c, letter)));
        }
    }
    out
}

fn to_vni(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    for c in text.chars() {
        let small = lower(c);
        if let Some(&(code, _)) = VNI_SINGLE.iter().find(|&&(_, letter)| letter == small) {
            out.push(same_case(c, code));
            continue;
        }
        let (base, mark, tone) = take_apart(c);
        if (mark, tone) == (Mark::None, Tone::None) {
            out.push(c);
            continue;
        }
        let (first, row) = match (mark, base.to_ascii_lowercase()) {
            (Mark::Horn, 'o') => (same_case(c, 'ô'), Mark::None),
            (Mark::Horn, _) => (same_case(c, 'ö'), Mark::None),
            _ => (base, mark),
        };
        let code = VNI_MARKS
            .iter()
            .find(|&&(m, _)| m == row)
            .and_then(|(_, codes)| codes.chars().nth(tone as usize))
            .filter(|&code| code != ' ');
        out.push(first);
        out.extend(code.map(|code| same_case(c, code)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syllable::VOWEL_ROWS;
    use Charset::{Tcvn3, Unicode, Vni};

    const SAMPLE: &str = "Cộng hoà Xã hội Chủ nghĩa Việt Nam, Độc lập - Tự do - Hạnh phúc.";

    #[test]
    fn known_texts() {
        for (from, old, new) in [
            (Tcvn3, "TiÕng ViÖt", "Tiếng Việt"),
            (
                Tcvn3,
                "§éc lËp - Tù do - H¹nh phóc",
                "Độc lập - Tự do - Hạnh phúc",
            ),
            (Tcvn3, "ng\u{ad}êi", "người"),
            (Vni, "Tieáng Vieät", "Tiếng Việt"),
            (
                Vni,
                "Ñoäc laäp - Töï do - Haïnh phuùc",
                "Độc lập - Tự do - Hạnh phúc",
            ),
            (
                Vni,
                "ngöôøi, kyõ thuaät, nghæ, só, thò, lyù",
                "người, kỹ thuật, nghỉ, sĩ, thị, lý",
            ),
            (Vni, "COÄNG HOØA XAÕ HOÄI", "CỘNG HÒA XÃ HỘI"),
            (Vni, "kî kyï", "kỵ kỵ"),
            (
                Unicode,
                "Tie\u{302}\u{301}ng Vie\u{323}\u{302}t \u{1b0}\u{301}",
                "Tiếng Việt ứ",
            ),
        ] {
            assert_eq!(convert_charset(old, from, Unicode), new, "{from:?} {old}");
            assert_eq!(
                convert_charset(old, detect_charset(old), Unicode),
                new,
                "{old}"
            );
        }
    }

    #[test]
    fn tcvn3_capitals_follow_the_rest_of_the_word() {
        for (old, new) in [
            ("CéNG HßA X· HéI", "CỘNG HÒA XÃ HỘI"),
            ("Hµ NéI", "HÀ NỘI"),
            ("Bµ Tõ", "Bà Từ"),
            ("thñ ®« Hµ Néi", "thủ đô Hà Nội"),
            ("UBND tØnh", "UBND tỉnh"),
            ("Hµ NéI\nViÖt Nam", "HÀ NỘI\nViệt Nam"),
        ] {
            assert_eq!(convert_charset(old, Tcvn3, Unicode), new);
        }
    }

    #[test]
    fn every_letter_survives_a_round_trip() {
        let mut letters: Vec<char> = VOWEL_ROWS.iter().flat_map(|r| r.2.chars()).collect();
        letters.push('đ');
        for c in letters {
            let small = c.to_string();
            let capital = upper(c).to_string();
            for charset in [Tcvn3, Vni] {
                let old = convert_charset(&small, Unicode, charset);
                assert!(old.chars().all(|c| c <= '\u{ff}'), "{charset:?} {small}");
                assert_eq!(convert_charset(&old, charset, Unicode), small);
            }
            let old = convert_charset(&capital, Unicode, Vni);
            assert_eq!(convert_charset(&old, Vni, Unicode), capital);
        }
        for charset in [Tcvn3, Vni] {
            let old = convert_charset(SAMPLE, Unicode, charset);
            assert_eq!(detect_charset(&old), charset);
            assert_eq!(convert_charset(&old, charset, Unicode), SAMPLE);
        }
    }

    #[test]
    fn a_box_is_read_only_when_its_charset_is_certain() {
        for (charset, text, read) in [
            (Tcvn3, "TiÕng ViÖt ", Some("Tiếng Việt ")),
            (Vni, "Tieáng Vieät ", Some("Tiếng Việt ")),
            (Tcvn3, "plain text", Some("plain text")),
            (Tcvn3, "Tiếng Việt ", None),
            (Vni, "TiÕng ViÖt ", None),
            (Tcvn3, "Tieáng Vieät ", None),
            (Vni, "30°C ", None),
            (Unicode, "TiÕng", Some("TiÕng")),
        ] {
            assert_eq!(
                read_charset(text, charset).as_deref(),
                read,
                "{charset:?} {text}"
            );
        }
    }

    #[test]
    fn unicode_and_foreign_text_is_left_alone() {
        for text in [
            SAMPLE,
            "",
            "plain text 123",
            "café résumé",
            "日本語 😀 naïve",
            "°C ± 5 µm",
        ] {
            assert_eq!(detect_charset(text), Unicode, "{text}");
            assert_eq!(convert_charset(text, Unicode, Unicode), text);
        }
    }

    /// Ký hiệu của Latin-1 (×, ½, ²) trùng mã chữ của bảng mã cũ, nhưng câu có chữ Unicode thì vẫn là Unicode.
    #[test]
    fn symbols_do_not_make_unicode_text_look_old() {
        for text in [
            "Kích thước 8×8",
            "Căn hộ 5×20 mét, giá trên 3 tỷ",
            "Giảm ½ giá",
            "Diện tích 20×30 m²",
            "trên bàn có 2 × 3 quyển",
            "Giá 2½ kg",
            "Giá 5×20 mét",
            "Nhiệt độ 30°C, ±2°",
            "10¹ và 10³",
        ] {
            assert_eq!(detect_charset(text), Unicode, "{text}");
        }
        for (old, charset) in [
            ("TiÕng ViÖt 5×20", Tcvn3),
            ("Vieät Nam 5×20", Vni),
            ("V©ng ¹", Tcvn3),
        ] {
            assert_eq!(detect_charset(old), charset, "{old}");
        }
    }
}
