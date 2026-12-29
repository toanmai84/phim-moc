//! Test vàng: mọi âm tiết hợp lệ (phụ âm đầu × vần × phụ âm cuối × thanh) phải gõ ra
//! đúng bằng Telex, Simple Telex và VNI, với dấu thanh đặt ở cuối từ hoặc ngay sau vần, chữ thường
//! và viết hoa chữ đầu.

use crate::syllable::{self, FINALS, INITIALS, Letter, Mark, Tone, Word};
use crate::{InputMethod, Options, ToneStyle, convert, mend, real};

const METHODS: [InputMethod; 3] = [
    InputMethod::Telex,
    InputMethod::SimpleTelex,
    InputMethod::Vni,
];

const TONES: [Tone; 6] = [
    Tone::None,
    Tone::Grave,
    Tone::Acute,
    Tone::Hook,
    Tone::Tilde,
    Tone::Dot,
];

/// Giới hạn đã biết, giống các bộ gõ khác: Telex "oo" luôn thành "ô",
/// còn "uo" + dấu móc chỉ thành "uơ" sau h, kh, th.
fn is_typable(initial: &str, nucleus: &str) -> bool {
    match nucleus {
        "oo" => false,
        "uơ" => matches!(initial, "h" | "kh" | "th"),
        _ => true,
    }
}

fn letters_of(s: &str) -> Vec<Letter> {
    s.chars()
        .map(|c| {
            let (base, mark) = if c == 'đ' {
                ('d', Mark::Stroke)
            } else {
                syllable::decompose(c)
            };
            Letter {
                base,
                upper: false,
                mark,
                from_w: false,
                paired: false,
                from_bracket: false,
            }
        })
        .collect()
}

fn mark_key(mark: Mark, base: char, method: InputMethod) -> Option<char> {
    let vni = method == InputMethod::Vni;
    match mark {
        Mark::None => None,
        Mark::Hat => Some(if vni { '6' } else { base }),
        Mark::Breve => Some(if vni { '8' } else { 'w' }),
        Mark::Horn => Some(if vni { '7' } else { 'w' }),
        Mark::Stroke => Some(if vni { '9' } else { 'd' }),
    }
}

fn tone_key(tone: Tone, method: InputMethod) -> Option<char> {
    let vni = method == InputMethod::Vni;
    let (telex, vni_key) = match tone {
        Tone::None => return None,
        Tone::Grave => ('f', '2'),
        Tone::Acute => ('s', '1'),
        Tone::Hook => ('r', '3'),
        Tone::Tilde => ('x', '4'),
        Tone::Dot => ('j', '5'),
    };
    Some(if vni { vni_key } else { telex })
}

fn push_letter(keys: &mut String, l: &Letter, method: InputMethod) {
    keys.push(if l.upper {
        l.base.to_ascii_uppercase()
    } else {
        l.base
    });
    keys.extend(mark_key(l.mark, l.base, method));
}

/// Chuỗi phím gõ ra `word`. `tone_after_nucleus`: gõ dấu thanh ngay sau vần.
fn keys_for(
    word: &Word,
    nucleus_end: usize,
    method: InputMethod,
    tone_after_nucleus: bool,
) -> String {
    let mut keys = String::new();
    for (i, l) in word.letters.iter().enumerate() {
        if tone_after_nucleus && i == nucleus_end {
            keys.extend(tone_key(word.tone, method));
        }
        push_letter(&mut keys, l, method);
    }
    if !tone_after_nucleus || nucleus_end == word.letters.len() {
        keys.extend(tone_key(word.tone, method));
    }
    keys
}

