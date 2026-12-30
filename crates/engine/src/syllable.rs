//! Cấu trúc âm tiết tiếng Việt: chữ cái, dấu phụ, dấu thanh, kiểm tra hợp lệ
//! và hiển thị ra chữ Unicode dựng sẵn (NFC).
//!
//! Một âm tiết = phụ âm đầu + vần chính (nguyên âm) + phụ âm cuối, kèm một dấu thanh.
//! Viết độc lập từ quy tắc chính tả, không dựa trên mã của bộ gõ khác.

use crate::ToneStyle;

/// Dấu phụ gắn vào một chữ cái.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Mark {
    #[default]
    None,
    /// Dấu mũ: â ê ô
    Hat,
    /// Dấu trăng: ă
    Breve,
    /// Dấu móc: ơ ư
    Horn,
    /// Gạch ngang: đ
    Stroke,
}

/// Dấu thanh của cả âm tiết. Thứ tự khớp với cột trong [`VOWEL_ROWS`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Tone {
    #[default]
    None,
    Grave,
    Acute,
    Hook,
    Tilde,
    Dot,
}

/// Một chữ cái trong từ đang gõ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Letter {
    /// Chữ thường gốc (a–z). Ký tự khác chữ cái ASCII được giữ nguyên ở đây.
    pub base: char,
    pub upper: bool,
    pub mark: Mark,
    /// Chữ "ư" sinh ra từ phím `w` đứng riêng (Telex): huỷ thì bỏ hẳn chữ.
    pub from_w: bool,
    /// Chữ "ư" có móc nhờ một phím chung với "ơ" đứng sau ("uow"): cuối từ có thể là "uơ".
    pub paired: bool,
    /// Chữ "ơ", "ư" sinh ra từ phím `[` `]`: gõ lại phím đó thì ra dấu ngoặc.
    pub from_bracket: bool,
}

impl Letter {
    pub fn from_key(key: char) -> Self {
        Self {
            base: key.to_ascii_lowercase(),
            upper: key.is_ascii_uppercase(),
            mark: Mark::None,
            from_w: false,
            paired: false,
            from_bracket: false,
        }
    }
}

/// Trạng thái của một từ sau khi xử lý các phím.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Word {
    pub letters: Vec<Letter>,
    pub tone: Tone,
}

pub(crate) fn is_vowel(c: char) -> bool {
    matches!(c, 'a' | 'e' | 'i' | 'o' | 'u' | 'y')
}

/// Phụ âm đầu hợp lệ.
pub(crate) const INITIALS: &[&str] = &[
    "b", "c", "ch", "d", "đ", "g", "gh", "gi", "h", "k", "kh", "l", "m", "n", "ng", "ngh", "nh",
    "p", "ph", "qu", "r", "s", "t", "th", "tr", "v", "x",
];

/// Âm đầu ngoài chính tả mà người Việt vẫn viết: zô, zậy, dzũng, dzô.
const PLAYFUL_INITIALS: &[&str] = &["z", "dz"];

/// Tên riêng có phụ âm mà chính tả không có: Kon Plông, Chư Prông, họ Kpă, Chư Păh, Chư Pưh, Ia Đrăng,
/// M'Đrắk, Đạ Tẻh, người Hrê, Brâu, Hmông, Xtiêng; Phnôm Pênh. Chỉ nhận đúng các chữ này, để không
/// vướng tiếng Anh (plow, brawn).
const HIGHLAND: &[&str] = &[
    "plông", "prông", "kpă", "kpăng", "păh", "pưh", "đrăk", "đrắk", "đrăng", "tẻh", "hrê", "brâu",
    "hmông", "stiêng", "xtiêng", "phnôm",
];

