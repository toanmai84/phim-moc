//! Biến chuỗi phím gốc của một từ thành chữ hiển thị theo Telex / Simple Telex / VNI.
//!
//! Mỗi lần gọi đều xử lý lại từ đầu, lần lượt từng phím:
//! - Phím có thể là phím bỏ dấu (thanh, mũ, móc, trăng, đ). Nếu áp được và kết quả
//!   vẫn là âm tiết hợp lệ thì nhận; không thì phím được coi là chữ thường.
//! - Gõ lại đúng phím dấu vừa áp (ví dụ `ass`, `aaa`, `ww`) thì huỷ dấu, giữ phím đó
//!   thành chữ, và các phím còn lại của từ được giữ nguyên như đã gõ.
//! - Khi từ không còn là âm tiết tiếng Việt (bật kiểm tra chính tả), trả lại nguyên
//!   các phím đã gõ, ví dụ `text`, `windows`.

use crate::english;
use crate::quick;
use crate::real;
use crate::syllable::{self, Letter, Mark, Tone, Word};
use crate::{InputMethod, Options};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Tone(Tone),
    RemoveTone,
    /// Dấu mũ. Telex chỉ định chữ đích (a/e/o); VNI thì `None` (chữ a/e/o gần cuối nhất).
    Hat(Option<char>),
    Breve,
    /// Dấu móc kiểu VNI (o, u).
    Horn,
    /// Phím `w` của Telex: móc cho o/u, trăng cho a, hoặc tự thành "ư".
    W,
    /// Phím `[` `]` của Telex (tuỳ chọn): thành thẳng "ơ", "ư".
    Bracket(char),
    Stroke,
    Plain,
}

fn action_for(key: char, options: &Options) -> Action {
    if let Some(base) = bracket(key, options) {
        return Action::Bracket(base);
    }
    let k = key.to_ascii_lowercase();
    match options.input_method {
        InputMethod::Telex | InputMethod::SimpleTelex => match k {
            's' => Action::Tone(Tone::Acute),
            'f' => Action::Tone(Tone::Grave),
            'r' => Action::Tone(Tone::Hook),
            'x' => Action::Tone(Tone::Tilde),
            'j' => Action::Tone(Tone::Dot),
            'z' => Action::RemoveTone,
            'a' | 'e' | 'o' => Action::Hat(Some(k)),
            'w' => Action::W,
            'd' => Action::Stroke,
            _ => Action::Plain,
        },
        InputMethod::Vni => match k {
            '1' => Action::Tone(Tone::Acute),
            '2' => Action::Tone(Tone::Grave),
            '3' => Action::Tone(Tone::Hook),
            '4' => Action::Tone(Tone::Tilde),
            '5' => Action::Tone(Tone::Dot),
            '0' => Action::RemoveTone,
            '6' => Action::Hat(None),
            '7' => Action::Horn,
            '8' => Action::Breve,
            '9' => Action::Stroke,
            _ => Action::Plain,
        },
    }
}

/// Chữ gốc của phím ngoặc khi bật [`Options::bracket_vowels`]: `[` `{` là "ơ", `]` `}` là "ư".
fn bracket(key: char, options: &Options) -> Option<char> {
    if !options.bracket_vowels || options.input_method == InputMethod::Vni {
        return None;
    }
    match key {
        '[' | '{' => Some('o'),
        ']' | '}' => Some('u'),
        _ => None,
    }
}

/// Từ mở đầu bằng hai dấu ngoặc giống nhau ("[[vieejt"): dấu thứ hai huỷ chữ "ơ", nên từ thật bắt
/// đầu sau đó và vẫn được bỏ dấu ("[việt").
fn after_bracket<'a>(keys: &'a [char], options: &Options) -> Option<(char, &'a [char])> {
    match keys {
        [a, b, rest @ ..] if a == b && bracket(*a, options).is_some() => Some((*a, rest)),
        _ => None,
    }
}

/// Gõ thêm phím `key` thì từ vẫn là một từ, không phải đã hết. Dấu ngoặc chỉ thuộc từ khi nó ra được
/// "ơ", "ư" (hay huỷ chữ đó): "[việt]" thì dấu cuối vẫn là dấu câu.
pub(crate) fn continues_word(keys: &[char], key: char, options: &Options) -> bool {
    if bracket(key, options).is_none() {
        return is_word_key(key, options.input_method);
    }
    let word = after_bracket(keys, options).map_or(keys, |(_, rest)| rest);
    compose(word, options).is_ok_and(|word| {
        !matches!(
            apply(&word, action_for(key, options), key, options),
            Outcome::NotApplicable
        )
    })
}

/// Phím có phải là một phần của từ theo kiểu gõ này không.
/// Phím khác (dấu cách, dấu câu…) kết thúc từ.
pub(crate) fn is_word_key(key: char, method: InputMethod) -> bool {
    match method {
        InputMethod::Telex | InputMethod::SimpleTelex => key.is_ascii_alphabetic(),
        InputMethod::Vni => key.is_ascii_alphanumeric(),
    }
}

enum Outcome {
    Applied(Word),
    /// Huỷ dấu: chuỗi hiển thị đến hết phím hiện tại; các phím sau giữ nguyên.
    Undo(String),
    /// Huỷ cả từ: trả lại nguyên các phím đã gõ.
    Raw,
    NotApplicable,
}

pub(crate) fn transform(keys: &[char], options: &Options) -> String {
    if let Some((bracket, rest)) = after_bracket(keys, options) {
        return format!("{bracket}{}", transform_word(rest, options));
    }
    transform_word(keys, options)
}

fn transform_word(keys: &[char], options: &Options) -> String {
    match compose(keys, options) {
        Ok(word) => syllable::render(&word, options.tone_style),
        Err(shown) => shown,
    }
}

/// Từ vừa gõ xong mà phải trả lại nguyên phím thì trả về các phím đó (xem
/// [`syllable::is_unfinished`]). `composed`: kết quả của [`compose`] với chính các phím đó.
pub(crate) fn raw_if_unfinished(
    keys: &[char],
    composed: &Result<Word, String>,
    next: Option<char>,
    options: &Options,
) -> Option<String> {
    let (bracket, word) =
        after_bracket(keys, options).map_or((None, keys), |(b, rest)| (Some(b), rest));
    // Bỏ dấu ngoặc đứng đầu thì là một chữ khác.
    let own = bracket.map(|_| compose(word, options));
    let telex = options.input_method != InputMethod::Vni;
    let unfinished = options.spell_check
        && (telex && next.is_some_and(|c| english::is_name_before(word, c))
            || own.as_ref().unwrap_or(composed).as_ref().is_ok_and(|w| {
                syllable::is_unfinished(w)
                    || telex
                        && (syllable::is_camel_case(w)
                            || is_late_stroke(word, w) && !real::has_rime(w) && !is_known(w)
                            || english::is_common_word(word)
                            || is_abbreviation(word, w))
            }));
    unfinished.then(|| bracket.into_iter().chain(word.iter().copied()).collect())
}

/// Từ tiếng Anh có chữ đúp ("horror") đang hiện nguyên phím: xoá lùi thì bớt đúng một chữ, không
/// quay lại hiểu phần còn lại là huỷ dấu ("horo").
pub(crate) fn is_english(keys: &[char], options: &Options) -> bool {
    options.spell_check
        && options.input_method != InputMethod::Vni
        && english::has_double_letters(keys)
}

/// "CERN", "ISC", "WPS": viết hoa cả, có dấu thanh mà không chữ Việt nào như vậy. Chữ có "đ" thì cố ý.
fn is_abbreviation(keys: &[char], word: &Word) -> bool {
    keys.iter().all(char::is_ascii_uppercase)
        && word.tone != Tone::None
        && word.letters.iter().all(|l| l.mark != Mark::Stroke)
        && !real::is_real(word)
}

