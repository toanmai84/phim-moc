//! Sửa từ gõ lỡ tay khi đã gõ xong: thiếu dấu mũ ("vietj"), phím `w` tới sớm ("chwua"), thừa một phím
//! thanh ("looxix", "hoxcj"), giữ Shift hơi lâu ("VIệt").
//!
//! Lúc đang gõ thì không đoán: phím còn thiếu có thể tới ngay sau. Chỉ sửa khi nguyên các phím không phải
//! tiếng Việt, và chỉ có đúng một cách sửa cho ra âm tiết có thật.

use crate::compose::{self, is_tone_key, is_vowel_key};
use crate::real;
use crate::syllable::{self, Letter, Mark, Word};
use crate::{InputMethod, Options, english};

/// Tên và từ nước ngoài hay gặp mà thêm một dấu mũ, hay đổi chỗ hai phím, thì thành chữ Việt (hiển, triết,
/// rếu, cúp, quản…).
const FOREIGN: &[&str] = &[
    "cmax", "cohost", "cpus", "deux", "dieux", "donar", "donas", "donax", "gains", "gaits",
    "geist", "hiern", "honer", "lesch", "leur", "lyas", "quran", "reus", "sechs", "tahir", "techs",
    "tmux", "totes", "triens", "triest", "tyus", "viest", "xmas", "yeux",
];

/// Phụ âm đầu của tiếng Anh: "snags" không phải "sangs", "Stoj" không phải "sotj".
const FOREIGN_INITIALS: &[&str] = &["gn", "kn", "sn", "sp", "st", "tr"];

/// Kéo dài một chữ kiểu trò chuyện: "quasa" → quáa. Chữ `a`, `e` thứ hai đáng lẽ là dấu mũ, nhưng "quấ",
/// "dậ", "nhế" không có thật.
const DRAWN_OUT: &[&str] = &["afa", "aja", "asa", "daja", "nhese", "quasa"];

/// Thiếu dấu mũ thì có hai chữ ("nguoif": người, nguồi), nhưng trong văn bản thật chữ này gặp nhiều hơn chữ kia
/// từ hai chục lần trở lên (đếm trên 1,5 triệu chữ).
const LIKELY: &[&str] = &[
    "buổi",
    "buồn",
    "buồng",
    "chuột",
    "chuộc",
    "cuống",
    "cuộc",
    "cưỡng",
    "dưới",
    "dường",
    "dược",
    "được",
    "lưỡng",
    "lược",
    "lượt",
    "muối",
    "muốn",
    "mười",
    "người",
    "nước",
    "ruồi",
    "rước",
    "suốt",
    "sướng",
    "thuộc",
    "thường",
    "thưởng",
    "trường",
    "tuổi",
    "uống",
    "vuốt",
    "vượt",
    "xưởng",
];

/// Các phím đáng lẽ phải gõ. `None`: từ không có lỗi, hoặc không chắc người dùng muốn chữ gì.
pub(crate) fn mend(keys: &[char], options: &Options) -> Option<Vec<char>> {
    mend_composed(keys, &compose::compose(keys, options), options)
}

/// Như [`mend`], khi đã có sẵn kết quả của [`compose::compose`].
pub(crate) fn mend_composed(
    keys: &[char],
    composed: &Result<Word, String>,
    options: &Options,
) -> Option<Vec<char>> {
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
    if !asks_for_marks(keys)
        || !is_evenly_cased(keys)
        || english::is_common_word(keys)
        || english::is_one_of(FOREIGN, keys)
    {
        return None;
    }
    let word = match composed {
        // Đang hiện nguyên phím, hoặc đã huỷ dấu.
        Err(_) => {
            return with_late_w(keys, options)
                .or_else(|| without_extra_tone(keys, options))
                .or_else(|| with_keys_in_order(keys, options));
        }
        Ok(word) => word,
    };
    // Vần có thật thì để yên, dù âm tiết chưa ai viết ("ngoè", "roá"): đó là chữ cố ý gõ. Trừ khi `w` tới sớm:
    // "nhwu" (nhưu) → như.
    if real::has_rime(word) {
        let odd = has_w(keys) && !real::is_attested(word);
        return odd.then(|| with_late_w(keys, options)).flatten();
    }
    // Chữ đang có dấu mũ, móc mà không dính tới `w` thì không thiếu gì.
    if has_marked_vowel(word) && !has_w(keys) {
        return with_keys_in_order(keys, options);
    }
    with_missing_mark(keys, word, options)
        .or_else(|| with_late_w(keys, options))
        .or_else(|| with_keys_in_order(keys, options))
}