/// Từ là phần đầu của một tên trong [`HIGHLAND`]; chữ chưa có dấu được coi như sẽ thêm sau.
fn is_highland_name(word: &Word) -> bool {
    HIGHLAND.iter().any(|name| {
        let mut wanted = Tone::None;
        let mut parts = name.chars().map(take_apart).inspect(|p| {
            if p.2 != Tone::None {
                wanted = p.2;
            }
        });
        let same = word.letters.iter().all(|l| {
            parts.next().is_some_and(|(base, mark, _)| {
                l.base == base && (l.mark == Mark::None || l.mark == mark)
            })
        });
        same && (word.tone == Tone::None || word.tone == wanted)
    })
}

/// Tên viết hoa xen kẽ ("MoMo", "YoYo"): chữ thường nằm giữa hai chữ hoa mà lại ghép thành dấu.
pub(crate) fn is_camel_case(word: &Word) -> bool {
    let upper: Vec<bool> = word.letters.iter().map(|l| l.upper).collect();
    let marked = word.tone != Tone::None || word.letters.iter().any(|l| l.mark != Mark::None);
    let abbreviation = word.letters.iter().any(|l| l.mark == Mark::Stroke);
    marked
        && !abbreviation
        && upper.first() == Some(&true)
        && upper
            .iter()
            .position(|u| !u)
            .is_some_and(|low| upper[low..].contains(&true))
}

/// Phụ âm cuối hợp lệ.
pub(crate) const FINALS: &[&str] = &["c", "ch", "m", "n", "ng", "nh", "p", "t"];

/// Vần chính hợp lệ (không kể dấu thanh) và việc có được theo sau bởi phụ âm cuối hay không.
pub(crate) const NUCLEI: &[(&str, bool)] = &[
    ("a", true),
    ("ă", true),
    ("â", true),
    ("e", true),
    ("ê", true),
    ("i", true),
    ("o", true),
    ("ô", true),
    ("ơ", true),
    ("u", true),
    ("ư", true),
    ("y", false),
    ("ai", false),
    ("ao", false),
    ("au", false),
    ("ay", false),
    ("âu", false),
    ("ây", false),
    ("eo", false),
    ("êu", false),
    ("ia", false),
    ("iê", true),
    ("iu", false),
    ("oa", true),
    ("oă", true),
    ("oe", true),
    ("oi", false),
    ("ôi", false),
    ("ơi", false),
    ("oo", true),
    ("ua", false),
    ("uâ", true),
    ("uê", true),
    ("ui", false),
    ("uô", true),
    ("uơ", false),
    ("ưa", false),
    ("ưi", false),
    ("ươ", true),
    ("ưu", false),
    ("uy", true),
    ("yê", true),
    ("iêu", false),
    ("yêu", false),
    ("oai", false),
    ("oay", false),
    ("oao", false),
    ("oeo", false),
    ("uây", false),
    ("uôi", false),
    ("ươi", false),
    ("ươu", false),
    ("uya", false),
    ("uyê", true),
    ("uyu", false),
];

/// Bảng nguyên âm dựng sẵn: (chữ gốc, dấu phụ, 6 dạng theo thứ tự [`Tone`]).
pub(crate) const VOWEL_ROWS: &[(char, Mark, &str)] = &[
    ('a', Mark::None, "aàáảãạ"),
    ('a', Mark::Breve, "ăằắẳẵặ"),
    ('a', Mark::Hat, "âầấẩẫậ"),
    ('e', Mark::None, "eèéẻẽẹ"),
    ('e', Mark::Hat, "êềếểễệ"),
    ('i', Mark::None, "iìíỉĩị"),
    ('o', Mark::None, "oòóỏõọ"),
    ('o', Mark::Hat, "ôồốổỗộ"),
    ('o', Mark::Horn, "ơờớởỡợ"),
    ('u', Mark::None, "uùúủũụ"),
    ('u', Mark::Horn, "ưừứửữự"),
    ('y', Mark::None, "yỳýỷỹỵ"),
];