/// "died", "dyed": chữ "đ" gõ sau nguyên âm.
fn is_late_stroke(keys: &[char], word: &Word) -> bool {
    matches!(keys, ['d' | 'D', k, ..] if is_vowel_key(*k))
        && word.letters.first().is_some_and(|l| l.mark == Mark::Stroke)
}

/// Các phím là một âm tiết tiếng Việt không dấu ("anh", "theo"). "that", "it" thì không: vần đóng bằng
/// c, ch, p, t phải có dấu.
pub(crate) fn is_plain_syllable(keys: &[char], options: &Options) -> bool {
    !matches!(
        keys,
        [.., 'c' | 'p' | 't' | 'C' | 'P' | 'T'] | [.., 'c' | 'C', 'h' | 'H']
    ) && compose(keys, options).is_ok_and(|w| {
        syllable::is_valid(&w)
            && syllable::render(&w, options.tone_style)
                .chars()
                .eq(keys.iter().copied())
    })
}

/// Các phím sau vần chính (nguyên âm và phím `w`).
fn after_nucleus(keys: &[char]) -> &[char] {
    let vowel = |k: &char| is_vowel_key(*k) || matches!(k, 'w' | 'W' | '[' | ']' | '{' | '}');
    let start = keys.iter().position(vowel).unwrap_or(keys.len());
    let nucleus = keys[start..].iter().take_while(|k| vowel(k)).count();
    &keys[start + nucleus..]
}

pub(crate) fn is_tone_key(key: char) -> bool {
    matches!(key.to_ascii_lowercase(), 's' | 'f' | 'r' | 'x' | 'j')
}

/// Thứ tự phím mà người gõ tiếng Việt ít dùng: còn nguyên âm sau phím thanh hay sau phụ âm cuối ("ghana",
/// "moscow"), hoặc hai phím thanh khác nhau ("karst"). Chữ thật cũng gõ được như vậy ("chufa", "vietje").
pub(crate) fn is_oddly_ordered(keys: &[char]) -> bool {
    let rest = after_nucleus(keys);
    let nucleus = &keys[..keys.len() - rest.len()];
    // "gawa", "Paya": chữ a sau thành dấu mũ của chữ a trước.
    let apart = matches!(nucleus, [.., 'a' | 'A', 'w' | 'W' | 'y' | 'Y', 'a' | 'A']);
    apart
        || rest.iter().any(|&k| is_vowel_key(k))
        || rest.iter().filter(|&&k| is_tone_key(k)).count() > 1
}

/// Đầu của "Siri", "Miri", "Guru" (thiếu chữ cuối), tên hai âm tiết. Viết thường thì là kéo dài:
/// "chiri" → chỉi, "thifi" → thìi.
fn is_short_name(keys: &[char]) -> bool {
    matches!(keys, [first, .., a, tone]
        if first.is_ascii_uppercase()
            && !is_vowel_key(*first)
            && is_vowel_key(*a)
            && is_tone_key(*tone)
            && keys.iter().filter(|&&k| is_vowel_key(k)).count() == 1)
}

/// Nguyên âm gõ sau phụ âm cuối: "vietje".
fn has_late_vowel(keys: &[char]) -> bool {
    let consonant = |k: &char| !is_tone_key(*k) && !is_vowel_key(*k) && !matches!(k, 'w' | 'W');
    let mut rest = after_nucleus(keys).iter();
    rest.any(consonant) && rest.any(|&k| is_vowel_key(k))
}

/// Ghép được thành âm tiết đúng vần nhưng không có thật ("ghân", "mớc", "pỉa"), lại gõ theo thứ tự lạ:
/// là chữ nước ngoài (Ghana, Moscow, Pisa). Gõ theo thứ tự thường thì người dùng cố ý gõ chữ đó.
pub(crate) fn is_made_up(keys: &[char], composed: &Result<Word, String>) -> bool {
    is_oddly_ordered(keys) && composed.as_ref().is_ok_and(|word| !is_known(word))
}

/// "Các CEOs", "mấy KOCs", "ổ HDDs": chữ viết tắt thêm "s" số nhiều. Giữ Shift mà nhả hơi sớm thì "CAs" vẫn là
/// CÁ, nên chỉ nhận khi ra chữ không ai viết ("CÉO", "KÓC", "HĐs").
pub(crate) fn is_plural_code(keys: &[char], composed: &Result<Word, String>) -> bool {
    matches!(keys, [code @ .., 's'] if code.len() > 1 && code.iter().all(char::is_ascii_uppercase))
        && match composed {
            Ok(word) => !real::is_attested(word),
            Err(shown) => !shown.is_ascii(),
        }
}

/// Âm tiết có thật, hoặc âm tiết có thật kéo dài mà vẫn đúng vần: "ừu" (ừ), "đủu" (đủ).
fn is_known(word: &Word) -> bool {
    let shorter = || match word.letters.as_slice() {
        [rest @ .., a, b] if a.base.eq_ignore_ascii_case(&b.base) && b.mark == Mark::None => {
            let mut letters = rest.to_vec();
            letters.push(*a);
            Some(Word {
                letters,
                ..word.clone()
            })
        }
        _ => None,
    };
    real::is_real(word) || shorter().is_some_and(|w| real::is_real(&w))
}

/// Từ được trả lại nguyên phím chỉ vì gõ thiếu ("moot", "tiee", "naw", "duwo"): gõ thêm là thành "một",
/// "tiên", "năm", "dương".
pub(crate) fn lacks_more(keys: &[char], options: &Options) -> bool {
    options.spell_check
        && compose(keys, options).is_ok_and(|w| {
            syllable::lacks_tone(&w) || syllable::lacks_final(&w) || syllable::is_half_open(&w)
        })
}

/// Các phím này ra một từ tiếng Việt có thật.
pub(crate) fn makes_real_word(keys: &[char], options: &Options) -> bool {
    compose(keys, options).is_ok_and(|w| syllable::is_valid(&w) && real::is_real(&w))
}

/// `Err`: từ hiện nguyên chuỗi đó (đã huỷ dấu, hoặc không phải âm tiết tiếng Việt).
pub(crate) fn compose(keys: &[char], options: &Options) -> Result<Word, String> {
    let typed = compose_keys(keys, options);
    if !options.quick_consonants || typed.as_ref().is_ok_and(syllable::is_valid) {
        return typed;
    }
    // Gõ đúng chính tả luôn được ưu tiên; chỉ khi không ra âm tiết nào mới hiểu là gõ nhanh.
    quick::expand(keys, options.input_method)
        .and_then(|full| {
            let word = compose_keys(&full.keys, options).ok()?;
            quick::is_real(&word, full.tail).then_some(word)
        })
        .map_or(typed, Ok)
}

fn compose_keys(keys: &[char], options: &Options) -> Result<Word, String> {
    compose_word(keys, options).map_err(|shown| {
        let raw = options.spell_check && shown.chars().eq(keys.iter().copied());
        let code = raw.then(|| capital_code(keys, options)).flatten();
        code.unwrap_or(shown)
    })
}

