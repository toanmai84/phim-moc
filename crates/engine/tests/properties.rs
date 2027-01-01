//! Property test: engine không panic và luôn giữ các bất biến với mọi chuỗi phím.

use phimmoc_engine::{
    Charset, Engine, Extent, InputMethod, LetterStyle, MAX_WORD_KEYS, Macros, Options, Rescuer,
    ToneStyle, convert_charset, detect_charset, restyle,
};
use proptest::prelude::*;
use unicode_normalization::UnicodeNormalization;

const VIETNAMESE: &str =
    "aàáảãạăằắẳẵặâầấẩẫậbcdđeèéẻẽẹêềếểễệghiìíỉĩịklmnoòóỏõọôồốổỗộơờớởỡợpqrstuùúủũụưừứửữựvxyỳýỷỹỵfjwz";

#[derive(Debug, Clone)]
enum Op {
    Key(char),
    Backspace,
    UndoMarks,
    FollowsDigit,
}

fn options() -> impl Strategy<Value = Options> {
    (
        prop_oneof![
            Just(InputMethod::Telex),
            Just(InputMethod::SimpleTelex),
            Just(InputMethod::Vni)
        ],
        prop_oneof![Just(ToneStyle::Modern), Just(ToneStyle::Old)],
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
    )
        .prop_map(
            |(
                input_method,
                tone_style,
                free_marking,
                spell_check,
                bracket_vowels,
                quick_consonants,
                fix_spelling,
            )| Options {
                input_method,
                tone_style,
                free_marking,
                spell_check,
                bracket_vowels,
                quick_consonants,
                fix_spelling,
            },
        )
}

/// Phím ASCII hay gặp khi gõ (chữ, số, dấu cách, dấu câu).
fn ascii_key() -> impl Strategy<Value = char> {
    prop_oneof![
        8 => prop::char::range('a', 'z'),
        2 => prop::char::range('A', 'Z'),
        2 => prop::char::range('0', '9'),
        1 => prop::sample::select(vec![' ', '.', ',', '\'', '-', '\n', '[', ']', '[', ']', '{', '}']),
    ]
}

fn any_key() -> impl Strategy<Value = char> {
    prop_oneof![9 => ascii_key(), 1 => any::<char>()]
}

fn ops(key: impl Strategy<Value = char>) -> impl Strategy<Value = Vec<Op>> {
    prop::collection::vec(
        prop_oneof![
            24 => key.prop_map(Op::Key),
            4 => Just(Op::Backspace),
            1 => Just(Op::UndoMarks),
            1 => Just(Op::FollowsDigit),
        ],
        0..120,
    )
}

/// Chạy các thao tác như một ô nhập liệu thật và trả về văn bản cuối cùng.
fn simulate(options: &Options, ops: &[Op]) -> Result<String, TestCaseError> {
    let mut engine = Engine::new(options.clone());
    engine.read_before("", false, None);
    let mut text = String::new();
    for op in ops {
        let shown_before = engine.current_word().chars().count();
        match op {
            Op::Key(k) => {
                let edit = engine.push_key(*k);
                if edit.delete > shown_before {
                    // Từ vừa xong cho biết từ trước nó là tiếng Anh ("ỏ" thành "or"): chỉ khi hết từ, và chỉ
                    // thay chữ cái cùng dấu cách, dấu nháy giữa các từ, bằng đúng phím ASCII.
                    prop_assert!(
                        engine.current_word().is_empty(),
                        "xoá quá phần engine đã chèn"
                    );
                    let length = text.chars().count();
                    prop_assert!(edit.delete <= length, "xoá quá cả văn bản");
                    let mut removed = text.chars().skip(length - edit.delete);
                    // "[", "]", "{", "}" cũng là phím của từ khi chúng gõ ra "ơ", "ư", "Ơ", "Ư".
                    let bracket = |c| options.bracket_vowels && matches!(c, '[' | ']' | '{' | '}');
                    let in_words = |c: char| {
                        c.is_alphabetic() || bracket(c) || matches!(c, ' ' | '\u{a0}' | '\'' | '’')
                    };
                    prop_assert!(removed.all(in_words), "xoá lấn ra ngoài các từ: {text:?}");
                    prop_assert!(edit.insert.ends_with(*k));
                }
                edit.apply_to(&mut text);
            }
            Op::Backspace => match engine.backspace() {
                Some(edit) => {
                    prop_assert!(edit.delete <= shown_before, "xoá quá phần engine đã chèn");
                    edit.apply_to(&mut text);
                }
                None => {
                    // Ứng dụng tự xoá một ký tự.
                    text.pop();
                }
            },
            Op::UndoMarks => {
                let had_marks = engine.has_marks();
                let edit = engine.undo_marks();
                prop_assert_eq!(edit.is_some(), had_marks);
                if let Some(edit) = edit {
                    prop_assert!(edit.delete <= shown_before, "xoá quá phần engine đã chèn");
                    edit.apply_to(&mut text);
                    prop_assert_eq!(engine.current_word(), engine.current_keys());
                    prop_assert!(engine.undo_marks().is_none());
                }
            }
            Op::FollowsDigit if engine.current_word().is_empty() => engine.follows_digit(),
            Op::FollowsDigit => {}
        }
        prop_assert!(
            text.ends_with(engine.current_word()),
            "văn bản {text:?} không kết thúc bằng từ đang gõ {:?}",
            engine.current_word()
        );
        prop_assert!(engine.current_word().chars().count() <= MAX_WORD_KEYS);
    }
    Ok(text)
}

