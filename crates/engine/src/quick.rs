//! Gõ nhanh phụ âm (tuỳ chọn, mặc định tắt).
//!
//! - Đầu từ: `cc` ch, `gg` gi, `kk` kh, `nn` ng, `pp` ph, `qq` qu, `tt` th, `f` ph, `j` gi.
//! - Cuối từ: `g` ng, `h` nh, `k` ch.
//!
//! Chỉ viết lại chuỗi phím; có dùng kết quả hay không là do [`is_real`] và chính tả quyết định, nên
//! "cc", "ok", "file" vẫn hiện nguyên.

use crate::InputMethod;
use crate::syllable::{self, Mark, Word};

pub(crate) struct Expanded {
    pub keys: Vec<char>,
    /// Phụ âm cuối được viết đủ từ một phím.
    pub tail: bool,
}

/// `second` viết hoa theo `like`.
fn cased(second: char, like: char) -> char {
    if like.is_ascii_uppercase() {
        second.to_ascii_uppercase()
    } else {
        second
    }
}

/// Phụ âm đầu viết đủ, và số phím nó thay thế.
fn head(keys: &[char]) -> Option<([char; 2], usize)> {
    let (&first, &second) = (keys.first()?, keys.get(1)?);
    let (kept, added) = match first.to_ascii_lowercase() {
        'f' => ('p', 'h'),
        'j' => ('g', 'i'),
        c if second.eq_ignore_ascii_case(&c) => {
            let added = match c {
                'c' | 'k' | 'p' | 't' => 'h',
                'g' => 'i',
                'n' => 'g',
                'q' => 'u',
                _ => return None,
            };
            return Some(([first, cased(added, second)], 2));
        }
        _ => return None,
    };
    Some(([cased(kept, first), cased(added, second)], 1))
}

/// Phím `g`, `h`, `k` là phụ âm duy nhất đứng sau vần. Phím dấu thì không kể.
fn tail(keys: &[char], method: InputMethod) -> Option<(usize, char)> {
    let telex = method != InputMethod::Vni;
    let lower = |k: &char| k.to_ascii_lowercase();
    let vowel = |k: char| syllable::is_vowel(k) || (telex && k == 'w');
    let stroke = telex && keys.first().is_some_and(|k| lower(k) == 'd');
    let from = keys.iter().position(|k| vowel(lower(k)))?;
    let mut found = None;
    for (i, k) in keys.iter().enumerate().skip(from) {
        let k = lower(k);
        let mark = match k {
            's' | 'f' | 'r' | 'x' | 'j' | 'z' => telex,
            'd' => stroke,
            _ => !k.is_ascii_alphabetic(),
        };
        if vowel(k) || mark {
            continue;
        }
        let first = match k {
            'g' | 'h' => 'n',
            'k' => 'c',
            _ => return None,
        };
        if found.replace((i, first)).is_some() {
            return None;
        }
    }
    found
}

/// Chuỗi phím viết đủ phụ âm; `None` nếu không có gì để viết.
pub(crate) fn expand(keys: &[char], method: InputMethod) -> Option<Expanded> {
    let (head, tail) = (head(keys), tail(keys, method));
    if head.is_none() && tail.is_none() {
        return None;
    }
    let mut full = Vec::with_capacity(keys.len() + 2);
    let skipped = head.map_or(0, |(letters, taken)| {
        full.extend(letters);
        // "ggif", "jif": chữ "i" của "gì" đã có sẵn trong phụ âm đầu.
        let same = |k: &char| letters[1].eq_ignore_ascii_case(&'i') && k.eq_ignore_ascii_case(&'i');
        taken + usize::from(keys.get(taken).is_some_and(same))
    });
    for (i, &key) in keys.iter().enumerate().skip(skipped) {
        match tail {
            Some((at, first)) if at == i => {
                full.push(cased(first, key));
                full.push(if first == 'c' { cased('h', key) } else { key });
            }
            _ => full.push(key),
        }
    }
    Some(Expanded {
        keys: full,
        tail: tail.is_some(),
    })
}