fn compose_word(keys: &[char], options: &Options) -> Result<Word, String> {
    if options.spell_check {
        if let Some(special) = special_word(keys, options) {
            return special;
        }
        if is_code(keys, options) {
            return Err(keys.iter().collect());
        }
    }
    let mut word = Word::default();
    for (i, &key) in keys.iter().enumerate() {
        let action = action_for(key, options);
        match apply(&word, action, key, options) {
            Outcome::Applied(next) if acceptable(&next, options) => word = next,
            Outcome::Undo(mut shown) => {
                if options.spell_check
                    && options.input_method != InputMethod::Vni
                    && english::has_double_letters(keys)
                {
                    return Err(keys.iter().collect());
                }
                let rest = &keys[i + 1..];
                if let Some(word) = long_o(&word, key, rest, options) {
                    return Ok(word);
                }
                if let Some(shown) = stretched_vowel(&word, key, rest, options) {
                    return Err(shown);
                }
                // Huỷ dấu là gõ đúp ("ass", "dataa"). Phím dấu lặp lại ở xa ("deeper", "misuse",
                // "versus") là chữ của một từ tiếng Anh: huỷ thì mất một chữ. Cũng vậy khi còn dấu
                // khác mà từ gõ tiếp thành chuỗi không phải tiếng Việt ("userEffect").
                let doubled = i > 0 && keys[i - 1].eq_ignore_ascii_case(&key);
                let leftover = !rest.is_empty() && !shown.is_ascii();
                // Phím thanh gõ trước đó đã bị thanh này thay ("tariff", "larissa"): huỷ thì mất
                // thêm cả chữ đó. Hai phím thanh gõ liền nhau là đang sửa dấu, để như thường.
                let swallowed = i > 1
                    && shown.is_ascii()
                    && shown.len() < i
                    && !matches!(action_for(keys[i - 2], options), Action::Tone(_));
                if options.spell_check && (!doubled || leftover || swallowed) {
                    return Err(keys.iter().collect());
                }
                shown.extend(rest);
                return Err(shown);
            }
            Outcome::Raw => return Err(keys.iter().collect()),
            _ => {
                let mut next = word.clone();
                next.letters.push(Letter::from_key(key));
                if acceptable(&next, options) {
                    word = next;
                } else if let Some(untoned) = tone_comes_later(&next, &keys[i + 1..], options) {
                    word = untoned;
                } else {
                    let shown = stretched(&word, &keys[..i], &keys[i..], options);
                    return Err(shown.unwrap_or_else(|| keys.iter().collect()));
                }
            }
        }
    }
    Ok(word)
}

/// Bỏ nhầm dấu rồi mới bỏ đúng ("dduoxwcj" → được): dấu nhầm không đi được với phụ âm cuối vừa gõ,
/// nhưng phía sau còn phím thanh khác. Từ phải đã có dấu phụ, để "texts", "sorts" vẫn là tiếng Anh.
fn tone_comes_later(word: &Word, rest: &[char], options: &Options) -> Option<Word> {
    let marked = word.letters.iter().any(|l| l.mark != Mark::None);
    if !marked || word.tone == Tone::None || word.letters.first().is_some_and(|l| l.from_w) {
        return None;
    }
    rest.iter()
        .any(|&k| matches!(action_for(k, options), Action::Tone(_)))
        .then(|| Word {
            tone: Tone::None,
            ..word.clone()
        })
        .filter(|untoned| acceptable(untoned, options))
}

/// Chuỗi không phải một âm tiết mà người Việt vẫn gõ.
fn special_word(keys: &[char], options: &Options) -> Option<Result<Word, String>> {
    joined_word(keys, options)
        .map(Err)
        .or_else(|| abbreviation(keys, options))
        .or_else(|| price(keys, options).map(Err))
}

/// Chữ viết tắt toàn phụ âm có "đ": "SDDT" → SĐT, "HDDLDD" → HĐLĐ, "DDKKD" → ĐKKD, "GDDDT" → GDĐT. Gõ thêm phím
/// nữa thì huỷ: "HDDD" → HDD. Chữ chỉ có "đ" đứng đầu thì [`syllable::is_valid`] đã nhận.
fn abbreviation(keys: &[char], options: &Options) -> Option<Result<Word, String>> {
    if !keys.first().is_some_and(is_consonant_key) {
        return uoc_abbreviation(keys, options);
    }
    if !keys
        .iter()
        .all(|k| is_consonant_key(k) || is_stroke_key(*k, options))
    {
        return None;
    }
    let word = match with_strokes(keys, options)? {
        Ok(word) => word,
        Err(undone) => return Some(Err(undone)),
    };
    let is_d = |l: &Letter| l.base == 'd';
    let found = word.letters.iter().skip(1).any(is_d);
    let marked = word.letters.iter().any(|l| l.mark == Mark::Stroke);
    (found && marked).then_some(Ok(word))
}

/// Chữ viết tắt có "đ" và có cả nguyên âm, viết hoa hết: "NHDDA" → NHĐA, "HDDBA" → HĐBA, "DDATP" → ĐATP. Chỉ xét khi
/// các phím không ra chữ Việt nào. Trong từ tiếng Anh thì "DD" thường đứng sau nguyên âm.
fn capital_code(keys: &[char], options: &Options) -> Option<String> {
    let capital = |k: char| {
        k.is_ascii_uppercase() && k != 'W' || k.is_ascii_digit() && is_stroke_key(k, options)
    };
    let vowels = |two: &[char]| is_vowel_key(two[0]) && is_vowel_key(two[1]);
    if !keys.iter().all(|&k| capital(k)) || keys.windows(2).any(vowels) {
        return None;
    }
    let word = with_strokes(keys, options)?.ok()?;
    let marks = |l: &Letter| l.mark == Mark::Stroke;
    // ADD, MIDDLE; rồi DDRAM, FDDI, KDDI.
    let english = word.letters.windows(2).any(|two| {
        marks(&two[1]) && is_vowel_key(two[0].base)
            || marks(&two[0]) && matches!(two[1].base, 'r' | 'i')
    });
    let found = !english && word.letters.iter().any(marks);
    found.then(|| syllable::render(&word, options.tone_style))
}

/// Đọc từng chữ, "dd" (VNI: "d9") là "đ". Ba chữ "d" liền nhau là "dđ" nếu đó là chữ viết tắt dài ("GDDDT",
/// "QSDDD"), không thì là huỷ: `Err`. `None`: gõ thừa theo kiểu khác.
fn with_strokes(keys: &[char], options: &Options) -> Option<Result<Word, String>> {
    let is_stroke = |k: &&char| is_stroke_key(**k, options);
    let mut word = Word::default();
    let mut i = 0;
    while let Some(&key) = keys.get(i) {
        if !key.is_ascii_alphabetic() {
            return None;
        }
        let mut letter = Letter::from_key(key);
        if letter.base == 'd' {
            let strokes = keys[i + 1..].iter().take_while(is_stroke).count();
            // "HDDDs" là HDDs.
            let goes_on = |next: &char| next.is_ascii_uppercase() == key.is_ascii_uppercase();
            let long = word.letters.len() > 1 || keys.get(i + strokes + 1).is_some_and(goes_on);
            let telex = options.input_method != InputMethod::Vni;
            // GDDR6, LPDDR5: không chữ viết tắt tiếng Việt nào có "ĐR".
            let memory = telex && i > 0 && keys.get(i + strokes + 1) == Some(&'R');
            if memory && matches!(strokes, 1 | 2) {
                let shown = keys[..=i].iter().chain(&keys[i + strokes..]).collect();
                return Some(Err(shown));
            }
            // "GDDDDH", "DDDDKH": hai chữ "đ" liền nhau. Nhiều "d" hơn nữa, hay chỉ toàn "d", là giữ lì phím.
            let twice = telex && strokes == 3 && (i > 0 || long);
            if strokes == 2 && telex && i > 0 && long {
                // Chữ "d" này đứng riêng, hai chữ sau mới là "đ".
            } else if strokes > 1 && !twice {
                let shown = keys[..=i].iter().chain(&keys[i + 2..]).collect();
                let only = word.letters.iter().all(|l| l.mark == Mark::None);
                return (i > 0 && only).then_some(Err(shown));
            } else if strokes > 0 {
                letter.mark = Mark::Stroke;
                i += 1;
            }
        }
        word.letters.push(letter);
        i += 1;
    }
    Some(Ok(word))
}

fn is_stroke_key(key: char, options: &Options) -> bool {
    matches!(action_for(key, options), Action::Stroke)
}