fn all_syllables() -> Vec<(Word, usize)> {
    let mut out = Vec::new();
    let initials = std::iter::once("").chain(INITIALS.iter().copied());
    for initial in initials {
        for (nucleus, allows_final) in syllable::rimes(initial) {
            if !is_typable(initial, nucleus) {
                continue;
            }
            let finals = std::iter::once("").chain(FINALS.iter().copied().filter(|_| allows_final));
            for fin in finals {
                for tone in TONES {
                    let mut letters = letters_of(initial);
                    letters.extend(letters_of(nucleus));
                    letters.extend(letters_of(fin));
                    let word = Word { letters, tone };
                    // Bỏ tổ hợp bị tách khác ý định (ví dụ "g" + "ia" thực ra là "gi" + "a").
                    let start = initial.chars().count();
                    let end = start + nucleus.chars().count();
                    if syllable::split(&word.letters) != (start, end) || !syllable::is_valid(&word)
                    {
                        continue;
                    }
                    out.push((word, end));
                }
            }
        }
    }
    out
}

#[test]
fn every_valid_syllable_is_typable() {
    let syllables = all_syllables();
    assert!(
        syllables.len() > 10_000,
        "chỉ sinh được {} âm tiết",
        syllables.len()
    );

    let mut failures = Vec::new();
    let mut checked = 0usize;
    for method in METHODS {
        for style in [ToneStyle::Modern, ToneStyle::Old] {
            let options = Options {
                input_method: method,
                tone_style: style,
                ..Options::default()
            };
            for (word, nucleus_end) in &syllables {
                for capitalize in [false, true] {
                    let mut word = word.clone();
                    if let Some(first) = word.letters.first_mut() {
                        first.upper = capitalize;
                    }
                    let expected = syllable::render(&word, style);
                    for tone_after_nucleus in [false, true] {
                        let keys = keys_for(&word, *nucleus_end, method, tone_after_nucleus);
                        let got = convert(&keys, &options);
                        checked += 1;
                        if got != expected && failures.len() < 40 {
                            failures.push(format!(
                                "{method:?}/{style:?}: {keys} → {got} (cần {expected})"
                            ));
                        }
                    }
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "đã thử {checked} ca, lỗi:\n{}",
        failures.join("\n")
    );
}

/// Xoá lùi trong mọi âm tiết: mất đúng chữ cuối, các chữ còn lại và dấu thanh giữ nguyên
/// (dấu thanh chỉ được đổi chỗ theo kiểu đặt dấu).
#[test]
fn backspace_keeps_the_rest_of_every_syllable() {
    let mut failures = Vec::new();
    for method in METHODS {
        for style in [ToneStyle::Modern, ToneStyle::Old] {
            let mut engine = crate::Engine::new(Options {
                input_method: method,
                tone_style: style,
                ..Options::default()
            });
            for (word, nucleus_end) in &all_syllables() {
                engine.reset();
                let keys = keys_for(word, *nucleus_end, method, false);
                keys.chars().for_each(|k| drop(engine.push_key(k)));
                let mut want = engine.current_word().to_owned();
                want.pop();
                engine.backspace();
                let got = engine.current_word();
                if syllable::fold_tone(got) != syllable::fold_tone(&want) {
                    failures.push(format!("{method:?}/{style:?}: {keys} → {got} (cần {want})"));
                }
            }
        }
    }
    let count = failures.len();
    failures.truncate(40);
    assert!(failures.is_empty(), "{count} lỗi:\n{}", failures.join("\n"));
}

/// Các phím dấu phụ của `word`: (chữ nhận dấu, phím). Một phím `w`/`7` lo cả "ươ".
fn mark_keys(word: &Word, method: InputMethod) -> Vec<(usize, char)> {
    let mut marks: Vec<(usize, char)> = Vec::new();
    for (i, l) in word.letters.iter().enumerate() {
        let Some(key) = mark_key(l.mark, l.base, method) else {
            continue;
        };
        if l.mark == Mark::Horn && marks.last().is_some_and(|&last| last == (i - 1, key)) {
            marks.pop();
        }
        marks.push((i, key));
    }
    marks
}

/// Mọi thứ tự gõ hay gặp: phím thanh ở bất kỳ đâu từ cuối vần trở đi, phím dấu phụ ngay sau chữ
/// của nó hoặc dồn ra cuối từ ("ddungwf", "duwngdf"…).
#[test]
fn marks_and_tones_may_come_at_any_later_point() {
    let mut failures = Vec::new();
    let mut checked = 0usize;
    for method in METHODS {
        let options = Options {
            input_method: method,
            ..Options::default()
        };
        for (word, nucleus_end) in &all_syllables() {
            let expected = syllable::render(word, options.tone_style);
            // Cố ý: "thuow", "huow", "khuow" ra "uơ" để gõ được "thuở", "huơ", "khuơ".
            let toneless = Word {
                tone: Tone::None,
                ..word.clone()
            };
            let toneless = syllable::render(&toneless, options.tone_style);
            if ["thươ", "hươ", "khươ"].contains(&toneless.as_str()) {
                continue;
            }
            let marks = mark_keys(word, method);
            let tone = tone_key(word.tone, method);
            let end = word.letters.len();
            // `late`: số dấu phụ đầu tiên bị dồn ra cuối từ.
            for late in 0..=marks.len() {
                for tone_at in nucleus_end - 1..=end {
                    let mut keys = String::new();
                    for (i, l) in word.letters.iter().enumerate() {
                        keys.push(l.base);
                        let now = marks.iter().skip(late).filter(|&&(at, _)| at == i);
                        keys.extend(now.map(|&(_, key)| key));
                        if i == tone_at {
                            keys.extend(tone);
                        }
                    }
                    keys.extend(marks.iter().take(late).map(|&(_, key)| key));
                    if tone_at == end {
                        keys.extend(tone);
                    }
                    checked += 1;
                    let got = convert(&keys, &options);
                    if got != expected {
                        failures.push(format!("{method:?}: {keys} → {got} (cần {expected})"));
                    }
                }
            }
        }
    }
    let count = failures.len();
    failures.truncate(40);
    assert!(checked > 100_000, "chỉ thử {checked} ca");
    assert!(failures.is_empty(), "{count} lỗi:\n{}", failures.join("\n"));
}

/// Kéo dài chữ cuối kiểu trò chuyện ("trờiii", "quáaaa", "đẹppp"): từ có dấu, có chữ cuối không dấu thì
/// gõ thêm bao nhiêu lần cũng giữ nguyên dấu, không bật về phím thô.
#[test]
fn drawn_out_words_keep_their_marks() {
    let mut failures = Vec::new();
    let mut checked = 0usize;
    for method in METHODS {
        let options = Options {
            input_method: method,
            ..Options::default()
        };
        for (word, nucleus_end) in &all_syllables() {
            let marked =
                word.tone != Tone::None || word.letters.iter().any(|l| l.mark != Mark::None);
            let Some(last) = word.letters.last() else {
                continue;
            };
            if !marked || last.mark != Mark::None || syllable::is_unfinished(word) {
                continue;
            }
            let text = syllable::render(word, options.tone_style);
            let keys = keys_for(word, *nucleus_end, method, false);
            // "nhese": một chữ `a`, `e`, `o` là dấu mũ. Chữ không có thật kéo dài ít thì giống tên nước ngoài.
            let least = match last.base {
                _ if !real::is_real(word) => 3,
                'a' | 'e' | 'o' => 2,
                _ => 1,
            };
            for more in least..=6 {
                let run = last.base.to_string().repeat(more);
                let got = convert(&format!("{keys}{run}"), &options);
                checked += 1;
                // Telex: phím a, e, o đầu tiên là dấu mũ, phím thứ hai huỷ nó.
                let stretched = got.strip_prefix(&text).is_some_and(|tail| {
                    [more, more - 1].contains(&tail.len()) && run.starts_with(tail)
                });
                if !stretched {
                    failures.push(format!("{method:?}: {keys}{run} → {got}"));
                }
            }
        }
    }
    let count = failures.len();
    failures.truncate(60);
    assert!(checked > 10_000, "chỉ thử {checked} ca");
    assert!(
        failures.is_empty(),
        "{count}/{checked} lỗi:\n{}",
        failures.join("\n")
    );
}

/// Gõ xong từ rồi bấm dấu cách thì chữ phải ở nguyên: thêm một từ tiếng Anh vào `english.rs` từng làm
/// mất chữ "bề" (gõ `beef`). Bật gõ nhanh phụ âm cũng không được đổi từ gõ đủ chính tả.
#[test]
fn finished_syllables_stay_vietnamese() {
    let mut changed = std::collections::BTreeSet::new();
    let mut quick_changed = Vec::new();
    for method in METHODS {
        let options = Options {
            input_method: method,
            // Một nửa số này là chữ sai chính tả nếu đứng một mình ("cũa").
            fix_spelling: false,
            ..Options::default()
        };
        let quick = Options {
            quick_consonants: true,
            ..options.clone()
        };
        for (word, nucleus_end) in &all_syllables() {
            // Thiếu thanh ("bât") hay đứng cuối bằng "ă": cố ý trả lại phím.
            if syllable::is_unfinished(word) {
                continue;
            }
            for tone_after_nucleus in [false, true] {
                let keys = keys_for(word, *nucleus_end, method, tone_after_nucleus) + " ";
                let got = convert(&keys, &options);
                if got.trim_end() != syllable::render(word, options.tone_style) {
                    // "bẹnh" → bệnh: không chữ nào mang vần "enh".
                    let typed: Vec<char> = keys.trim_end().chars().collect();
                    if mend::mend(&typed, &options).is_some() && !real::has_rime(word) {
                        continue;
                    }
                    changed.insert(format!(
                        "{keys}{}",
                        syllable::render(word, options.tone_style)
                    ));
                }
                if convert(&keys, &quick) != got {
                    quick_changed.push(keys);
                }
            }
        }
    }
    assert!(quick_changed.is_empty(), "{quick_changed:?}");
    let changed: Vec<String> = changed.into_iter().collect();
    // Âm tiết đúng vần mà vô nghĩa, nhường cho từ tiếng Anh. Có thêm chữ nào ở đây thì phải chắc chắn
    // là không ai cần gõ nó.
    assert_eq!(
        changed.join(", "),
        "a4 ã, aux ãu, aws ắ, boar boả, boast boát, boats boát, boom bôm, booms bốm, born bỏn, bosch \
         bóch, buys buý, cheer chể, coast coát, coats coát, deem dêm, des dé, dir dỉ, disc díc, \
         dist dít, does doé, doesn doén, doom dôm, door dổ, down dơn, e3 ẻ, e4 ẽ, ex ẽ, gangs gáng, gems gém, \
         germ gẻm, ghost ghót, gist gít, goats goát, goes goé, gums gúm, guns gún, guys guý, harm \
         hảm, hex hẽ, hoax hoã, i4 ĩ, imf ìm, ips íp, isn ín, isp íp, kings kíng, liar lỉa, maps máp, \
         moons mốn, nginx ngĩn, noir nỏi, norm nỏm, nuns nún, o3 ỏ, o4 õ, oar oả, pair pải, past pát, pawn \
         păn, pawns pắn, pax pã, pays páy, peer pể, pens pén, per pẻ, perm pẻm, pest pét, pets \
         pét, poems poém, poets poét, poor pổ, pops póp, porn pỏn, pos pó, post pót, pots pót, \
         puns pún, pups púp, puts pút, queer quể, rings ríng, risc ríc, roar roả, roast roát, \
         seems sếm, sees sế, sims sím, sings síng, soaps soáp, soon sôn, sys sý, teens tến, term \
         tẻm, test tét, things thíng, tongs tóng, tons tón, torn tỏn, town tơn, trees trế, trips \
         tríp, troops trốp, u4 ũ, ux ũ"
    );
}