/// Tách chữ có dấu phụ (không dấu thanh) thành (chữ gốc, dấu phụ).
pub(crate) fn decompose(c: char) -> (char, Mark) {
    match c {
        'ă' => ('a', Mark::Breve),
        'â' => ('a', Mark::Hat),
        'ê' => ('e', Mark::Hat),
        'ô' => ('o', Mark::Hat),
        'ơ' => ('o', Mark::Horn),
        'ư' => ('u', Mark::Horn),
        _ => (c, Mark::None),
    }
}

/// Tách một chữ dựng sẵn thành (chữ gốc giữ hoa/thường, dấu phụ, dấu thanh).
pub(crate) fn take_apart(c: char) -> (char, Mark, Tone) {
    const TONES: [Tone; 6] = [
        Tone::None,
        Tone::Grave,
        Tone::Acute,
        Tone::Hook,
        Tone::Tilde,
        Tone::Dot,
    ];
    // Phần lớn văn bản là chữ không dấu: khỏi dò cả bảng.
    if c.is_ascii() {
        return (c, Mark::None, Tone::None);
    }
    let lower = c.to_lowercase().next().unwrap_or(c);
    let with_case = |base: char| {
        if lower == c {
            base
        } else {
            base.to_ascii_uppercase()
        }
    };
    if lower == 'đ' {
        return (with_case('d'), Mark::Stroke, Tone::None);
    }
    for &(base, mark, forms) in VOWEL_ROWS {
        if let Some((_, tone)) = forms.chars().zip(TONES).find(|&(f, _)| f == lower) {
            return (with_case(base), mark, tone);
        }
    }
    (c, Mark::None, Tone::None)
}

/// Các chữ (bỏ dấu thanh) và dấu thanh của một từ, để so hai từ mà không kể chỗ đặt dấu.
pub(crate) fn fold_tone(text: &str) -> (Vec<(char, Mark)>, Tone) {
    let mut tone = Tone::None;
    let letters = text
        .chars()
        .map(|c| {
            let (base, mark, t) = take_apart(c);
            if t != Tone::None {
                tone = t;
            }
            (base, mark)
        })
        .collect();
    (letters, tone)
}

/// Chữ nguyên âm dựng sẵn. Tổ hợp không có trong bảng thì bỏ dấu phụ.
pub(crate) fn vowel_char(base: char, mark: Mark, tone: Tone) -> char {
    let row = VOWEL_ROWS
        .iter()
        .find(|(b, m, _)| *b == base && *m == mark)
        .or_else(|| {
            VOWEL_ROWS
                .iter()
                .find(|(b, m, _)| *b == base && *m == Mark::None)
        });
    match row {
        Some((_, _, forms)) => forms.chars().nth(tone as usize).unwrap_or(base),
        None => base,
    }
}

/// Tìm vần chính: trả về `(đầu, cuối)` là khoảng chỉ số của các nguyên âm.
/// "qu" và "gi" (khi sau đó còn nguyên âm) được tính là phụ âm đầu.
/// Không có nguyên âm thì `đầu == cuối`.
pub(crate) fn split(letters: &[Letter]) -> (usize, usize) {
    let n = letters.len();
    let mut start = letters.iter().position(|l| is_vowel(l.base)).unwrap_or(n);
    if start == 1 && n >= 2 {
        let (first, second) = (letters[0].base, letters[1].base);
        let qu = first == 'q' && second == 'u';
        let gi = first == 'g' && second == 'i' && n >= 3 && is_vowel(letters[2].base);
        if qu || gi {
            start = 2;
        }
    }
    let end = start
        + letters[start..]
            .iter()
            .take_while(|l| is_vowel(l.base))
            .count();
    (start, end)
}