fn is_consonant_key(key: &char) -> bool {
    key.is_ascii_alphabetic() && !is_vowel_key(*key)
}

/// "UWCLN" → ƯCLN. Chỉ khi viết hoa cả và đủ dài: "UWP", "UWB" là chữ tiếng Anh.
fn uoc_abbreviation(keys: &[char], options: &Options) -> Option<Result<Word, String>> {
    let ['U', mark, rest @ ..] = keys else {
        return None;
    };
    let horn = matches!(action_for(*mark, options), Action::W | Action::Horn);
    let capitals = rest
        .iter()
        .all(|&k| k.is_ascii_uppercase() && !is_vowel_key(k));
    (horn && capitals && rest.len() >= 3).then(|| Err(['Ư'].iter().chain(rest).collect()))
}

pub(crate) fn is_vowel_key(key: char) -> bool {
    syllable::is_vowel(key.to_ascii_lowercase())
}

/// Mã có chữ số mà ở VNI thì chữ số cũng là phím dấu: "U23", "A12", "A380", "ip15", "Dec10". Hai phím
/// thanh khác nhau gõ liền là đang sửa dấu, trừ khi không dấu nào ra chữ Việt, hoặc đó chỉ là một
/// nguyên âm viết hoa.
fn is_code(keys: &[char], options: &Options) -> bool {
    if options.input_method != InputMethod::Vni {
        return false;
    }
    let start = keys.iter().position(char::is_ascii_digit);
    let (letters, digits) = keys.split_at(start.unwrap_or(keys.len()));
    let [first @ '1'..='5', second, ..] = digits else {
        return false;
    };
    if first == second || !digits.iter().all(char::is_ascii_digit) {
        return false;
    }
    // "Xe i10": gõ dấu cho chữ "i" đứng một mình rồi lại bỏ dấu thì không ai làm.
    if matches!((letters, digits), (['i'], ['1'..='3', '0'])) {
        return true;
    }
    if let [letter] = letters {
        return letter.is_ascii_uppercase() && is_vowel_key(*letter);
    }
    let tone = |key: &char| match action_for(*key, options) {
        Action::Tone(tone) => Some(tone),
        _ => None,
    };
    // Còn phím mũ, móc phía sau thì từ chưa gõ xong ("duong127").
    digits.iter().all(|d| matches!(d, '0'..='5'))
        && ![first, second]
            .into_iter()
            .filter_map(tone)
            .any(|tone| real::is_real_with_marks(letters, tone))
}

/// "A4", "E5", "O3" ở VNI: một nguyên âm mang thanh này không thành chữ Việt nào.
pub(crate) fn is_sheet_size(keys: &[char], options: &Options) -> bool {
    options.input_method == InputMethod::Vni
        && matches!(
            keys,
            [
                'A' | 'a' | 'E' | 'e' | 'I' | 'i' | 'O' | 'o' | 'U' | 'u',
                '4'
            ] | ['E' | 'e' | 'O' | 'o', '3']
                | ['E', '1' | '5']
        )
}

/// "Khí CO2", "lớp A2", "chip I5": ở VNI thì ra "CÒ", "À", "Ị". Đứng ngay sau một từ viết thường mới chắc,
/// vì ở đó không ai viết hoa chữ Việt này; "Á", "Ả", "Ý" thì có ("châu Á", "tiếng Ả Rập", "nước Ý").
pub(crate) fn is_label(keys: &[char], options: &Options) -> bool {
    options.input_method == InputMethod::Vni
        && matches!(
            keys,
            ['C' | 'N' | 'S', 'O', '2'] | ['E' | 'I' | 'O' | 'U', '1'..='5'] | ['A', '2' | '5']
        )
}

/// "i3", "i5" sau "core", "chip"…: tên bộ xử lý, dù viết hoa hay viết thường.
pub(crate) fn is_processor(keys: &[char], options: &Options) -> bool {
    options.input_method == InputMethod::Vni && matches!(keys, ['I' | 'i', '3' | '5'])
}

/// "Giấy A3", "bằng lái A1", "lớp A1", "khối A1" ở VNI. "Á", "Ả" cũng viết hoa giữa câu ("châu Á", "tiếng Ả Rập") nên chỉ
/// nhận sau những từ mà chữ Việt ấy không bao giờ đứng sau. Khổ giấy, hạng bằng lái thì viết thường cũng vậy.
pub(crate) fn is_room_or_size(keys: &[char], before: &str, options: &Options) -> bool {
    let (upper, third) = match keys {
        ['A', '1'] => (true, false),
        ['A', '3'] => (true, true),
        ['a', '1'] => (false, false),
        ['a', '3'] => (false, true),
        _ => return false,
    };
    options.input_method == InputMethod::Vni
        && match before {
            "giấy" | "khổ" | "lái" => true,
            "lớp" | "hạng" | "phòng" | "toà" | "tầng" | "dãy" | "lô" | "cỡ" | "độ" | "cổng" => {
                upper
            }
            // "Khối Ả Rập", "nhóm Ả Rập".
            "khối" | "nhóm" | "bậc" => upper && !third,
            _ => false,
        }
}

/// Số tiền kiểu VNI: "000d9" → 000đ (chữ số ở VNI cũng thuộc từ). Gõ thêm "9" thì huỷ.
fn price(keys: &[char], options: &Options) -> Option<String> {
    if options.input_method != InputMethod::Vni {
        return None;
    }
    let digits = keys.iter().take_while(|k| k.is_ascii_digit()).count();
    let (number, unit) = keys.split_at(digits);
    let unit = match unit {
        ['d', '9'] => "đ",
        ['D', '9'] => "Đ",
        ['d', '9', '9'] => "d9",
        _ => return None,
    };
    (digits > 0).then(|| number.iter().collect::<String>() + unit)
}

