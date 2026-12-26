//! Sửa từ gõ lỡ tay khi đã gõ xong: thiếu dấu mũ ("vietj"), phím `w` tới sớm ("chwua"), thừa một phím
//! thanh ("looxix", "hoxcj"), giữ Shift hơi lâu ("VIệt").
//!
//! Lúc đang gõ thì không đoán: phím còn thiếu có thể tới ngay sau. Chỉ sửa khi nguyên các phím không phải
//! tiếng Việt, và chỉ có đúng một cách sửa cho ra âm tiết có thật.

use crate::compose::{self, is_tone_key, is_vowel_key};
use crate::real;
use crate::syllable::{self, Letter, Mark, Word};
use crate::{InputMethod, Options, english};

/// Tên và từ nước ngoài hay gặp mà thêm một dấu mũ thì thành chữ Việt (hiển, triết, rếu…).
const FOREIGN: &[&str] = &[
    "deux", "dieux", "hiern", "lesch", "leur", "reus", "sechs", "triens", "triest", "viest", "yeux",
];

/// Kéo dài một chữ kiểu trò chuyện: "quasa" → quáa. Chữ `a`, `e` thứ hai đáng lẽ là dấu mũ, nhưng "quấ",
/// "dậ", "nhế" không có thật.
const DRAWN_OUT: &[&str] = &["afa", "aja", "asa", "daja", "nhese", "quasa"];

/// Các phím đáng lẽ phải gõ. `None`: từ không có lỗi, hoặc không chắc người dùng muốn chữ gì.
pub(crate) fn mend(keys: &[char], options: &Options) -> Option<Vec<char>> {
    if !options.spell_check {
        return None;
    }
    if let Some(keys) = with_shift_released(keys, options) {
        return Some(keys);
    }
    if options.input_method == InputMethod::Vni {
        return None;
    }
    // "Asa" viết hoa là tên.
    let word = keys.len() > 3 || keys.first().is_some_and(char::is_ascii_lowercase);
    if word && is_evenly_cased(keys) && english::is_one_of(DRAWN_OUT, keys) {
        // Dấu mũ gõ đúp thì thành hai chữ rời.
        return keys.last().map(|&last| [keys, &[last]].concat());
    }
    if !may_need_mending(keys)
        || !is_evenly_cased(keys)
        || english::is_common_word(keys)
        || english::is_one_of(FOREIGN, keys)
    {
        return None;
    }
    match compose::compose(keys, options) {
        // Chữ đang có dấu mũ, móc mà không dính tới `w` thì không thiếu gì: khỏi tra bảng vần.
        Ok(word) if has_marked_vowel(&word) && !has_w(keys) || real::has_rime(&word) => None,
        Ok(word) => with_missing_mark(keys, &word, options).or_else(|| with_late_w(keys, options)),
        // Đang hiện nguyên phím, hoặc đã huỷ dấu.
        Err(_) => with_late_w(keys, options).or_else(|| without_extra_tone(keys, options)),
    }
}

/// "VIệt", "THanh" → Việt, Thanh: nhả Shift chậm một nhịp. Chữ không dấu thì phải mở đầu bằng phụ âm hai
/// chữ hoặc đủ dài: "MAc", "IOn" có thể là ký hiệu.
fn with_shift_released(keys: &[char], options: &Options) -> Option<Vec<char>> {
    let capitals = keys.iter().take_while(|k| !k.is_ascii_lowercase()).count();
    if !(2..=4).contains(&capitals) || !keys[0].is_ascii_uppercase() || keys.len() == capitals {
        return None;
    }
    let shown = compose::transform(keys, options);
    let mut chars = shown.chars();
    let (first, second) = (chars.next()?, chars.next()?);
    let rest = chars.as_str();
    if !first.is_uppercase()
        || !second.is_uppercase()
        || rest.is_empty()
        || !rest.chars().all(char::is_lowercase)
    {
        return None;
    }
    let digraph = matches!(
        (first, second),
        ('T' | 'N' | 'C' | 'K' | 'P' | 'G', 'H') | ('T', 'R') | ('N', 'G')
    );
    if shown.is_ascii() && !digraph && shown.len() < 4 {
        return None;
    }
    let wanted: String = [first]
        .into_iter()
        .chain(second.to_lowercase())
        .chain(rest.chars())
        .collect();
    (1..capitals).find_map(|at| {
        let mut fixed = keys.to_vec();
        for key in &mut fixed[at..capitals] {
            key.make_ascii_lowercase();
        }
        (compose::transform(&fixed, options) == wanted && is_attested(&fixed, options))
            .then_some(fixed)
    })
}