/// Từ có phải là (phần đầu của) một âm tiết tiếng Việt hợp lệ không.
///
/// Vì người dùng đang gõ dở, vần chưa có phụ âm cuối được phép là phần đầu
/// của một vần hợp lệ, và chữ chưa có dấu phụ được coi như sẽ thêm sau.
pub(crate) fn is_valid(word: &Word) -> bool {
    let letters = &word.letters;
    if letters.iter().any(|l| !l.base.is_ascii_lowercase()) {
        return false;
    }
    let (start, end) = split(letters);
    if is_highland_name(word) {
        return true;
    }

    let mut initial = String::new();
    for l in &letters[..start] {
        match (l.base, l.mark) {
            ('d', Mark::Stroke) => initial.push('đ'),
            (b, Mark::None) => initial.push(b),
            _ => return false,
        }
    }

    if start == end {
        // Chưa có nguyên âm: chỉ hợp lệ khi là phần đầu của một phụ âm đầu, hoặc là chữ viết
        // tắt có "đ" (đc, ĐHQG, SĐT): đã gõ "dd" thì chắc chắn muốn chữ "đ".
        return start == letters.len()
            && word.tone == Tone::None
            && (initial.contains('đ')
                || initial == "kr"
                || INITIALS
                    .iter()
                    .chain(PLAYFUL_INITIALS)
                    .any(|s| s.starts_with(initial.as_str())));
    }
    let nucleus = &letters[start..end];
    // "Gìii" là kéo dài chữ "gì", không phải "gi" ghép với vần "i".
    if initial == "gi" && matches!(nucleus, [i, ..] if i.base == 'i') {
        return false;
    }
    // Địa danh Tây Nguyên: "Krông".
    let krong = initial == "kr" && word.tone == Tone::None && nucleus[0].base == 'o';
    if !initial.is_empty()
        && !krong
        && !INITIALS.contains(&initial.as_str())
        && !PLAYFUL_INITIALS.contains(&initial.as_str())
    {
        return false;
    }

    let mut fin = String::new();
    for l in &letters[end..] {
        if l.mark != Mark::None || is_vowel(l.base) {
            return false;
        }
        fin.push(l.base);
    }
    // "Đắk Lắk", "Đak Pơ": chỉ sau "đ", hoặc "l" đã có dấu trăng, để không vướng tiếng Anh.
    let dak = fin == "k"
        && matches!(nucleus, [a] if a.base == 'a'
            && (initial == "đ" || (initial == "l" && a.mark == Mark::Breve)));
    if !fin.is_empty() && !dak && !FINALS.contains(&fin.as_str()) {
        return false;
    }
    // Vần tắc (c, ch, p, t) chỉ đi với thanh sắc hoặc nặng.
    if matches!(fin.as_str(), "c" | "ch" | "k" | "p" | "t")
        && !matches!(word.tone, Tone::None | Tone::Acute | Tone::Dot)
    {
        return false;
    }

    // Hàm này chạy ở mọi phím: phần lớn các vần khác nhau ngay từ chữ đầu, nên so chữ trước, đếm sau.
    rimes(&initial).any(|(entry, allows_final)| {
        let mut wanted = entry.chars().map(decompose);
        let same = nucleus.iter().all(|l| {
            wanted
                .next()
                .is_some_and(|(b, m)| l.base == b && (l.mark == Mark::None || l.mark == m))
        });
        same && (fin.is_empty() || allows_final && wanted.next().is_none())
    })
}

/// Vần chính đi được với phụ âm đầu này. "qu" đã chiếm mất chữ "u" của vần "uy…", nên phần còn
/// lại theo luật của "uy…": quýt, Quỳnh, quỵ.
pub(crate) fn rimes(initial: &str) -> impl Iterator<Item = (&'static str, bool)> {
    let after_qu = initial == "qu";
    NUCLEI.iter().flat_map(move |&(entry, fin)| {
        let rest = entry.strip_prefix('u').filter(|r| r.starts_with('y'));
        [
            Some((entry, fin)),
            rest.filter(|_| after_qu).map(|r| (r, fin)),
        ]
        .into_iter()
        .flatten()
    })
}