/// Từ viết đủ là âm tiết thật. "nh", "ch" chỉ đứng sau a, ê, i, y, còn "ng" không đứng sau ê, i, y:
/// "ok" không thành "och", "big" không thành "bing".
pub(crate) fn is_real(word: &Word, tail: bool) -> bool {
    let (start, end) = syllable::split(&word.letters);
    if start == end || !syllable::is_valid(word) {
        return false;
    }
    if !tail {
        return true;
    }
    let last = word.letters[end - 1];
    // "iê", "yê" thì ngược lại, chỉ đi với "ng": tiếng.
    let glide = end - start > 1 && matches!(word.letters[end - 2].base, 'i' | 'y');
    let front = match (last.base, last.mark) {
        ('e', Mark::Hat) => !glide,
        ('i' | 'y', Mark::None) => true,
        _ => false,
    };
    match word.letters.last().map(|l| l.base) {
        Some('g') => !front,
        _ => front || (last.base, last.mark) == ('a', Mark::None),
    }
}

#[cfg(test)]
mod tests {
    use crate::{Engine, InputMethod, Options, convert};

    fn quick(input_method: InputMethod) -> Options {
        Options {
            input_method,
            quick_consonants: true,
            ..Options::default()
        }
    }

    #[test]
    fn consonants_are_written_in_full() {
        for (keys, word) in [
            ("ccaof ", "chào "),
            ("ggif jif GGIF ", "gì gì GÌ "),
            ("ggowf ", "giờ "),
            ("kkoong ", "không "),
            ("nnuwowif ", "người "),
            ("ppair ", "phải "),
            ("qqa ", "qua "),
            ("ttuw ", "thư "),
            ("fowr ", "phở "),
            ("jawngf ", "giằng "),
            ("nhah ", "nhanh "),
            ("cask ", "cách "),
            ("cagf ", "càng "),
            ("tieesg ", "tiếng "),
            ("ddwowfg ", "đường "),
            ("dduwowfg ", "đường "),
            ("leehj ", "lệnh "),
            ("lehej ", "lệnh "),
            ("nnag ", "ngang "),
            ("ttafh ", "thành "),
            ("hoafh ", "hoành "),
            // Hoa, thường.
            ("Ccaof FOWR Fowr CAGF Nnag ", "Chào PHỞ Phở CÀNG Ngang "),
        ] {
            assert_eq!(convert(keys, &quick(InputMethod::Telex)), word, "{keys}");
        }
        let vni = "cca2o tie6g1 d9u7o7g2 nhah fo73 ";
        assert_eq!(
            convert(vni, &quick(InputMethod::Vni)),
            "chào tiếng đường nhanh phở "
        );
    }

    /// Không ra âm tiết thật thì hiện đúng phím đã gõ; gõ đủ chính tả thì như thường.
    #[test]
    fn everything_else_is_left_alone() {
        for keys in [
            "cc: ", "tt ", "TT, ", "ok ", "OK. ", "big ", "file ", "job ", "egg ", "bigger ", "f ",
            "github ", "ccc ", "week ",
        ] {
            assert_eq!(convert(keys, &quick(InputMethod::Telex)), keys);
        }
        for keys in [
            "DDawks Lawks ",
            "nhanh cangf casch ",
            "gif ",
            "ddc ",
            "pass ",
        ] {
            let (on, off) = (quick(InputMethod::Telex), Options::default());
            assert_eq!(convert(keys, &on), convert(keys, &off));
        }
        assert_eq!(convert("cca fa cag ", &Options::default()), "cca fa cag ");
    }

    #[test]
    fn backspace_and_resume_work_on_the_full_letters() {
        let mut e = Engine::new(quick(InputMethod::Telex));
        "ttafh".chars().for_each(|k| drop(e.push_key(k)));
        assert_eq!(e.current_word(), "thành");
        e.backspace();
        assert_eq!(e.current_word(), "thàn");
        e.push_key('g');
        assert_eq!(e.current_word(), "thàng");
        assert!(e.resume("ccao", "Chao"));
        e.push_key('f');
        assert_eq!(e.current_word(), "Chào");
    }
}