/// Đủ phím để sửa không: phần lớn các từ dừng ngay ở đây, khỏi phải ghép lại từ các phím.
fn may_need_mending(keys: &[char]) -> bool {
    let vowel = |k: &char| is_vowel_key(*k) || k.eq_ignore_ascii_case(&'w');
    let Some(at) = keys.iter().position(vowel) else {
        return false;
    };
    let (initial, rest) = keys.split_at(at);
    // "chwua", và "giwof": chữ i của phụ âm đầu "gi".
    let early_w =
        !initial.is_empty() && matches!(rest, ['w' | 'W', ..] | ['i' | 'I', 'w' | 'W', ..]);
    let twice = |key: char| rest.iter().filter(|k| k.eq_ignore_ascii_case(&key)).count() > 1;
    match rest.iter().filter(|&&k| is_tone_key(k)).count() {
        _ if early_w => true,
        0 => false,
        // Đã có phím dấu mũ, dấu móc: không thiếu gì.
        1 => !has_w(rest) && !['a', 'e', 'o'].into_iter().any(twice),
        _ => true,
    }
}

fn has_w(keys: &[char]) -> bool {
    keys.iter().any(|k| k.eq_ignore_ascii_case(&'w'))
}

fn has_marked_vowel(word: &Word) -> bool {
    let marked = |l: &Letter| syllable::is_vowel(l.base) && l.mark != Mark::None;
    word.letters.iter().any(marked)
}

/// "VieTj": chữ hoa giữa từ là tên riêng, mật khẩu.
fn is_evenly_cased(keys: &[char]) -> bool {
    let rest = keys.get(1..).unwrap_or_default();
    rest.iter().all(char::is_ascii_lowercase) || keys.iter().all(char::is_ascii_uppercase)
}

/// Các phím ghép thành một âm tiết có thật.
fn is_attested(keys: &[char], options: &Options) -> bool {
    compose::compose(keys, options).is_ok_and(|word| real::is_attested(&word))
}

/// Phím thanh duy nhất, đứng sau nguyên âm (hay `w`) đầu tiên. Không có, hoặc có hơn một: `None`.
fn only_tone(keys: &[char]) -> Option<usize> {
    let vowel = keys
        .iter()
        .position(|&k| is_vowel_key(k) || k.eq_ignore_ascii_case(&'w'))?;
    let mut tones = (vowel..keys.len()).filter(|&i| is_tone_key(keys[i]));
    tones.next().filter(|_| tones.next().is_none())
}

/// "vietj" → việt, "nhieuf" → nhiều, "thues" → thuế. Vần "iêt" không có dạng thiếu dấu mũ, nên có dấu thanh
/// là đủ biết. "muons" có thể là muốn hay mướn: không đoán.
fn with_missing_mark(keys: &[char], word: &Word, options: &Options) -> Option<Vec<char>> {
    only_tone(keys)?;
    // "Siren", "Curzon", "Bufo".
    if compose::is_oddly_ordered(keys) {
        return None;
    }
    if has_marked_vowel(word) {
        return None;
    }
    let mut found = None;
    for (i, &key) in keys.iter().enumerate() {
        let marks: &[char] = match key.to_ascii_lowercase() {
            'a' | 'e' => &[key],
            'o' => &[key, 'w'],
            _ => continue,
        };
        for &mark in marks {
            let mut full = keys.to_vec();
            full.insert(i + 1, mark);
            if is_attested(&full, options) && found.replace(full).is_some() {
                return None;
            }
        }
    }
    found
}

