//! Chuẩn viết tay, không dùng lại hàm nào của lõi để tính đáp án: chỗ đặt dấu thanh, câu đúng không được
//! đụng tới, lỗi hay gặp phải sửa được, và tiếng Anh gõ ở chế độ V.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use phimmoc_engine::{
    Charset, Extent, InputMethod, Macros, Options, Rescuer, ToneStyle, convert, convert_charset,
    detect_charset,
};
use proptest::prelude::*;
use unicode_normalization::UnicodeNormalization;

const METHODS: [InputMethod; 3] = [
    InputMethod::Telex,
    InputMethod::SimpleTelex,
    InputMethod::Vni,
];

fn options(input_method: InputMethod) -> Options {
    Options {
        input_method,
        ..Options::default()
    }
}

fn is_mark(c: char) -> bool {
    ('\u{300}'..='\u{36f}').contains(&c)
}

/// Phím của dấu, theo cột (Telex, VNI). Dấu thanh để cuối từ.
fn tone_key(mark: char) -> Option<(char, char)> {
    Some(match mark {
        '\u{301}' => ('s', '1'),
        '\u{300}' => ('f', '2'),
        '\u{309}' => ('r', '3'),
        '\u{303}' => ('x', '4'),
        '\u{323}' => ('j', '5'),
        _ => return None,
    })
}

/// Người gõ `word` sẽ bấm những phím này.
fn keys_for(word: &str, method: InputMethod) -> String {
    let vni = method == InputMethod::Vni;
    let pick = |(telex, digit): (char, char)| if vni { digit } else { telex };
    let shouting = word.chars().count() > 1 && !word.chars().any(char::is_lowercase);
    let mut keys = String::new();
    let mut tone = None;
    for c in word.nfd() {
        let base = keys.chars().last().unwrap_or_default();
        let key = match c {
            'đ' | 'Đ' => {
                keys.push(if c == 'đ' { 'd' } else { 'D' });
                pick((if shouting { 'D' } else { 'd' }, '9'))
            }
            '\u{302}' => pick((
                if shouting {
                    base
                } else {
                    base.to_ascii_lowercase()
                },
                '6',
            )),
            '\u{31b}' => pick((if shouting { 'W' } else { 'w' }, '7')),
            '\u{306}' => pick((if shouting { 'W' } else { 'w' }, '8')),
            c if is_mark(c) => {
                tone = tone_key(c).map(pick);
                continue;
            }
            c => c,
        };
        keys.push(key);
    }
    keys.extend(tone.map(|t| if shouting { t.to_ascii_uppercase() } else { t }));
    keys
}