/// "khoogn" → không, "hagnf" → hàng, "ngyaf" → ngày: hai phím cạnh nhau tới ngược thứ tự. Chỉ khi đúng một cách
/// đổi chỗ ra chữ có thật, có dấu, gõ theo thứ tự thường: tên nước ngoài ("Heine", "Kahan") đổi chỗ thì cũng ra
/// chữ Việt, nhưng thứ tự phím lạ.
fn with_keys_in_order(keys: &[char], options: &Options) -> Option<Vec<char>> {
    let vowel = keys.iter().position(|&k| is_vowel_key(k))?;
    if keys.len() < 4 || keys.iter().all(char::is_ascii_uppercase) || undoes_a_mark(keys) {
        return None;
    }
    // Gõ nhanh phụ âm ("cc" là "ch") thì đổi chỗ kiểu gì cũng ra chữ.
    let options = &Options {
        quick_consonants: false,
        ..options.clone()
    };
    let tones = tones(keys);
    let foreign = english::is_one_of(FOREIGN_INITIALS, &keys[..vowel]);
    let mut found: Option<(Vec<char>, String)> = None;
    for at in 1..keys.len() {
        let (a, b) = (keys[at - 1], keys[at]);
        // `w` tới sớm đã có `with_late_w` lo; "laws" không phải "lwas", "form" không phải "ofrm".
        let is_w = |k: char| k.eq_ignore_ascii_case(&'w');
        let early_w = at <= vowel && (is_w(a) || is_w(b)) || at == vowel + 1 && is_w(b);
        let crosses = is_vowel_key(a) != is_vowel_key(b);
        if crosses && (at == 1 || tones == 0 || foreign && at == vowel) {
            continue;
        }
        // "bios", "Dior", "goings".
        let i_and_o =
            |x: char, y: char| x.eq_ignore_ascii_case(&'i') && y.eq_ignore_ascii_case(&'o');
        if a.eq_ignore_ascii_case(&b) || early_w || i_and_o(a, b) || i_and_o(b, a) {
            continue;
        }
        let mut full = keys.to_vec();
        full.swap(at - 1, at);
        // Chữ hoa đứng yên chỗ của nó.
        if a.is_ascii_uppercase() != b.is_ascii_uppercase() {
            full[at - 1].make_ascii_uppercase();
            full[at].make_ascii_lowercase();
        }
        // "Gray" không phải "gary": phím thanh không tự dưng mà có.
        if self::tones(&full) != tones
            || compose::is_oddly_ordered(&full)
            || !is_attested(&full, options)
        {
            continue;
        }
        let text = compose::transform(&full, options);
        if text.is_ascii() {
            continue;
        }
        match &found {
            Some((_, other)) if *other != text => return None,
            _ => found = Some((full, text)),
        }
    }
    found.map(|(full, _)| full)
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

/// Có phím để bỏ dấu không: chữ "đ", dấu mũ, dấu móc hay phím thanh. Không có thì không có gì để sửa.
fn asks_for_marks(keys: &[char]) -> bool {
    let doubled = |pair: &[char]| {
        pair[0].eq_ignore_ascii_case(&pair[1])
            && matches!(pair[0].to_ascii_lowercase(), 'a' | 'e' | 'o' | 'd')
    };
    has_w(keys) || tones(keys) > 0 || keys.windows(2).any(doubled)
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

/// Gõ đúp "w" hay phím thanh, gõ ba lần "a", "e", "o", "d" là cố ý huỷ dấu: "nguowwif" là muốn "nguowif".
fn undoes_a_mark(keys: &[char]) -> bool {
    let same = |keys: &[char]| keys.windows(2).all(|k| k[0].eq_ignore_ascii_case(&k[1]));
    let is_w = |k: char| k.eq_ignore_ascii_case(&'w');
    keys.windows(2)
        .any(|k| same(k) && (is_w(k[0]) || is_tone_key(k[0])))
        || keys.windows(3).any(same)
}

/// Số phím thanh sau nguyên âm đầu tiên.
fn tones(keys: &[char]) -> usize {
    let rest = keys.iter().skip_while(|&&k| !is_vowel_key(k));
    rest.filter(|&&k| is_tone_key(k)).count()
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
/// là đủ biết. "Luongs" có thể là luống hay lướng: không đoán, trừ các chữ trong [`LIKELY`].
fn with_missing_mark(keys: &[char], word: &Word, options: &Options) -> Option<Vec<char>> {
    only_tone(keys)?;
    // "Siren", "Curzon", "Bufo".
    if compose::is_oddly_ordered(keys) {
        return None;
    }
    if has_marked_vowel(word) {
        return None;
    }
    let likely = |keys: &[char]| {
        let text = compose::transform(keys, options).to_lowercase();
        LIKELY.contains(&text.as_str())
    };
    let mut found: Option<Vec<char>> = None;
    let mut unsure = false;
    for (i, &key) in keys.iter().enumerate() {
        let marks: &[char] = match key.to_ascii_lowercase() {
            'a' | 'e' => &[key],
            'o' => &[key, 'w'],
            _ => continue,
        };
        for &mark in marks {
            let mut full = keys.to_vec();
            full.insert(i + 1, mark);
            if !is_attested(&full, options) {
                continue;
            }
            if likely(&full) {
                return Some(full);
            }
            unsure |= found.replace(full).is_some();
        }
    }
    found.filter(|_| !unsure)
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
/// "j"; "f" và "x" thì phải đúng là dấu đã có. "s" và "r" thì tiếng Anh hay có hai ("tests", "error"), trừ khi
/// giữa chúng là "n", "ng", "nh": "tieesngs" → tiếng. Gõ đúp ngay ("rooff") là huỷ dấu.
fn without_extra_tone(keys: &[char], options: &Options) -> Option<Vec<char>> {
    let (&last, head) = keys.split_last()?;
    let first = only_tone(head)?;
    // "AFAMF": viết hoa cả là chữ viết tắt.
    if first + 1 == head.len() || keys.iter().all(char::is_ascii_uppercase) {
        return None;
    }
    let same = last.eq_ignore_ascii_case(&head[first]);
    let kept = if same {
        head.to_vec()
    } else {
        let mut kept = keys.to_vec();
        kept.remove(first);
        kept
    };
    let clear = match last.to_ascii_lowercase() {
        'j' => true,
        'f' | 'x' => same,
        's' | 'r' => {
            let between: String = head[first + 1..].iter().collect();
            same && matches!(between.to_ascii_lowercase().as_str(), "n" | "ng" | "nh")
        }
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
        for word in ["luongs", "cuois", "thuocs", "huongs"] {
            assert_eq!(typed(word, &Options::default()), word);
        }
    }

    #[test]
    fn the_word_everyone_writes_wins_over_a_rare_one() {
        check(&[
            ("nguoif", "người"),
            ("Truongf", "Trường"),
            ("cuocj", "cuộc"),
            ("muons", "muốn"),
            ("nuocs", "nước"),
            ("dduocj", "được"),
            ("tuoir", "tuổi"),
        ]);
    }

    #[test]
    fn two_keys_typed_in_the_wrong_order_are_put_back() {
        check(&[
            ("khoogn", "không"),
            ("ddagn", "đang"),
            ("nhuwgn", "nhưng"),
            ("hagnf", "hàng"),
            ("tieesgn", "tiếng"),
            ("teiengs", "tiếng"),
            ("ngyaf", "ngày"),
            ("Nagyf", "Ngày"),
            ("cahof", "chào"),
            ("hnafg", "hàng"),
            ("nugowif", "người"),
            ("Vietej", "Việt"),
            // Chữ hiếm gõ đúng thứ tự thì để yên.
            ("ngoef", "ngoè"),
            ("roas", "roá"),
        ]);
    }

    #[test]
    fn a_doubled_w_is_a_deliberate_undo() {
        check(&[
            ("nhwu", "như"),
            ("uww", "uw"),
            ("xuwwa", "xuwa"),
            ("nguowwif", "nguowif"),
        ]);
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
            // Xoá lùi giữa từ rồi gõ lại phần sau.
            ("tieesngs", "tiếng"),
            ("toasns", "toán"),
            ("tuowrngr", "tưởng"),
        ]);
    }

    #[test]
    fn foreign_words_are_not_mended() {
        for word in [
            "swung",
            "use",
            "Quran",
            "Cmax",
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
            "Gray",
            "Brown",
            "Heine",
            "Seine",
            "Chinese",
            "Drama",
            "form",
            "whom",
            "three",
            "knee",
            "Swan",
            "laws",
            "Dior",
            "bios",
            "snags",
            "Stoj",
            "Donax",
            "NSUTF",
            "tests",
            "roosts",
            "error",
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