/// Từ mượn, tên riêng, chữ viết tắt quen viết liền mà luật âm tiết không nhận. Gạch nối chỉ để biết dấu
/// thanh gõ ở đâu ("ki-lô-mét": `kiloomets` hay `kiloomest`), không hiện ra. Xếp theo phím đầu tiên.
const JOINED: &[(char, &[&str])] = &[
    (
        'a',
        &[
            "a-lô",
            "a-mi-ăng",
            "a-mi-đan",
            "a-míp",
            "a-mô-ni-ắc",
            "an-giê-ri",
            "an-pơ",
            "an-tôn",
            "a-nôt",
            "an-đê-hít",
            "a-rập",
            "a-ti-sô",
            "a-xê-ti-len",
            "a-xít",
            "ác-gông",
            "ăng-ghen",
            "ăng-ten",
            "ả-rập",
            "ắc-quy",
        ],
    ),
    (
        'b',
        &[
            "ba-lê",
            "ba-lô",
            "ban-công",
            "ba-zơ",
            "blốc",
            "brôm",
            "bu-lông",
            "bu-đa-pét",
            "bê-ta",
            "bê-tông",
            "bô-li-vi-a",
            "bô-xít",
            "búk",
        ],
    ),
    (
        'c',
        &[
            "cac-bô-nic",
            "ca-na-đa",
            "ca-nô",
            "ca-ri-bê",
            "ca-rô",
            "ca-ta-lô",
            "ca-tôt",
            "cen-ti-mét",
            "chi-lê",
            "crôm",
            "cua-rơ",
            "các-bon",
            "cát-xét",
            "cát-xê",
            "cô-ban",
            "cô-ca-in",
            "cô-lôm-bi-a",
            "công-te-nơ",
            "công-tơ",
            "công-tắc",
            "căng-tin",
            "cđdc",
            "cơ-lê",
        ],
    ),
    (
        'd',
        &[
            "đa-minh",
            "đi-ê-zen",
            "đi-ô-xin",
            "đi-ô-xít",
            "đi-ốt",
            "đác-uyn",
            "đê-xi-mét",
            "đô-la",
            "đô-mi-nô",
            "đề-xi-lít",
            "đề-xi-mét",
        ],
    ),
    (
        'e',
        &[
            "e-líp",
            "ê-ban",
            "ê-cu",
            "ê-ke",
            "ê-kip",
            "ê-kíp",
            "ê-lec-tron",
            "ê-líp",
            "ê-tan",
            "ê-ti-len",
            "ê-đê",
        ],
    ),
    ('f', &["fruc-tô-zơ"]),
    (
        'g',
        &[
            "ga-lông",
            "ga-rô",
            "ga-tô",
            "ghi-đông",
            "gia-cô-bê",
            "gi-lê",
            "giê-su",
            "giơ-ne-vơ",
            "glu-co-zơ",
            "glu-cô-zơ",
            "gluy-cô-zơ",
            "glô-côm",
            "grê-gô-ri-ô",
        ],
    ),
    (
        'h',
        &[
            "hi-đrô",
            "hoóc-môn",
            "hy-đrô",
            "héc-ta",
            "héc-tô-mét",
            "hê-li",
            "hê-rô-in",
        ],
    ),
    ('i', &["in-đô-nê-xi-a", "i-rắc", "iôn", "i-ốt"]),
    (
        'k',
        &[
            "ka-ra-tê",
            "ka-ra-ô-kê",
            "khơ-me",
            "ki-lo-mét",
            "ki-lô",
            "ki-lô-gam",
            "ki-lô-mét",
            "ki-tô",
            "ki-ốt",
        ],
    ),
    (
        'l',
        &[
            "li-băng",
            "li-pít",
            "lê-nin",
            "lê-ô",
            "lô-ga",
            "lô-ga-rit",
            "lô-ga-rít",
            "lô-gic",
            "lô-gíc",
            "lô-gô",
            "lô-tô",
        ],
    ),
    (
        'm',
        &[
            "ma-giê",
            "ma-rốc",
            "mat-xcơ-va",
            "men-đen",
            "mi-crô",
            "mi-crô-mét",
            "mi-li-lít",
            "mi-li-mét",
            "mlô",
            "mnông",
            "mác-ma",
            "mát-xa",
            "mát-xcơ-va",
            "mê-ga",
            "mê-hi-cô",
            "mê-kông",
            "mê-tan",
            "mê-trô",
            "mô-men",
            "mô-ni-ca",
            "mô-típ",
            "mô-tô",
            "mô-tơ",
            "mô-đem",
            "mô-đun",
            "mđrắk",
        ],
    ),
    (
        'n',
        &[
            "na-no-mét",
            "na-nô",
            "na-nô-mét",
            "ni-lông",
            "ni-tơ",
            "niu-tơn",
            "nsưt",
            "ny-lông",
            "nê-on",
            "nê-pan",
            "nê-ông",
            "nô-en",
            "nơ-ron",
            "nơ-tron",
        ],
    ),
    (
        'o',
        &[
            "ô-kê",
            "ô-liu",
            "ô-pê-ra",
            "ô-sin",
            "ô-tô",
            "ô-van",
            "ô-xi",
            "ô-xit",
            "ô-xy",
            "ô-xít",
            "ô-zôn",
        ],
    ),
    (
        'p',
        &[
            "pa-nô",
            "pa-tê",
            "phan-xi-cô",
            "phao-lô",
            "phi-líp-pin",
            "phê-nol",
            "phê-rô",
            "phô-mai",
            "phô-tô",
            "phô-tô-co-py",
            "phốt-phat",
            "phốt-pho",
            "phốt-phát",
            "pi-ô",
            "prô-pan",
            "prô-ton",
            "prô-tê-in",
            "pê-ru",
            "pê-đê",
            "pít-tông",
            "pắk",
        ],
    ),
    (
        'r',
        &[
            "ra-đa",
            "ra-đi-ô",
            "rô-bốt",
            "rô-ma",
            "rô-ti",
            "rơ-le",
            "rơ-moóc",
        ],
    ),
    (
        's',
        &[
            "sac-ca-rô-zơ",
            "sa-kê",
            "sdđ",
            "si-rô",
            "stê-pha-nô",
            "sâm-banh",
            "sê-ri",
            "sô-cô-la",
            "sô-đa",
            "sơ-mi",
        ],
    ),
    (
        't',
        &[
            "ta-rô",
            "ten-nít",
            "tuốc-nơ-vít",
            "tê-rê-sa",
            "tô-ky-ô",
            "tô-ma",
            "tông-đơ",
            "tô-pô",
            "tắc-xi",
        ],
    ),
    (
        'v',
        &[
            "vec-tơ",
            "vi-rút",
            "vi-đê-ô",
            "vpđd",
            "vác-xin",
            "véc-tơ",
            "vê-nê-xu-ê-la",
            "vô-lê",
            "vô-lăng",
            "vôn-fam",
            "vắc-xin",
            "vốt-ca",
        ],
    ),
    (
        'x',
        &[
            "xa-lông",
            "xen-lu-lô-zơ",
            "xen-ti-mét",
            "xen-xi-út",
            "xi-măng",
            "xi-nê",
            "xi-rô",
            "xà-bông",
            "xà-phòng",
            "xê-mi-na",
            "xê-ri",
            "xê-út",
            "xích-lô",
            "xô-viết",
            "xăng-đan",
        ],
    ),
];

fn joined_word(keys: &[char], options: &Options) -> Option<String> {
    if keys.len() < 4 {
        return None;
    }
    let method = options.input_method;
    let first = keys[0].to_ascii_lowercase();
    let (_, words) = JOINED.iter().find(|(letter, _)| *letter == first)?;
    let word = words
        .iter()
        .find(|word| is_spelled(word, keys, method, false) || is_spelled(word, keys, method, true))?
        .replace('-', "");
    let mut upper = keys.iter().map(char::is_ascii_uppercase);
    let first = upper.next()?;
    let all = first && keys.iter().all(|k| !k.is_ascii_lowercase());
    let mut letters = word.chars();
    Some(if all {
        word.to_uppercase()
    } else if first {
        let head = letters.next().into_iter().flat_map(char::to_uppercase);
        head.chain(letters).collect()
    } else {
        word
    })
}

/// `keys` là các phím gõ ra `word`, không kể hoa thường: dấu phụ ngay sau chữ của nó, dấu thanh ngay sau
/// vần hoặc (`tone_last`) ở cuối mỗi âm tiết. Chạy ở mỗi phím nên dừng ngay ở chữ đầu tiên khác.
fn is_spelled(word: &str, keys: &[char], method: InputMethod, tone_last: bool) -> bool {
    let mut keys = keys.iter();
    let mut next_is = |wanted: char| keys.next().is_some_and(|k| k.eq_ignore_ascii_case(&wanted));
    let mut tone = Tone::None;
    let mut letters = word.chars().peekable();
    while let Some(c) = letters.next() {
        if c != '-' {
            let (base, mark, t) = syllable::take_apart(c);
            if !next_is(base) || !mark_key(base, mark, method).is_none_or(&mut next_is) {
                return false;
            }
            if t != Tone::None {
                tone = t;
            }
        }
        let next = letters.peek().map(|&n| syllable::take_apart(n).0);
        let ends = matches!(next, None | Some('-'));
        if tone != Tone::None && (ends || !tone_last && !next.is_some_and(syllable::is_vowel)) {
            if !tone_key(tone, method).is_none_or(&mut next_is) {
                return false;
            }
            tone = Tone::None;
        }
    }
    keys.next().is_none()
}