fn typed(text: &str, method: InputMethod) -> String {
    text.split(' ')
        .map(|chunk| {
            // Dấu câu ở hai đầu từ đứng ngoài phím dấu.
            let letters = |c: char| c.is_alphanumeric();
            let start = chunk.find(letters).unwrap_or(chunk.len());
            let end = chunk.rfind(letters).map_or(start, |at| {
                at + chunk[at..].chars().next().unwrap().len_utf8()
            });
            let word = &chunk[start..end];
            let parts: Vec<_> = word
                .split_inclusive(|c: char| !c.is_alphanumeric())
                .collect();
            let keys: String = parts
                .iter()
                .map(|part| {
                    let bare = part.trim_end_matches(|c: char| !c.is_alphanumeric());
                    keys_for(bare, method) + &part[bare.len()..]
                })
                .collect();
            format!("{}{keys}{}", &chunk[..start], &chunk[end..])
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// "oà" và "òa" là một: chỗ đặt dấu có bài riêng.
fn loose(text: &str) -> Vec<(String, String)> {
    text.split_whitespace()
        .map(|word| word.nfd().partition(|&c| tone_key(c).is_none()))
        .collect()
}

fn lines(text: &'static str) -> impl Iterator<Item = &'static str> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
}

/// (kiểu mới, kiểu cũ). Lấy từ quy tắc chính tả, viết tay.
const PLACED: [(&str, &str); 62] = [
    ("quý", "quý"),
    ("quỳ", "quỳ"),
    ("quả", "quả"),
    ("quốc", "quốc"),
    ("quyển", "quyển"),
    ("quỹ", "quỹ"),
    ("quẹt", "quẹt"),
    ("quờ", "quờ"),
    ("quét", "quét"),
    ("thuở", "thuở"),
    ("khuỷu", "khuỷu"),
    ("khuỵu", "khuỵu"),
    ("giữa", "giữa"),
    ("giặt", "giặt"),
    ("giếng", "giếng"),
    ("gì", "gì"),
    ("gìn", "gìn"),
    ("giỗ", "giỗ"),
    ("già", "già"),
    ("giục", "giục"),
    ("nguyễn", "nguyễn"),
    ("nguyệt", "nguyệt"),
    ("nguỵ", "ngụy"),
    ("huỷ", "hủy"),
    ("tuý", "túy"),
    ("thuỷ", "thủy"),
    ("hoà", "hòa"),
    ("khoẻ", "khỏe"),
    ("toả", "tỏa"),
    ("xoè", "xòe"),
    ("hoá", "hóa"),
    ("loã", "lõa"),
    ("hoàn", "hoàn"),
    ("khoét", "khoét"),
    ("ngoằn", "ngoằn"),
    ("ngoáy", "ngoáy"),
    ("ngoài", "ngoài"),
    ("khuyến", "khuyến"),
    ("tuần", "tuần"),
    ("huệ", "huệ"),
    ("thuế", "thuế"),
    ("mùa", "mùa"),
    ("của", "của"),
    ("bìa", "bìa"),
    ("mía", "mía"),
    ("tiếng", "tiếng"),
    ("chiều", "chiều"),
    ("yếu", "yếu"),
    ("yểu", "yểu"),
    ("rượu", "rượu"),
    ("hươu", "hươu"),
    ("người", "người"),
    ("mười", "mười"),
    ("nửa", "nửa"),
    ("đường", "đường"),
    ("ruột", "ruột"),
    ("muỗi", "muỗi"),
    ("oái", "oái"),
    ("uống", "uống"),
    ("ước", "ước"),
    ("ỉu", "ỉu"),
    ("xoong", "xoong"),
];

#[test]
fn tones_sit_where_the_spelling_rules_say() {
    for method in METHODS {
        for (modern, old) in PLACED {
            for (style, expected) in [(ToneStyle::Modern, modern), (ToneStyle::Old, old)] {
                let o = Options {
                    tone_style: style,
                    ..options(method)
                };
                // "xoong": Telex cần gõ ba chữ o.
                if expected == "xoong" && method != InputMethod::Vni {
                    assert_eq!(convert("xooong", &o), "xoong");
                    continue;
                }
                let keys = keys_for(expected, method);
                assert_eq!(convert(&keys, &o), expected, "{method:?} {style:?}: {keys}");
                let upper = expected.to_uppercase();
                let keys = keys_for(&upper, method);
                assert_eq!(convert(&keys, &o), upper, "{method:?} {style:?}: {keys}");
            }
        }
    }
}

#[test]
fn correct_sentences_are_left_alone() {
    let mut wrong = vec![];
    for method in METHODS {
        let o = options(method);
        for line in lines(include_str!("cau/cau-dung.txt")) {
            let keys = typed(line, method);
            let got = convert(&format!("{keys} "), &o);
            if loose(&got) != loose(line) {
                wrong.push(format!("{method:?}: {line} -> {got}"));
            }
            // Chữa câu gõ lại cả dòng bằng cùng lõi.
            if line.is_ascii() || !line.chars().any(char::is_lowercase) {
                continue;
            }
            let fixed = Rescuer::default().rescue(&keys, Extent::Line, &o).map(|r| {
                let kept = keys.chars().count() - r.delete;
                keys.chars().take(kept).chain(r.insert.chars()).collect()
            });
            let got: String = fixed.unwrap_or(keys);
            if loose(&got) != loose(line) {
                wrong.push(format!("{method:?}, chữa câu: {line} -> {got}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn common_mistakes_are_fixed() {
    let mut wrong = vec![];
    for method in METHODS {
        for line in lines(include_str!("cau/phai-sua.txt")) {
            let (bad, good) = line.split_once('|').expect("sai|đúng");
            let got = convert(&format!("{} ", typed(bad, method)), &options(method));
            if loose(&got) != loose(good) {
                wrong.push(format!("{method:?}: {bad} -> {got}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn english_words_stay_english() {
    let mut wrong = vec![];
    for method in METHODS {
        for line in lines(include_str!("cau/tieng-anh.txt")) {
            let got = convert(&format!("{} ", typed(line, method)), &options(method));
            if loose(&got) != loose(line) {
                wrong.push(format!("{method:?}: {line} -> {got}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn unicode_text_is_never_taken_for_an_old_encoding() {
    let symbols = [
        "Kích thước 8×8",
        "Căn hộ 5×20 mét, giá trên 3 tỷ",
        "Giảm ½ giá",
        "Diện tích 20×30 m²",
        "trên bàn có 2 × 3 quyển",
        "Trời 35° nắng",
        "Giá 2½ kg",
    ];
    for line in lines(include_str!("cau/cau-dung.txt")).chain(symbols) {
        if line.is_ascii() {
            continue;
        }
        assert_eq!(detect_charset(line), Charset::Unicode, "{line}");
    }
    for line in lines(include_str!("cau/cau-dung.txt")) {
        for old in [Charset::Tcvn3, Charset::Vni] {
            // TCVN3 không có chữ hoa mang dấu.
            let line = if old == Charset::Tcvn3 {
                line.to_lowercase()
            } else {
                line.to_owned()
            };
            let there = convert_charset(&line, Charset::Unicode, old);
            assert_eq!(convert_charset(&there, old, Charset::Unicode), line);
        }
    }
}

proptest! {
    /// Tệp gõ tắt hỏng kiểu gì cũng đọc được, và ghi ra rồi đọc lại thì không mất, không thêm dòng nào.
    #[test]
    fn macro_files_survive_a_round_trip(text in "([a-zđ0-9:\t #]{0,20}(\r?\n|\\PC{0,8})){0,12}") {
        let (macros, _) = Macros::from_lines(&text);
        let (again, refused) = Macros::from_lines(&macros.to_lines());
        prop_assert_eq!(refused.total(), 0);
        prop_assert!(macros.iter().eq(again.iter()));
    }
}