/// "dât", "kêp": vần đóng bằng c, ch, p, t luôn có dấu sắc hoặc nặng, nên đây là data, keep. Vần dài
/// hơn hay chữ có móc ("viêt", "chăc") thì phím gõ không giống tiếng Anh: gần như chắc là quên dấu
/// thanh, để yên cho dễ sửa.
///
/// "ưc", "ưp" mà chữ "ư" gõ bằng một phím `w` đứng đầu cũng vậy: WC, wp.
pub(crate) fn lacks_tone(word: &Word) -> bool {
    let (start, end) = split(&word.letters);
    word.tone == Tone::None
        && end - start == 1
        && (word.letters[start].mark == Mark::Hat || word.letters[0].from_w)
        && !word.letters.iter().any(|l| l.mark == Mark::Stroke)
        && matches!(
            word.letters[end..].first().map(|l| l.base),
            Some('c' | 'p' | 't')
        )
}

/// "cuâ", "tiê": các vần này luôn có phụ âm cuối, nên từ chưa xong (hay là "cuaa" kéo dài chữ a).
pub(crate) fn lacks_final(word: &Word) -> bool {
    let (start, end) = split(&word.letters);
    let rime: Vec<(char, Mark)> = word.letters[start..end]
        .iter()
        .map(|l| (l.base, l.mark))
        .collect();
    // Họ Niê của người Ê Đê.
    let nie = start == 1 && word.letters[0].base == 'n' && rime.len() == 2 && rime[0].0 == 'i';
    end == word.letters.len()
        && !nie
        && word.letters[..start].iter().all(|l| l.mark == Mark::None)
        && ["uâ", "iê", "yê", "uô", "oă", "uyê"]
            .iter()
            .any(|open| open.chars().map(decompose).eq(rime.iter().copied()))
}

/// "nă", "dưo": không từ nào dừng ở đó, "ă" luôn có chữ theo sau và "ưo" luôn thành "ươ".
pub(crate) fn is_half_open(word: &Word) -> bool {
    let (start, end) = split(&word.letters);
    end == word.letters.len()
        && match &word.letters[start..] {
            [a] => start > 0 && a.mark == Mark::Breve,
            [u, o] => (u.base, u.mark, o.base, o.mark) == ('u', Mark::Horn, 'o', Mark::None),
            _ => false,
        }
}

/// Từ đã có dấu mà vần còn thiếu dấu phụ ("yés", "ủe", "líe"): không phải tiếng Việt, gần như
/// chắc là tiếng Anh (yes, user, lies). Chỉ hỏi khi từ đã gõ xong, vì đang gõ dở thì dấu phụ có
/// thể tới sau ("viẹt" rồi mới thành "việt"). Đã gõ "đ" thì không tính: chắc chắn là tiếng Việt.
pub(crate) fn is_unfinished(word: &Word) -> bool {
    let mut letters = word.letters.clone();
    settle(&mut letters);
    let marked = word.tone != Tone::None || letters.iter().any(|l| l.mark != Mark::None);
    if !marked || letters.iter().any(|l| l.mark == Mark::Stroke) {
        return false;
    }
    let (start, end) = split(&letters);
    if lacks_tone(word) || lacks_final(word) {
        return true;
    }
    // "Ă" không bao giờ đứng cuối từ, trừ khi viết riêng chữ ấy, hay họ "Kpă": law, saws.
    let kpa = letters.len() == 3 && letters[0].base == 'k' && letters[1].base == 'p';
    if start > 0 && !kpa && letters.len() == start + 1 && letters[start].mark == Mark::Breve {
        return true;
    }
    let initial: String = letters[..start].iter().map(|l| l.base).collect();
    !rimes(&initial).any(|(entry, _)| {
        entry
            .chars()
            .map(decompose)
            .eq(letters[start..end].iter().map(|l| (l.base, l.mark)))
    })
}