/// Phím bỏ dấu phụ này ngay sau chữ `base` (chữ thường).
fn mark_key(base: char, mark: Mark, method: InputMethod) -> Option<char> {
    let vni = method == InputMethod::Vni;
    Some(match (mark, vni) {
        (Mark::None, _) => return None,
        (Mark::Hat, true) => '6',
        (Mark::Horn, true) => '7',
        (Mark::Breve, true) => '8',
        (Mark::Stroke, true) => '9',
        (Mark::Hat | Mark::Stroke, false) => base.to_ascii_lowercase(),
        (Mark::Horn | Mark::Breve, false) => 'w',
    })
}

fn tone_key(tone: Tone, method: InputMethod) -> Option<char> {
    let vni = method == InputMethod::Vni;
    Some(match (tone, vni) {
        (Tone::None, _) => return None,
        (Tone::Acute, false) => 's',
        (Tone::Grave, false) => 'f',
        (Tone::Hook, false) => 'r',
        (Tone::Tilde, false) => 'x',
        (Tone::Dot, false) => 'j',
        (Tone::Acute, true) => '1',
        (Tone::Grave, true) => '2',
        (Tone::Hook, true) => '3',
        (Tone::Tilde, true) => '4',
        (Tone::Dot, true) => '5',
    })
}

/// Kéo dài chữ cuối, kiểu trò chuyện: "ddejppp" → đẹppp, "trowfiii" → trờiii. `rest` phải toàn là
/// chữ cuối đó; còn chữ khác thì không phải tiếng Việt. Dấu thanh có thể gõ sau cùng: "vaoooof" →
/// vàoooo, khi chữ đó có ít nhất ba lần. `keys` là các phím của `word`.
fn stretched(word: &Word, keys: &[char], rest: &[char], options: &Options) -> Option<String> {
    let last = *word.letters.last()?;
    // Chỉ thừa một chữ mà dấu gõ rất muộn ("Vietjet") hay âm tiết không có thật ("Nauru"): tên nước ngoài.
    // Tên thì không có chữ số, nên kiểu VNI không cần xét thứ tự phím.
    let foreign =
        options.input_method != InputMethod::Vni && (is_short_name(keys) || has_late_vowel(keys));
    // "mìngg": phụ âm cuối gõ đúp thì không phải tên, dù "mìng" là chữ tự chế.
    let open = is_vowel_key(last.base);
    if rest.len() == 1 && (foreign || open && !is_known(word)) {
        return None;
    }
    let (word, rest) = match rest.split_last() {
        Some((&key, run)) if run.len() >= 2 && word.tone == Tone::None => {
            match action_for(key, options) {
                Action::Tone(tone) if !key.eq_ignore_ascii_case(&last.base) => {
                    let toned = Word {
                        tone,
                        ..word.clone()
                    };
                    (Some(toned).filter(syllable::is_valid)?, run)
                }
                _ => (word.clone(), rest),
            }
        }
        _ => (word.clone(), rest),
    };
    let same = last.mark == Mark::None && rest.iter().all(|k| k.eq_ignore_ascii_case(&last.base));
    let marked = word.tone != Tone::None || word.letters.iter().any(|l| l.mark != Mark::None);
    // "Wii": "ư" từ phím `w` đứng đầu từ thường là tiếng Anh.
    if !same || !marked || word.letters.first().is_some_and(|l| l.from_w) {
        return None;
    }
    let mut shown = syllable::render(&word, options.tone_style);
    shown.extend(rest);
    Some(shown)
}

/// Kéo dài chữ a, e, o, cũng là phím dấu mũ của Telex: "quasaaaa" → quáaaa, "ddeeee" → đeee. `word` là
/// từ ngay trước khi phím thứ ba huỷ dấu mũ. Dấu thanh có thể gõ sau cùng khi đã gõ chữ đó ít nhất
/// bốn lần: "quaaaas" → quáaa.
fn stretched_vowel(word: &Word, key: char, rest: &[char], options: &Options) -> Option<String> {
    if !is_vowel_key(key) {
        return None;
    }
    let mut word = word.clone();
    let last = word.letters.last_mut()?;
    if last.mark != Mark::Hat || !key.eq_ignore_ascii_case(&last.base) {
        return None;
    }
    last.mark = Mark::None;
    let mut run = rest;
    if let (Some((&end, head)), Tone::None) = (rest.split_last(), word.tone)
        && let (Action::Tone(tone), false) = (action_for(end, options), head.is_empty())
    {
        word.tone = tone;
        run = head;
    }
    let same = !run.is_empty() && run.iter().all(|k| k.eq_ignore_ascii_case(&key));
    let marked = word.tone != Tone::None || word.letters.iter().any(|l| l.mark != Mark::None);
    if !same || !marked || !syllable::is_valid(&word) || syllable::is_unfinished(&word) {
        return None;
    }
    let mut shown = syllable::render(&word, options.tone_style);
    shown.push(key);
    shown.extend(run);
    Some(shown)
}

/// Vần "oong", "ooc" có dấu thanh của Telex: "ddooongf" → đoòng, "mooocs" → moóc. `word` là từ
/// ngay trước khi phím `o` thứ ba huỷ dấu mũ. Chỉ nhận đúng hai vần này kèm một phím thanh, để
/// huỷ dấu khi gõ tiếng Anh ("mooons" → moons) vẫn như cũ.
fn long_o(word: &Word, key: char, rest: &[char], options: &Options) -> Option<Word> {
    if options.input_method == InputMethod::Vni || !key.eq_ignore_ascii_case(&'o') {
        return None;
    }
    let mut next = word.clone();
    let last = next.letters.last_mut()?;
    if (last.base, last.mark, next.tone) != ('o', Mark::Hat, Tone::None) {
        return None;
    }
    last.mark = Mark::None;
    next.letters.push(Letter::from_key(key));
    let mut fin = String::new();
    for &k in rest {
        match action_for(k, options) {
            Action::Tone(tone) if next.tone == Tone::None => next.tone = tone,
            _ => {
                next.letters.push(Letter::from_key(k));
                fin.push(k.to_ascii_lowercase());
            }
        }
    }
    let whole = next.tone != Tone::None && matches!(fin.as_str(), "ng" | "c");
    (whole && acceptable(&next, options)).then_some(next)
}

/// Chuỗi phím cho ra `target`, là từ của `keys` đã bỏ chữ cuối. Ưu tiên giữ các phím đã gõ
/// (bỏ một phím), không được thì viết lại từ đầu. Dấu thanh có thể đổi chỗ khi vần ngắn đi.
pub(crate) fn keys_for(keys: &[char], target: &str, options: &Options) -> Vec<char> {
    if let (Some((bracket, rest)), Some(target)) = (
        after_bracket(keys, options),
        target.strip_prefix(['[', ']', '{', '}']),
    ) {
        let word = keys_for(rest, target, options);
        return [bracket, bracket].into_iter().chain(word).collect();
    }
    let mut candidates: Vec<Vec<char>> = (0..keys.len())
        .rev()
        .map(|skip| {
            let kept = keys.iter().enumerate().filter(|&(i, _)| i != skip);
            kept.map(|(_, &k)| k).collect()
        })
        .collect();
    candidates.push(spell_out(target, options.input_method, false, false));
    if options.input_method == InputMethod::Telex {
        // Sau "q" chỉ phím "w" đứng riêng mới ra "ư" ("quw" thì "u" thuộc phụ âm "qu").
        candidates.push(spell_out(target, options.input_method, true, false));
        // "ư" gõ bằng "w" thì viết lại cũng bằng "w": trả lại nguyên phím ("worr", xoá lùi, "ld")
        // không được có chữ "u" chưa ai gõ.
        let first = keys
            .iter()
            .find(|k| matches!(k.to_ascii_lowercase(), 'u' | 'w'));
        if first.is_some_and(|k| k.eq_ignore_ascii_case(&'w')) {
            let last = candidates.len() - 1;
            candidates.swap(last - 1, last);
        }
    }
    // Hai vần liền nhau (tắt kiểm tra chính tả): thanh nằm ở vần đầu ("ảbee" là "arbee").
    candidates.push(spell_out(target, options.input_method, false, true));
    // Chữ không dấu thì phím cũng chính là chữ. (Chữ có dấu không phải phím: engine hiện lại
    // nguyên phím lạ nên trông như khớp, nhưng gõ tiếp sẽ sai.)
    if target.is_ascii() {
        candidates.push(target.chars().collect());
    }
    // Khớp hẳn thì dừng ngay; không có thì lấy cách đầu tiên chỉ khác chỗ đặt dấu thanh.
    let folded = syllable::fold_tone(target);
    let mut best = None;
    for (i, candidate) in candidates.iter().enumerate() {
        let shown = transform(candidate, options);
        if shown == target {
            best = Some(i);
            break;
        }
        if best.is_none() && syllable::fold_tone(&shown) == folded {
            best = Some(i);
        }
    }
    match best {
        Some(i) => candidates.swap_remove(i),
        // Không có chuỗi phím nào ("boón"): giữ nguyên chữ, hơn là mất dấu hay mất nhiều chữ.
        None => target.chars().collect(),
    }
}