/// "chwua" → chưa, "nwuocs" → nước, "lwams" → lắm: tay trái nhanh hơn tay phải một nhịp. Tiếng Anh cũng có
/// "swung", "two", "swans": bỏ qua các phụ âm hay đứng trước "w", trừ "wu" thì chỉ có "swu".
fn with_late_w(keys: &[char], options: &Options) -> Option<Vec<char>> {
    const BEFORE_W: &[&str] = &["b", "d", "g", "h", "k", "s", "t", "th"];
    let at = keys.iter().position(|k| k.eq_ignore_ascii_case(&'w'))?;
    let initial: String = keys[..at].iter().map(char::to_ascii_lowercase).collect();
    let fits = match keys.get(at + 1)?.to_ascii_lowercase() {
        'u' => initial != "s",
        'a' | 'o' => !BEFORE_W.contains(&initial.as_str()) && only_tone(keys).is_some(),
        _ => false,
    };
    // Trước "w" chỉ có phụ âm đầu: "gi" cũng là phụ âm.
    if !fits || at == 0 || initial != "gi" && initial.contains(syllable::is_vowel) {
        return None;
    }
    let mut full = keys.to_vec();
    full.swap(at, at + 1);
    is_attested(&full, options).then_some(full)
}

/// "roofif" → rồi: gõ dấu hai lần. "hoxcj" → học: dấu đầu gõ nhầm. Không từ tiếng Anh nào kết thúc bằng
/// "j"; "f" và "x" thì phải đúng là dấu đã có. Gõ đúp ngay ("rooff") là huỷ dấu.
fn without_extra_tone(keys: &[char], options: &Options) -> Option<Vec<char>> {
    let (&last, head) = keys.split_last()?;
    let first = only_tone(head)?;
    // "AFAMF": viết hoa cả là chữ viết tắt.
    if first + 1 == head.len() || keys.iter().all(char::is_ascii_uppercase) {
        return None;
    }
    let kept = if last.eq_ignore_ascii_case(&head[first]) {
        head.to_vec()
    } else {
        let mut kept = keys.to_vec();
        kept.remove(first);
        kept
    };
    let clear = match last.to_ascii_lowercase() {
        'j' => true,
        'f' | 'x' => last.eq_ignore_ascii_case(&head[first]),
        _ => false,
    };
    (clear && is_attested(&kept, options)).then_some(kept)
}

#[cfg(test)]
mod tests {
    use crate::{Engine, InputMethod, Options, convert};

    /// Gõ xong từ bằng dấu cách.
    fn typed(keys: &str, options: &Options) -> String {
        convert(&format!("{keys} "), options).trim_end().to_owned()
    }

    fn check(cases: &[(&str, &str)]) {
        for (keys, text) in cases {
            assert_eq!(typed(keys, &Options::default()), *text, "{keys}");
        }
    }

    #[test]
    fn a_forgotten_mark_is_filled_in() {
        check(&[
            ("vietj", "việt"),
            ("Vietj", "Việt"),
            ("VIETJ", "VIỆT"),
            ("tiengs", "tiếng"),
            ("tiesng", "tiếng"),
            ("nhieuf", "nhiều"),
            ("chieus", "chiếu"),
            ("ddieuf", "điều"),
            ("nguyenx", "nguyễn"),
            ("tuyetj", "tuyệt"),
            ("quyets", "quyết"),
            ("Tuans", "Tuấn"),
            ("xuats", "xuất"),
            ("thues", "thuế"),
            ("neus", "nếu"),
            ("benhj", "bệnh"),
            ("bejnh", "bệnh"),
            ("lenhj", "lệnh"),
            ("kechs", "kếch"),
            ("ruouj", "rượu"),
            ("giuongf", "giường"),
        ]);
    }