/// Hoàn chỉnh cặp "uo" có móc theo chính tả, không phụ thuộc thứ tự gõ:
/// - "ưo" còn chữ theo sau luôn là "ươ" ("dduwocj" → được, "nguwoif" → người);
/// - cuối từ sau h, kh, th là "uơ" (huơ, khuơ, thuở), trừ khi "ư" được gõ riêng.
pub(crate) fn settle(letters: &mut [Letter]) {
    let (start, end) = split(letters);
    let more = letters.len() > start + 2;
    let after_h = start > 0 && letters[start - 1].base == 'h' && {
        let before: String = letters[..start].iter().map(|l| l.base).collect();
        matches!(before.as_str(), "h" | "kh" | "th")
    };
    if let [u, o, ..] = &mut letters[start..end] {
        if (u.base, u.mark, o.base) != ('u', Mark::Horn, 'o') {
            return;
        }
        if more && o.mark == Mark::None {
            o.mark = Mark::Horn;
        } else if !more && after_h && u.paired && o.mark == Mark::Horn {
            u.mark = Mark::None;
        }
    }
}

/// Vị trí đặt dấu thanh trong từ (chỉ số chữ cái), nếu có vần chính.
fn tone_position(letters: &[Letter], style: ToneStyle) -> Option<usize> {
    let (start, end) = split(letters);
    if start == end {
        return None;
    }
    let nucleus = start..end;
    // 1. Ưu tiên chữ có dấu phụ â ă ê ô ơ (lấy chữ cuối: ươ → ơ, uyê → ê).
    if let Some(i) = nucleus.clone().rev().find(|&i| {
        let l = letters[i];
        matches!(
            (l.base, l.mark),
            (_, Mark::Hat) | ('a', Mark::Breve) | ('o', Mark::Horn)
        )
    }) {
        return Some(i);
    }
    // 2. Sau đó tới ư (ưa, ưu, ưi).
    if let Some(i) = nucleus
        .clone()
        .find(|&i| letters[i].base == 'u' && letters[i].mark == Mark::Horn)
    {
        return Some(i);
    }
    // 3. Có phụ âm cuối: đặt ở nguyên âm cuối (hoàn, huỳnh).
    if end < letters.len() {
        return Some(end - 1);
    }
    match end - start {
        1 => Some(start),
        2 => {
            let pair = (letters[start].base, letters[start + 1].base);
            let modern_second = matches!(pair, ('o', 'a') | ('o', 'e') | ('u', 'y'));
            if modern_second && style == ToneStyle::Modern {
                Some(start + 1)
            } else {
                Some(start)
            }
        }
        3 => Some(start + 1),
        _ => Some(end - 1),
    }
}

/// Hiển thị từ ra chuỗi Unicode dựng sẵn.
pub(crate) fn render(word: &Word, style: ToneStyle) -> String {
    let mut letters = word.letters.clone();
    settle(&mut letters);
    let tone_at = if word.tone == Tone::None {
        None
    } else {
        tone_position(&letters, style)
    };
    let mut out = String::with_capacity(letters.len() * 3);
    for (i, l) in letters.iter().enumerate() {
        let c = if is_vowel(l.base) {
            let tone = if tone_at == Some(i) {
                word.tone
            } else {
                Tone::None
            };
            vowel_char(l.base, l.mark, tone)
        } else if l.base == 'd' && l.mark == Mark::Stroke {
            'đ'
        } else {
            l.base
        };
        if l.upper {
            out.extend(c.to_uppercase());
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vowel_table_rows_have_six_single_scalar_forms() {
        for (base, mark, forms) in VOWEL_ROWS {
            assert_eq!(forms.chars().count(), 6, "{base} {mark:?}");
            for c in forms.chars() {
                assert_eq!(c.to_uppercase().count(), 1, "{c}");
            }
        }
    }

    #[test]
    fn nucleus_entries_use_only_known_vowels() {
        for (entry, _) in NUCLEI {
            for c in entry.chars() {
                let (b, m) = decompose(c);
                assert!(is_vowel(b), "{entry}");
                assert!(VOWEL_ROWS.iter().any(|(rb, rm, _)| *rb == b && *rm == m));
            }
        }
    }
}