/// Phím để gõ một chữ có dấu: dấu phụ ngay sau chữ cái, dấu thanh ngay sau vần.
/// `lone_w`: viết "ư" bằng một phím `w` của Telex thay cho `uw`. `tone_first`: dấu thanh ngay sau
/// chữ mang dấu, không chờ hết vần.
fn spell_out(text: &str, method: InputMethod, lone_w: bool, tone_first: bool) -> Vec<char> {
    let mut keys = Vec::new();
    let mut tone = Tone::None;
    let mut tone_at = 0;
    for c in text.chars() {
        let (base, mark, t) = syllable::take_apart(c);
        let is_lone_w = lone_w && mark == Mark::Horn && base.eq_ignore_ascii_case(&'u');
        keys.push(match (is_lone_w, base) {
            (true, 'U') => 'W',
            (true, _) => 'w',
            _ => base,
        });
        if !is_lone_w {
            keys.extend(mark_key(base, mark, method));
        }
        let settled = tone_first && tone != Tone::None;
        if t != Tone::None {
            tone = t;
        }
        if !settled && syllable::is_vowel(base.to_ascii_lowercase()) {
            tone_at = keys.len();
        }
    }
    if let Some(key) = tone_key(tone, method) {
        keys.insert(tone_at, key);
    }
    keys
}

fn acceptable(word: &Word, options: &Options) -> bool {
    !options.spell_check || syllable::is_valid(word)
}

fn apply(word: &Word, action: Action, key: char, options: &Options) -> Outcome {
    let (start, end) = syllable::split(&word.letters);
    let letters = &word.letters;
    match action {
        Action::Plain => Outcome::NotApplicable,
        Action::Tone(tone) => {
            if start == end || (!options.free_marking && end < letters.len()) {
                return Outcome::NotApplicable;
            }
            if word.tone == tone {
                let mut undone = word.clone();
                undone.tone = Tone::None;
                return undo(&undone, key, options);
            }
            let mut next = word.clone();
            next.tone = tone;
            Outcome::Applied(next)
        }
        Action::RemoveTone => {
            if word.tone == Tone::None {
                return Outcome::NotApplicable;
            }
            let mut next = word.clone();
            next.tone = Tone::None;
            Outcome::Applied(next)
        }
        Action::Hat(target) => {
            let found = (start..end).rev().find(|&i| match target {
                Some(t) => letters[i].base == t,
                None => matches!(letters[i].base, 'a' | 'e' | 'o'),
            });
            match found {
                // Đổi "ươ" thành "uô" ("vượt" → "vuột"): tiếng Việt không có vần "ưô".
                Some(i) if i > start && is_horned_pair(&letters[i - 1], &letters[i]) => {
                    let mut next = word.clone();
                    next.letters[i - 1].mark = Mark::None;
                    next.letters[i - 1].paired = false;
                    next.letters[i].mark = Mark::Hat;
                    Outcome::Applied(next)
                }
                Some(i) => toggle(word, &[(i, Mark::Hat)], key, options),
                None => Outcome::NotApplicable,
            }
        }
        Action::Breve => match (start..end).rev().find(|&i| letters[i].base == 'a') {
            Some(i) => toggle(word, &[(i, Mark::Breve)], key, options),
            None => Outcome::NotApplicable,
        },
        Action::Horn => {
            let targets = horn_targets(letters, start, end, false);
            if targets.is_empty() {
                Outcome::NotApplicable
            } else {
                toggle(word, &targets, key, options)
            }
        }
        Action::W => {
            let targets = horn_targets(letters, start, end, true);
            if !targets.is_empty() {
                return toggle(word, &targets, key, options);
            }
            if options.input_method != InputMethod::Telex {
                return Outcome::NotApplicable;
            }
            // Telex: `w` đứng riêng thành "ư".
            let mut next = word.clone();
            next.letters.push(Letter {
                base: 'u',
                upper: key.is_ascii_uppercase(),
                mark: Mark::Horn,
                from_w: true,
                paired: false,
                from_bracket: false,
            });
            Outcome::Applied(next)
        }
        Action::Bracket(base) => {
            let upper = matches!(key, '{' | '}');
            let mut next = word.clone();
            // "[[" → "[". Đã bỏ dấu thanh ("[s[") thì không còn là gõ đúp.
            let same = |l: &Letter| l.from_bracket && l.base == base && l.upper == upper;
            if word.tone == Tone::None && letters.last().is_some_and(same) {
                next.letters.pop();
                return undo(&next, key, options);
            }
            next.letters.push(Letter {
                mark: Mark::Horn,
                from_bracket: true,
                ..Letter::from_key(if upper {
                    base.to_ascii_uppercase()
                } else {
                    base
                })
            });
            // Kể cả khi tắt kiểm tra chính tả: không thì "a[0]" ra "aơ0".
            if syllable::is_valid(&next) {
                Outcome::Applied(next)
            } else {
                Outcome::NotApplicable
            }
        }
        Action::Stroke => match letters.first() {
            Some(l) if l.base == 'd' => toggle(word, &[(0, Mark::Stroke)], key, options),
            _ => Outcome::NotApplicable,
        },
    }
}

/// Chữ nhận dấu móc (và dấu trăng nếu `with_breve`) trong vần `start..end`.
fn horn_targets(
    letters: &[Letter],
    start: usize,
    end: usize,
    with_breve: bool,
) -> Vec<(usize, Mark)> {
    let nucleus = start..end;
    // "uo" → "ươ" (cả hai chữ).
    if let Some(i) = nucleus
        .clone()
        .find(|&i| i + 1 < end && letters[i].base == 'u' && letters[i + 1].base == 'o')
    {
        return vec![(i, Mark::Horn), (i + 1, Mark::Horn)];
    }
    // "ua" → "ưa" (khi u không thuộc "qu", vì "qu" đã nằm ngoài vần).
    // "uu" → "ưu": lưu, cứu, hữu.
    let second = |c| c == 'u' || (with_breve && c == 'a');
    if let Some(i) = nucleus
        .clone()
        .find(|&i| i + 1 < end && letters[i].base == 'u' && second(letters[i + 1].base))
    {
        return vec![(i, Mark::Horn)];
    }
    nucleus
        .rev()
        .find_map(|i| match letters[i].base {
            'u' | 'o' => Some((i, Mark::Horn)),
            'a' if with_breve => Some((i, Mark::Breve)),
            _ => None,
        })
        .into_iter()
        .collect()
}

/// Hai chữ là "ươ", mà "ư" không phải từ phím `w` hay `]` đứng riêng.
fn is_horned_pair(u: &Letter, o: &Letter) -> bool {
    (u.base, u.mark, o.base, o.mark) == ('u', Mark::Horn, 'o', Mark::Horn)
        && !u.from_w
        && !u.from_bracket
}