    #[test]
    fn shift_held_a_little_too_long_is_understood() {
        check(&[
            ("VIeetj", "Việt"),
            ("THanh", "Thanh"),
            ("NGuyeenx", "Nguyễn"),
            ("DDIeemr", "Điểm"),
            ("TUWowngf", "Tường"),
            ("HOangf,", "Hoàng,"),
            // Viết hoa có ý, tên riêng, ký hiệu.
            ("VIEETJ", "VIỆT"),
            ("GHz MAc IOn", "GHz MAc IOn"),
            ("MErcury THeou", "MErcury THeou"),
            ("DTs PCs", "DTs PCs"),
        ]);
        let vni = Options {
            input_method: InputMethod::Vni,
            ..Options::default()
        };
        assert_eq!(typed("VIe65t D9Ie6m3 A4", &vni), "Việt Điểm A4");
    }

    #[test]
    fn a_word_with_two_readings_is_left_alone() {
        for word in ["muons", "cuocj", "truongf", "luongs"] {
            assert_eq!(typed(word, &Options::default()), word);
        }
    }

    #[test]
    fn a_w_typed_one_key_too_early_is_understood() {
        check(&[
            ("chwua", "chưa"),
            ("nwuocs", "nước"),
            ("thwuong", "thương"),
            ("hwuou", "hươu"),
            ("ngwuowif", "người"),
            ("mwuownj", "mượn"),
            ("lwams", "lắm"),
            ("giwof", "giờ"),
            // "w" ở đây là "ư", vốn đã đúng.
            ("ddwocj", "được"),
            ("ngwoif", "người"),
            ("cwuf", "cừu"),
        ]);
    }

    #[test]
    fn a_tone_typed_twice_or_corrected_later_counts_once() {
        check(&[
            ("roofif", "rồi"),
            ("looxix", "lỗi"),
            ("ngoafif", "ngoài"),
            ("hoxcj", "học"),
            ("taxtj", "tạt"),
            ("thixchj", "thịch"),
        ]);
    }

    #[test]
    fn foreign_words_are_not_mended() {
        for word in [
            "swung",
            "use",
            "diets",
            "Siren",
            "Curzon",
            "Bufo",
            "died",
            "dyed",
            "swum",
            "two",
            "swans",
            "swaps",
            "Hwang",
            "Kwan",
            "Twain",
            "basis",
            "misuse",
            "useEffect",
            "Zeus",
            "users",
            "lies",
            "flies",
            "tiers",
            "piers",
            "texts",
            "VieTj",
            "just",
            "Hiern",
            "Asa",
            "leur",
            "AFAMF",
        ] {
            assert_eq!(typed(word, &Options::default()), word);
        }
    }

    /// Chữ số ở VNI có thể là số thật: "tuan1", "chuong2".
    #[test]
    fn numbers_are_not_tones_in_vni() {
        let vni = Options {
            input_method: InputMethod::Vni,
            ..Options::default()
        };
        for word in ["chuong2", "lien5"] {
            assert_eq!(typed(word, &vni), word);
        }
    }

    #[test]
    fn typing_the_word_again_keeps_the_keys() {
        let mut engine = Engine::default();
        for (last, expected) in [("cho", "Huế"), ("Hues", "Hues")] {
            engine.reset();
            engine.read_before("cho ", false, Some(last));
            "Hues".chars().for_each(|c| drop(engine.push_key(c)));
            assert_eq!(engine.restored(Some(' ')).as_deref(), Some(expected));
        }
        for (method, keys) in [(InputMethod::Telex, "VIeetj"), (InputMethod::Vni, "VIe65t")] {
            let mut engine = Engine::new(Options {
                input_method: method,
                ..Options::default()
            });
            for (last, expected) in [("cho", Some("Việt")), (keys, None)] {
                engine.reset();
                engine.read_before("cho ", false, Some(last));
                keys.chars().for_each(|c| drop(engine.push_key(c)));
                assert_eq!(engine.restored(Some(' ')).as_deref(), expected, "{keys}");
            }
        }
    }

    #[test]
    fn a_mended_word_can_be_edited_again() {
        let mut engine = Engine::default();
        assert!(engine.resume("vietj", "việt"));
        assert_eq!(engine.current_word(), "việt");
        assert!(engine.resume("vietj", "việ"));
        engine.push_key('n');
        assert_eq!(engine.current_word(), "viện");
        assert!(engine.resume("chwua", "chưa"));
        engine.push_key('s');
        assert_eq!(engine.current_word(), "chứa");
    }
}