/// Số ca mỗi test: mặc định 4096, đặt `PROPTEST_CASES` để chạy nhiều hơn khi săn lỗi.
fn cases() -> u32 {
    std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(4096)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(cases()))]

    #[test]
    fn never_panics_and_text_stays_consistent(o in options(), ops in ops(any_key())) {
        simulate(&o, &ops)?;
    }

    #[test]
    fn ascii_input_gives_nfc_vietnamese_or_ascii(o in options(), ops in ops(ascii_key())) {
        let text = simulate(&o, &ops)?;
        let nfc: String = text.nfc().collect();
        prop_assert_eq!(&nfc, &text);
        for c in text.chars() {
            let lower: String = c.to_lowercase().collect();
            prop_assert!(
                c.is_ascii() || VIETNAMESE.contains(lower.as_str()),
                "ký tự lạ {:?} trong {:?}", c, text
            );
        }
    }

    #[test]
    fn backspace_removes_one_visible_char(o in options(), keys in prop::collection::vec(ascii_key(), 1..14)) {
        let quick = o.quick_consonants;
        let mut engine = Engine::new(o);
        for k in keys {
            engine.push_key(k);
        }
        while !engine.current_word().is_empty() {
            let before = engine.current_word().to_owned();
            let typed = engine.current_keys().chars().count();
            let raw = before == engine.current_keys();
            prop_assert!(engine.backspace().is_some());
            let after = engine.current_word();
            if !raw {
                prop_assert_eq!(after.chars().count() + 1, before.chars().count(), "{} -> {}", before, after);
            }
            if raw && quick {
                // "agb" → "ang": bỏ phím gõ nhầm thì về đúng chữ trước đó, có thể dài hơn phím.
                prop_assert_eq!(engine.current_keys().chars().count() + 1, typed);
            } else {
                prop_assert!(after.chars().count() < before.chars().count());
            }
        }
        prop_assert!(engine.backspace().is_none());
    }

    /// Chốt từ rồi quay lại gõ tiếp phải cho cùng kết quả như gõ liền một mạch.
    #[test]
    fn resume_equals_typing_in_one_go(o in options(), keys in "[a-zA-Z\\[\\]]{1,8}", more in "[a-z\\[\\]]{1,4}") {
        let mut straight = Engine::new(o.clone());
        for k in keys.chars() {
            straight.push_key(k);
        }
        // Dấu ngoặc không ghép được thì đã kết thúc từ.
        if straight.current_word().is_empty() {
            return Ok(());
        }
        let mut resumed = Engine::new(o);
        prop_assert!(resumed.resume(&straight.current_keys(), straight.current_word()));
        for k in more.chars() {
            straight.push_key(k);
            resumed.push_key(k);
            prop_assert_eq!(straight.current_word(), resumed.current_word());
        }
    }

    /// Chữ đứng trước là gì cũng chỉ quyết định từ được giữ nguyên phím hay không.
    #[test]
    fn text_before_only_chooses_between_word_and_keys(
        o in options(),
        before in "(the |with |is |bên |[.,’'\n]|\\PC{0,3}){0,12}",
        cut in any::<bool>(),
        last in proptest::option::of("[a-z]{1,5}"),
        keys in "[a-zA-Z]{1,8}|this|of|been",
        is_final in any::<bool>(),
    ) {
        // Sửa chính tả thì đứng ở đâu cho ra chữ khác là đúng việc của nó.
        let o = Options { fix_spelling: false, ..o };
        let mut engine = Engine::new(o.clone());
        engine.set_final(is_final);
        keys.chars().for_each(|k| drop(engine.push_key(k)));
        let alone = engine.restored(Some(' '));
        let shown = engine.current_word().to_string();
        engine.read_before(&before, cut, last.as_deref());
        prop_assert_eq!(engine.current_word(), &shown);
        let after = engine.restored(Some(' '));
        prop_assert!(after == alone || after.as_deref() == Some(keys.as_str()));
        if last.as_deref() == Some(keys.as_str()) && !before.contains(&keys) && !before.contains("bên") {
            prop_assert_eq!(after, alone);
        }
    }

    #[test]
    fn output_is_deterministic(o in options(), ops in ops(any_key())) {
        prop_assert_eq!(simulate(&o, &ops)?, simulate(&o, &ops)?);
    }
}

fn vietnamese_text() -> impl Strategy<Value = String> {
    let letters: Vec<char> = VIETNAMESE
        .chars()
        .chain(VIETNAMESE.to_uppercase().chars())
        .chain(" .,-\n0123".chars())
        .collect();
    prop::collection::vec(prop::sample::select(letters), 0..60)
        .prop_map(|v| v.into_iter().collect())
}