/// Gắn dấu phụ cho các chữ đích; nếu tất cả đã có đúng dấu đó thì huỷ.
fn toggle(word: &Word, targets: &[(usize, Mark)], key: char, options: &Options) -> Outcome {
    let all_set = targets
        .iter()
        .all(|&(i, mark)| word.letters.get(i).is_some_and(|l| l.mark == mark));
    let mut next = word.clone();
    if all_set {
        if let [(i, _)] = targets
            && next.letters.get(*i).is_some_and(|l| l.from_w)
        {
            // "ww" → "w": phím vừa gõ thế chỗ chữ "ư". Đã gõ gì sau "ư" thì bỏ chữ đó đi
            // là mất phím.
            if *i + 1 < next.letters.len() || next.tone != Tone::None {
                return Outcome::Raw;
            }
            next.letters.remove(*i);
            return undo(&next, key, options);
        }
        for &(i, _) in targets {
            if let Some(l) = next.letters.get_mut(i) {
                l.mark = Mark::None;
            }
        }
        return undo(&next, key, options);
    }
    for &(i, mark) in targets {
        if let Some(l) = next.letters.get_mut(i) {
            l.paired = targets.len() == 2 && l.base == 'u' && l.mark == Mark::None;
            l.from_w &= l.mark == mark;
            l.mark = mark;
        }
    }
    Outcome::Applied(next)
}

fn undo(word: &Word, key: char, options: &Options) -> Outcome {
    let mut shown = syllable::render(word, options.tone_style);
    shown.push(key);
    Outcome::Undo(shown)
}

/// Từng luật nêu ở đầu tệp, viết tay kết quả. `golden.rs` thử mọi âm tiết, nhưng nó so với chính hàm dựng
/// chữ, nên không thay được các ví dụ này.
#[cfg(test)]
mod tests {
    use super::transform;
    use crate::{InputMethod, Options, ToneStyle};

    fn check(options: &Options, cases: &[(&str, &str)]) {
        for &(keys, expected) in cases {
            let typed: Vec<char> = keys.chars().collect();
            assert_eq!(
                transform(&typed, options),
                expected,
                "{:?}: {keys}",
                options.input_method
            );
        }
    }

    fn with(input_method: InputMethod) -> Options {
        Options {
            input_method,
            ..Options::default()
        }
    }

    #[test]
    fn telex_keys_put_their_marks() {
        let cases = [
            ("as", "á"),
            ("af", "à"),
            ("ar", "ả"),
            ("ax", "ã"),
            ("aj", "ạ"),
            ("asz", "a"),
            ("asf", "à"),
            ("aa", "â"),
            ("ee", "ê"),
            ("oo", "ô"),
            ("aw", "ă"),
            ("ow", "ơ"),
            ("uw", "ư"),
            ("dd", "đ"),
            ("DDI", "ĐI"),
            ("luwu", "lưu"),
            ("muaw", "mưa"),
            ("quaw", "quă"),
            ("nguowif", "người"),
            ("vuowtj", "vượt"),
            ("vuowtoj", "vuột"),
        ];
        check(&with(InputMethod::Telex), &cases);
        check(&with(InputMethod::SimpleTelex), &cases);
    }

    #[test]
    fn only_a_lone_w_tells_the_two_telexes_apart() {
        check(
            &with(InputMethod::Telex),
            &[("w", "ư"), ("ww", "w"), ("tw", "tư"), ("nhwng", "nhưng")],
        );
        check(
            &with(InputMethod::SimpleTelex),
            &[("w", "w"), ("ww", "ww"), ("tw", "tw"), ("nhuwng", "nhưng")],
        );
    }

    #[test]
    fn vni_keys_put_their_marks() {
        check(
            &with(InputMethod::Vni),
            &[
                ("a1", "á"),
                ("a2", "à"),
                ("a3", "ả"),
                ("a4", "ã"),
                ("a5", "ạ"),
                ("a10", "a"),
                ("a6", "â"),
                ("a8", "ă"),
                ("o7", "ơ"),
                ("d9i", "đi"),
                ("nguo7i2", "người"),
                ("as", "as"),
            ],
        );
    }

    #[test]
    fn the_same_key_again_takes_the_mark_back() {
        let telex = [
            ("ass", "as"),
            ("aaa", "aa"),
            ("aww", "aw"),
            ("ddd", "dd"),
            ("dataa", "data"),
        ];
        check(&with(InputMethod::Telex), &telex);
        check(&with(InputMethod::SimpleTelex), &telex);
        check(
            &with(InputMethod::Vni),
            &[("a11", "a1"), ("a66", "a6"), ("d99", "d9")],
        );
    }

    #[test]
    fn what_is_not_a_syllable_stays_as_typed() {
        let cases = [
            ("text", "text"),
            ("windows", "windows"),
            ("deeper", "deeper"),
        ];
        check(&with(InputMethod::Telex), &cases);
        check(&with(InputMethod::SimpleTelex), &cases);
    }

    #[test]
    fn capital_abbreviations_keep_their_stroke() {
        check(
            &with(InputMethod::Telex),
            &[
                ("SDDT", "SĐT"),
                ("HDDLDD", "HĐLĐ"),
                ("HDDD", "HDD"),
                ("HDDDs", "HDDs"),
                ("UWCLN", "ƯCLN"),
                // Có thêm một chữ "D" thường.
                ("DDKKD", "ĐKKD"),
                ("DDTXD", "ĐTXD"),
                ("ddkkd", "đkkd"),
                ("GDDDT", "GDĐT"),
                ("DDTDDD", "ĐTDĐ"),
                ("GCNQSDDD", "GCNQSDĐ"),
                ("GDDDDH", "GĐĐH"),
                ("SDDD", "SDĐ"),
                ("HDDDD", "HĐĐ"),
                ("DDDDKH", "ĐĐKH"),
                // Giữ lì phím "d" thì không ra một dãy "đ".
                ("dddd", "ddd"),
                ("ddddd", "dddd"),
                ("dddddd", "ddddd"),
                ("DDDDDDDD", "DDDDDDD"),
                ("HDDDDDD", "HDDDDD"),
                ("VPDDD", "VPĐD"),
                ("DVD", "DVD"),
                ("GDDR", "GDDR"),
                ("GDDDR", "GDDR"),
                ("LPDDR5", "LPDDR5"),
                // Có nguyên âm thì chỉ nhận khi viết hoa hết.
                ("DDATP", "ĐATP"),
                ("HDDBA", "HĐBA"),
                ("NHDDA", "NHĐA"),
                ("NLDDO", "NLĐO"),
                ("hddba", "hddba"),
                ("HddBA", "HddBA"),
                ("ADD", "ADD"),
                ("MIDDLE", "MIDDLE"),
                ("WEDDING", "WEDDING"),
                ("DDRAM", "DDRAM"),
                ("KDDI", "KDDI"),
            ],
        );
    }

    #[test]
    fn vni_abbreviations_keep_their_stroke() {
        check(
            &with(InputMethod::Vni),
            &[
                ("GDD9T", "GDĐT"),
                ("D9KKD", "ĐKKD"),
                ("HD9BA", "HĐBA"),
                ("D9ATP", "ĐATP"),
                ("HD99", "HD9"),
                ("KT9", "KT9"),
            ],
        );
    }

    #[test]
    fn tone_style_moves_the_tone() {
        let old = Options {
            tone_style: ToneStyle::Old,
            ..Options::default()
        };
        check(
            &Options::default(),
            &[("hoaf", "hoà"), ("thuyr", "thuỷ"), ("hoanf", "hoàn")],
        );
        check(
            &old,
            &[("hoaf", "hòa"), ("thuyr", "thủy"), ("hoanf", "hoàn")],
        );
    }
}