const CHARSETS: [Charset; 3] = [Charset::Unicode, Charset::Tcvn3, Charset::Vni];

proptest! {
    /// Văn bản dán vào có thể là bất cứ thứ gì.
    #[test]
    fn charset_conversion_never_panics(text in any::<String>()) {
        detect_charset(&text);
        for from in CHARSETS {
            for to in CHARSETS {
                convert_charset(&text, from, to);
            }
        }
    }

    #[test]
    fn vietnamese_survives_vni_and_decomposed_unicode(text in vietnamese_text()) {
        let vni = convert_charset(&text, Charset::Unicode, Charset::Vni);
        prop_assert_eq!(convert_charset(&vni, Charset::Vni, Charset::Unicode), text.clone());
        let apart: String = text.nfd().collect();
        prop_assert_eq!(convert_charset(&apart, Charset::Unicode, Charset::Unicode), text.clone());
        let small = text.to_lowercase();
        let tcvn3 = convert_charset(&small, Charset::Unicode, Charset::Tcvn3);
        prop_assert_eq!(convert_charset(&tcvn3, Charset::Tcvn3, Charset::Unicode), small);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(cases()))]

    /// Chữa câu gõ sai chế độ: không panic, chỉ thay đoạn cuối, và bảo thêm lần nữa thì trả lại như cũ.
    #[test]
    fn rescue_can_be_undone(
        o in options(),
        text in "([a-zA-Z]{1,7}[0-9]?[ ,.\\-/\n]|(ddi|nhaf|hocj|the|is|lít|bét|ở) |\\PC){0,14}",
        extent in prop::sample::select(vec![Extent::Line, Extent::Cut, Extent::Selection]),
    ) {
        let mut rescuer = Rescuer::default();
        if let Some(rescue) = rescuer.rescue(&text, extent, &o) {
            let count = text.chars().count();
            prop_assert!(rescue.delete <= count);
            let kept: String = text.chars().take(count - rescue.delete).collect();
            let fixed = kept.clone() + &rescue.insert;
            prop_assert_ne!(&fixed, &text);
            let back = rescuer.rescue(&fixed, extent, &o);
            let restored = back.map(|back| {
                let keep = fixed.chars().count() - back.delete;
                fixed.chars().take(keep).chain(back.insert.chars()).collect::<String>()
            });
            prop_assert_eq!(restored, Some(text));
            prop_assert_eq!(rescuer.rescue("", extent, &o), None);
        }
    }
}

proptest! {
    /// Đổi kiểu chữ: không panic, bỏ dấu thì hết dấu tiếng Việt, đổi lần hai không khác lần một.
    #[test]
    fn restyle_is_stable(text in "[ -~àấđĐỨƯợỷ\u{301}\u{323}ßŉ😀'\r\n]{0,40}|\\PC{0,40}") {
        for style in [
            LetterStyle::Keep,
            LetterStyle::NoMarks,
            LetterStyle::Upper,
            LetterStyle::Lower,
            LetterStyle::Title,
        ] {
            let once = restyle(&text, style);
            prop_assert_eq!(restyle(&once, style), once, "{:?}", style);
        }
        let plain = restyle(&text, LetterStyle::NoMarks);
        prop_assert!(!plain.to_lowercase().chars().any(|c| !c.is_ascii() && VIETNAMESE.contains(c)));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(cases()))]

    /// Gõ tắt ở ô gõ thẳng: chữ sắp thay luôn nằm ở cuối, là cả một từ, và là chữ tắt đã lưu.
    #[test]
    fn a_macro_typed_straight_only_replaces_its_own_name(
        o in options(),
        names in prop::collection::vec("[a-zđơư]{1,4}", 1..6),
        before in "[ -~đĐơƯấß\u{301}😀]{0,12}|\\PC{0,12}",
        pick in any::<prop::sample::Index>(),
        glue in "[ ,(.@/0-9a-z]?",
        upper in any::<bool>(),
    ) {
        let mut macros = Macros::default();
        for name in &names {
            prop_assert!(macros.insert(name, "Nội dung.").is_ok());
        }
        let name = pick.get(&names);
        let name = if upper { name.to_uppercase() } else { name.clone() };
        for text in [before.clone(), format!("{before}{glue}{name}")] {
            let Some((typed, put)) = macros.expand_before(&text, &o) else { continue };
            prop_assert!(!typed.is_empty() && typed.chars().all(char::is_alphabetic));
            prop_assert!(text.ends_with(&typed));
            let ahead = text[..text.len() - typed.len()].chars().next_back();
            prop_assert!(!ahead.is_some_and(|c| c.is_alphanumeric() || "@./".contains(c)));
            prop_assert_eq!(put.to_lowercase(), "nội dung.");
            // Hỏi lại cùng một phím thì không thay thêm lần nữa.
            let after = format!("{}{put}", &text[..text.len() - typed.len()]);
            prop_assert_eq!(macros.expand_before(&after, &o), None);
        }
        let alone = macros.expand_before(&name, &o);
        prop_assert!(alone.is_some_and(|(typed, _)| typed == name));
    }
}
