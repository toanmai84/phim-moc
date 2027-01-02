//! Thử rộng: gõ văn bản như người thật (gõ nhầm rồi xoá, quay lại giữa câu chèn thêm, bôi đen gõ đè, bấm chuột, Caps
//! Lock) với mọi kiểu gõ và tuỳ chọn. Nhóm "ngẫu nhiên" chỉ gõ nối đuôi, chỉ với cài đặt mặc định.
//!
//! `phimmoc-e2e rong 400 [hạt giống]` chạy trong ô của chính nó. `phimmoc-e2e sinh-ca 60 [hạt giống]` in ra các dãy phím
//! kèm chữ mong đợi, cho script gõ vào ứng dụng khác.

use super::*;
use crate::rescue::fill;
use phimmoc_engine::{InputMethod, Options, ToneStyle};

/// Một việc của người gõ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Act {
    Type(Key),
    Left,
    Right,
    /// Ctrl+Home, Ctrl+End.
    Start,
    End,
    /// Phím Delete.
    Delete,
    /// Shift+← chừng ấy lần.
    Select(u8),
    /// Bấm chuột, chỗ tính theo phần trăm độ dài văn bản.
    Click(u8),
    /// Sang ô khác rồi về.
    Away,
    /// Bật, tắt Caps Lock.
    Caps,
}

/// Ô nhập của mô hình, có con trỏ đi lại được.
struct Place {
    model: Model,
    /// Chữ đứng sau con trỏ, và bao nhiêu chữ đầu của nó đang được bôi đen.
    after: Vec<char>,
    chosen: usize,
    english: bool,
}

impl Place {
    fn new(engine: Engine, text: &str, blind: bool) -> Self {
        let model = Model {
            engine,
            doc: text.to_owned(),
            blind,
            ..Model::default()
        };
        Self {
            model,
            after: Vec::new(),
            chosen: 0,
            english: false,
        }
    }

    /// Con trỏ rời chỗ: từ đang gõ ở lại y như đang thấy, và không mở lại được nữa.
    fn leave(&mut self) {
        let m = &mut self.model;
        m.commit();
        m.engine.forget_sentence();
        (m.recent, m.last) = (None, None);
        (m.went_back, m.cut_short) = (false, false);
    }

    fn put(&mut self, at: usize) {
        let all: Vec<char> = self.model.doc.chars().chain(self.after.drain(..)).collect();
        let at = at.min(all.len());
        self.model.doc = all[..at].iter().collect();
        self.after = all[at..].to_vec();
        self.chosen = 0;
    }

    fn act(&mut self, act: Act) {
        let before = self.model.text().chars().count();
        match act {
            Act::Type(key) => {
                if self.chosen > 0 && matches!(key, Key::Char(_) | Key::Back) {
                    // RichEdit giữ dấu xuống dòng ở cuối đoạn bôi đen khi gõ đè, và khi đoạn ấy tới hết văn bản thì xoá
                    // cũng giữ, có bộ gõ hay không.
                    let end = self.chosen == self.after.len();
                    let last = (end || key != Key::Back) && self.after[self.chosen - 1] == '\r';
                    self.after.drain(..self.chosen - usize::from(last));
                    self.chosen = 0;
                    if key == Key::Back {
                        // Ứng dụng chỉ xoá đoạn bôi đen.
                        self.leave();
                        return;
                    }
                }
                if key == Key::Toggle {
                    self.english = !self.english;
                }
                if self.model.blind {
                    // Không đọc lại được thì không mở lại được từ nào.
                    self.model.recent = None;
                }
                self.model.key(key, self.english);
                // Enter, Tab: chưa sửa tiếp được từ đứng trước (S12).
                if matches!(key, Key::Char('\r' | '\t')) {
                    self.model.recent = None;
                }
            }
            Act::Left | Act::Right | Act::Delete | Act::Select(_) => {
                let chosen = self.chosen;
                self.leave();
                match act {
                    // Đang bôi đen thì mũi tên chỉ bỏ bôi đen, Delete chỉ xoá đoạn ấy.
                    Act::Left if chosen > 0 => self.chosen = 0,
                    Act::Right if chosen > 0 => self.put(before + chosen),
                    Act::Left => self.put(before.saturating_sub(1)),
                    Act::Right => self.put(before + 1),
                    Act::Delete => {
                        let gone = chosen.max(1).min(self.after.len());
                        self.after.drain(..gone);
                        self.chosen = 0;
                    }
                    Act::Select(n) => {
                        let n = usize::from(n).min(before);
                        self.put(before - n);
                        self.chosen = chosen + n;
                    }
                    _ => {}
                }
            }
            Act::Start | Act::End | Act::Click(_) => {
                self.leave();
                let all = before + self.after.len();
                self.put(match act {
                    Act::Start => 0,
                    Act::End => all,
                    Act::Click(percent) => all * usize::from(percent) / 100,
                    _ => before,
                });
            }
            // Về lại đúng chỗ cũ: như ứng dụng tự chốt chữ, câu đang gõ vẫn còn nhớ.
            Act::Away => self.model.key(Key::Cut, self.english),
            Act::Caps => {}
        }
    }

    fn text(&self) -> String {
        let after: String = self.after.iter().collect();
        format!("{}{after}", self.model.text())
    }
}

/// Chữ thường gặp, đủ loại vần và dấu; vài từ hay viết sai chính tả, chữ viết tắt, từ mượn.
const WORDS: &[&str] = &[
    "anh",
    "em",
    "không",
    "được",
    "người",
    "những",
    "một",
    "của",
    "và",
    "là",
    "có",
    "cho",
    "với",
    "trong",
    "đường",
    "phố",
    "nước",
    "Việt",
    "Nam",
    "tiếng",
    "viết",
    "nghiêng",
    "nghĩ",
    "nghỉ",
    "ngơi",
    "suy",
    "quyển",
    "quý",
    "quốc",
    "gia",
    "giữ",
    "giặt",
    "gìn",
    "giếng",
    "khuya",
    "khuỷu",
    "tay",
    "thuở",
    "huệ",
    "hoa",
    "hoà",
    "khoẻ",
    "khoăn",
    "xoèn",
    "xoẹt",
    "uống",
    "ướt",
    "ươn",
    "ưỡn",
    "ấy",
    "ở",
    "ừ",
    "ý",
    "yêu",
    "yến",
    "ỷ",
    "đẹp",
    "đỗ",
    "đã",
    "đang",
    "sẽ",
    "chưa",
    "sửa",
    "chữa",
    "xử",
    "lý",
    "củng",
    "cố",
    "cũng",
    "chuyện",
    "truyện",
    "nguyễn",
    "văn",
    "thuý",
    "loè",
    "loẹt",
    "ngoằn",
    "ngoèo",
    "rượu",
    "hươu",
    "bưởi",
    "cưới",
    "muỗi",
    "chuối",
    "buồn",
    "phượng",
    "xinh",
    "sinh",
    "lát",
    "nữa",
    "gọi",
    "lại",
    "nhé",
    "ạ",
    "ơi",
    "Hà",
    "Nội",
    "Huế",
    "Đà",
    "Nẵng",
    "thứ",
    "bảy",
    "tháng",
    "chín",
    "ĐKKD",
    "HĐND",
    "TP",
    "alô",
    "balô",
    "kiểm",
    "tra",
    "bánh",
    "mì",
    "cà",
    "phê",
    "sữa",
    "đá",
    "trời",
    "mưa",
    "gió",
    "lạnh",
    "nắng",
    "ấm",
    "áp",
    "thương",
];

const ENGLISH: &[&str] = &[
    "the", "this", "is", "of", "with", "list", "test", "email", "website", "password", "user",
    "office", "windows", "app", "been", "last", "see", "off", "follow", "access", "Facebook",
    "download", "release", "server", "data", "as", "for", "if", "how", "was", "his", "view",
];

/// Các phím gõ ra từ `word` theo kiểu `method`, dấu đặt ngay sau chữ hay dồn về cuối từ tuỳ lượt.
fn keys_for(word: &str, options: &Options, rng: &mut Rng) -> String {
    const TONES: [(&str, char, char); 5] = [
        ("áắấéếíóốớúứý", 's', '1'),
        ("àằầèềìòồờùừỳ", 'f', '2'),
        ("ảẳẩẻểỉỏổởủửỷ", 'r', '3'),
        ("ãẵẫẽễĩõỗỡũữỹ", 'x', '4'),
        ("ạặậẹệịọộợụựỵ", 'j', '5'),
    ];
    const PLAIN: &str = "aăâeêioôơuưy";
    let vni = options.input_method == InputMethod::Vni;
    let (mut keys, mut late) = (String::new(), String::new());
    let caps = word.chars().count() > 1 && word.chars().all(char::is_uppercase);
    for letter in word.chars() {
        let upper = letter.is_uppercase();
        let mut c = letter.to_lowercase().next().unwrap_or(letter);
        let mut tone = None;
        for (marked, telex, digit) in TONES {
            if let Some(i) = marked.chars().position(|m| m == c) {
                c = PLAIN.chars().nth(i).unwrap_or(c);
                tone = Some(if vni { digit } else { telex });
            }
        }
        let (base, mark) = match c {
            'â' => ('a', if vni { '6' } else { 'a' }),
            'ê' => ('e', if vni { '6' } else { 'e' }),
            'ô' => ('o', if vni { '6' } else { 'o' }),
            'ơ' => ('o', if vni { '7' } else { 'w' }),
            'ư' => ('u', if vni { '7' } else { 'w' }),
            'ă' => ('a', if vni { '8' } else { 'w' }),
            'đ' => ('d', if vni { '9' } else { 'd' }),
            c => (c, '\0'),
        };
        keys.push(if upper {
            base.to_ascii_uppercase()
        } else {
            base
        });
        if mark != '\0' {
            let mark = if caps {
                mark.to_ascii_uppercase()
            } else {
                mark
            };
            // Telex: hai dấu móc liền nhau ("ươ") chỉ cần một phím "w".
            let doubled = mark.eq_ignore_ascii_case(&'w') && late.ends_with(mark);
            if c == 'đ' || rng.below(3) > 0 {
                keys.push(mark);
            } else if !doubled {
                late.push(mark);
            }
        }
        if let Some(tone) = tone {
            let tone = if caps {
                tone.to_ascii_uppercase()
            } else {
                tone
            };
            if rng.below(2) == 0 {
                keys.push(tone)
            } else {
                late.push(tone)
            }
        }
    }
    keys + &late
}

/// Những việc nào được có trong một dãy.
#[derive(Clone, Copy)]
pub(crate) struct Habits {
    /// Bấm chuột, sang ô khác, Caps Lock, ứng dụng chốt ngang: chỉ ô của chính chương trình thử mới làm được.
    pub inside: bool,
    /// Di chuyển con trỏ, bôi đen.
    pub moves: bool,
}

/// Người gõ một đoạn văn chừng `words` từ.
pub(crate) fn typist(rng: &mut Rng, options: &Options, words: usize, habits: Habits) -> Vec<Act> {
    const MARKS: &str = ".,!?:;)-/'";
    let mut acts: Vec<Act> = Vec::new();
    let text = |acts: &mut Vec<Act>, text: &str| {
        acts.extend(text.chars().map(|c| Act::Type(Key::Char(c))));
    };
    let mut english = false;
    for _ in 0..words {
        let at = acts.len();
        match rng.below(20) {
            0..=12 => text(
                &mut acts,
                &keys_for(WORDS[rng.below(WORDS.len())], options, rng),
            ),
            13..=15 => text(&mut acts, ENGLISH[rng.below(ENGLISH.len())]),
            16 => text(&mut acts, &(rng.below(2000)).to_string()),
            17 => text(
                &mut acts,
                &format!("({}", ENGLISH[rng.below(ENGLISH.len())]),
            ),
            _ => {
                let word = keys_for(WORDS[rng.below(WORDS.len())], options, rng);
                text(&mut acts, &word.to_uppercase());
            }
        }
        // Gõ nhầm giữa từ: thừa một phím, đảo hai phím, hay xoá đi vài chữ rồi gõ lại.
        if rng.below(6) == 0 && acts.len() > at + 2 {
            let i = at + rng.below(acts.len() - at);
            match rng.below(4) {
                0 => {
                    let wrong = "qwertasdfgzxcvbhjkl".as_bytes()[rng.below(19)];
                    acts.insert(i, Act::Type(Key::Char(char::from(wrong))));
                }
                1 => {
                    let wrong = "qwertasdfgzxcvbhjkl".as_bytes()[rng.below(19)];
                    acts.insert(i, Act::Type(Key::Back));
                    acts.insert(i, Act::Type(Key::Char(char::from(wrong))));
                }
                2 if i + 1 < acts.len() => acts.swap(i, i + 1),
                _ => {
                    let back = 1 + rng.below(3);
                    let again: Vec<Act> = acts[acts.len() - back.min(acts.len() - at)..].to_vec();
                    acts.extend(again.iter().map(|_| Act::Type(Key::Back)));
                    acts.extend(again);
                }
            }
        }
        if habits.inside && rng.below(14) == 0 {
            acts.push(Act::Type(Key::Cut));
        }
        if rng.below(5) == 0 {
            let mark = MARKS.as_bytes()[rng.below(MARKS.len())];
            acts.push(Act::Type(Key::Char(char::from(mark))));
        }
        match rng.below(40) {
            0 | 1 => acts.push(Act::Type(Key::Char('\r'))),
            _ => acts.push(Act::Type(Key::Char(' '))),
        }
        let enter = acts.last() == Some(&Act::Type(Key::Char('\r')));
        // Nhớ ra từ vừa gõ sai: xoá lùi về, gõ thêm.
        if !enter && rng.below(7) == 0 {
            acts.extend((0..=rng.below(3)).map(|_| Act::Type(Key::Back)));
            let more = if options.input_method == InputMethod::Vni {
                "123456789nmt"
            } else {
                "sfrxjwaeodnmt"
            };
            for _ in 0..=rng.below(2) {
                let c = more.as_bytes()[rng.below(more.len())];
                acts.push(Act::Type(Key::Char(char::from(c))));
            }
            acts.push(Act::Type(Key::Char(' ')));
        } else if rng.below(25) == 0 {
            acts.push(Act::Type(Key::Toggle));
            english = !english;
        } else if habits.moves && rng.below(5) == 0 {
            match rng.below(if habits.inside { 8 } else { 5 }) {
                0 | 1 => acts.extend((0..=rng.below(9)).map(|_| Act::Left)),
                2 => {
                    acts.extend((0..=rng.below(9)).map(|_| Act::Left));
                    acts.extend((0..=rng.below(4)).map(|_| Act::Right));
                }
                3 => {
                    acts.extend((0..=rng.below(6)).map(|_| Act::Left));
                    acts.extend((0..=rng.below(3)).map(|_| Act::Delete));
                }
                4 if habits.inside => acts.push(Act::Select(1 + rng.below(8) as u8)),
                5 => acts.push(Act::Click(rng.below(101) as u8)),
                6 => acts.push(if rng.below(2) == 0 {
                    Act::Start
                } else {
                    Act::End
                }),
                7 => {
                    acts.push(Act::Away);
                    acts.push(Act::Type(Key::Char(' ')));
                }
                _ => acts.extend((0..=rng.below(3)).map(|_| Act::Left)),
            }
        } else if habits.inside && rng.below(40) == 0 {
            acts.push(Act::Caps);
        }
    }
    // Bỏ dở từ cuối, như lúc đang gõ.
    if rng.below(2) == 0 && acts.last() != Some(&Act::Type(Key::Toggle)) {
        acts.pop();
    }
    if english {
        acts.push(Act::Type(Key::Char(' ')));
        acts.push(Act::Type(Key::Toggle));
    }
    acts
}

/// Dãy phím theo cách viết của `type-window`.
pub(crate) fn written(acts: &[Act]) -> String {
    acts.iter()
        .map(|act| match act {
            Act::Type(Key::Char('\r')) => "⏎".into(),
            Act::Type(key) => show(&[*key]),
            Act::Left => "←".into(),
            Act::Right => "→".into(),
            Act::Start => "[đầu]".into(),
            Act::End => "[cuối]".into(),
            Act::Delete => "⌧".into(),
            Act::Select(n) => format!("[bôi {n}]"),
            Act::Click(n) => format!("[bấm {n}%]"),
            Act::Away => "[ô khác]".into(),
            Act::Caps => "⇪".into(),
        })
        .collect()
}

fn random_options(rng: &mut Rng) -> Options {
    let mut one_in = |n| rng.below(n) == 0;
    Options {
        tone_style: if one_in(3) {
            ToneStyle::Old
        } else {
            ToneStyle::Modern
        },
        spell_check: !one_in(5),
        fix_spelling: !one_in(4),
        bracket_vowels: one_in(3),
        quick_consonants: one_in(3),
        input_method: [
            InputMethod::Telex,
            InputMethod::Telex,
            InputMethod::SimpleTelex,
            InputMethod::Vni,
        ][rng.below(4)],
        ..Options::default()
    }
}

fn choose(host: &mut Host, report: &mut Report, options: &Options) -> bool {
    use phimmoc_config as c;
    let saved = [
        c::method_setting(options.input_method),
        c::tone_setting(options.tone_style),
        c::spell_setting(options.spell_check),
        c::fix_spelling_setting(options.fix_spelling),
        c::bracket_setting(options.bracket_vowels),
        c::quick_setting(options.quick_consonants),
    ]
    .into_iter()
    .all(|setting| c::save(setting).is_ok());
    host.reset();
    let done = saved && reload_settings(host, report);
    host.taught.set_options(options.clone());
    done
}

fn move_key(host: &Host, vk: u16, held: u16) {
    let down: Vec<u16> = [held, vk].into_iter().filter(|&k| k != 0).collect();
    let mods: Vec<u16> = [held].into_iter().filter(|&k| k != 0).collect();
    if held != 0 {
        host.key_event(held, false, &mods);
    }
    host.key_event(vk, false, &down);
    host.key_event(vk, true, &mods);
    if held != 0 {
        host.key_event(held, true, &[]);
    }
}

fn perform(host: &mut Host, act: Act) {
    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_END, VK_HOME};
    match act {
        Act::Type(key) => host.press(key),
        Act::Left => move_key(host, VK_LEFT.0, 0),
        Act::Right => move_key(host, VK_RIGHT.0, 0),
        Act::Start => move_key(host, VK_HOME.0, VK_CONTROL.0),
        Act::End => move_key(host, VK_END.0, VK_CONTROL.0),
        Act::Delete => move_key(host, VK_DELETE.0, 0),
        Act::Select(n) => {
            let shift = VK_SHIFT.0;
            host.key_event(shift, false, &[shift]);
            for _ in 0..n {
                host.key_event(VK_LEFT.0, false, &[shift, VK_LEFT.0]);
                host.key_event(VK_LEFT.0, true, &[shift]);
            }
            host.key_event(shift, true, &[]);
        }
        Act::Click(percent) => {
            let all = host.text(0).replace("\r\n", "\r").encode_utf16().count();
            let at = all * usize::from(percent) / 100;
            select(host, at, at);
        }
        Act::Away => {
            host.switch_to(1);
            host.switch_to(0);
        }
        Act::Caps => CAPS.set(!CAPS.get()),
    }
}

/// Chạy một dãy từ đầu. Trả về chữ mong đợi và chữ thấy được.
fn type_out(host: &mut Host, there: &str, acts: &[Act]) -> (String, String) {
    CAPS.set(false);
    if there.is_empty() {
        host.reset();
    } else {
        fill(host, there, None);
    }
    let mut engine = std::mem::take(&mut host.taught);
    engine.reset();
    engine.forget_sentence();
    let mut place = Place::new(engine, there, false);
    // Tìm gốc: in chữ trong ô sau từng phím.
    let steps = std::env::var_os("PHIMMOC_TUNG_BUOC").is_some();
    for &act in acts {
        place.act(act);
        perform(host, act);
        if steps {
            let (want, got) = (place.text(), host.text(0).replace("\r\n", "\r"));
            let tail = |t: &str| t.chars().skip(there.chars().count()).collect::<String>();
            let same = if want == got { "đúng" } else { "KHÁC" };
            println!("         {} {same} {:?}", written(&[act]), tail(&got));
        }
    }
    CAPS.set(false);
    set_held(&[]);
    let want = place.text();
    host.taught = std::mem::take(&mut place.model.engine);
    (want, host.text(0).replace("\r\n", "\r"))
}

/// Dòng báo nhóm này dừng ở lượt nào.
pub(crate) const STOPPED: &str = "[rộng] dừng ở lượt ";
/// Biến môi trường chọn vài ca của một lượt, và dòng báo mấy ca ấy vẫn sai.
pub(crate) const ONLY: &str = "PHIMMOC_RONG_CA";
pub(crate) const STILL: &str = "[rộng] vẫn sai";

/// Chạy từ lượt `from`, dừng ở lượt đầu tiên có ca sai: từ đó bộ gõ và mô hình có thể đã nhớ khác nhau.
pub(crate) fn run(host: &mut Host, report: &mut Report, random: usize, seed: u64, from: usize) {
    const EACH: usize = 25;
    // Trước con trỏ đã có nhiều chữ hơn mức bộ gõ đọc lại.
    let long = "Hôm nay trời đẹp quá, cả nhà cùng đi chơi công viên rồi ghé ăn phở. ".repeat(3);
    // Tìm gốc: chỉ gõ vài ca của lượt ấy (`PHIMMOC_RONG_CA=3,17`), in ra từng ca.
    let only = std::env::var(ONLY).ok();
    let only: Option<Vec<usize>> =
        only.map(|list| list.split(',').filter_map(|n| n.parse().ok()).collect());
    'rounds: for round in from..random.div_ceil(EACH) {
        // Mỗi lượt một hạt giống, để chạy lại được từ lượt bất kỳ.
        let mut rng =
            Rng((seed.rotate_left(43) ^ (round as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)) | 1);
        let options = if round == 0 {
            Options::default()
        } else {
            random_options(&mut rng)
        };
        let name = format!(
            "rộng: {:?}{}{}{}{}{}",
            options.input_method,
            if options.tone_style == ToneStyle::Old {
                ", dấu kiểu cũ"
            } else {
                ""
            },
            if options.spell_check {
                ""
            } else {
                ", không kiểm tra chính tả"
            },
            if options.fix_spelling {
                ""
            } else {
                ", không sửa chính tả"
            },
            if options.bracket_vowels {
                ", ngoặc"
            } else {
                ""
            },
            if options.quick_consonants {
                ", phụ âm nhanh"
            } else {
                ""
            },
        );
        if !choose(host, report, &options) {
            report.check(&name, &[], "chọn được", "không");
            continue;
        }
        for case in 0..EACH {
            host.trust_test.set(case % 2 == 1);
            let words = 2 + rng.below(9);
            let habits = Habits {
                inside: true,
                moves: case % 5 != 0,
            };
            let acts = typist(&mut rng, &options, words, habits);
            let there = if case % 6 == 0 { long.as_str() } else { "" };
            if let Some(only) = &only {
                if !only.contains(&case) {
                    continue;
                }
                println!("       ca {case}: {}", written(&acts));
            }
            let (mut want, mut got) = type_out(host, there, &acts);
            // Cửa sổ khác giành tiền cảnh giữa chừng thì phím không tới bộ gõ: gõ lại cả dãy.
            for _ in 0..3 {
                if want == got || !stolen() {
                    break;
                }
                wait_pumping(1500);
                (want, got) = type_out(host, there, &acts);
            }
            if want != got && only.is_some() {
                println!("{STILL}");
                report.failed += 1;
                break 'rounds;
            }
            if want != got {
                // Ngắn lại tới mức còn sai, để dễ tìm gốc.
                let short = shorten(host, there, &acts);
                println!("     [{name}] dãy đầy đủ: {}", written(&acts));
                println!("       mong đợi: {want:?}\n       thực tế : {got:?}");
                let (want, got) = type_out(host, there, &short);
                if want == got {
                    println!("       gõ lại dãy này thì đúng: lỗi cần cả những ca trước");
                    report.failed += 1;
                }
                let mark = if there.is_empty() {
                    ""
                } else {
                    "(sau đoạn dài) "
                };
                if want != got {
                    report.check_text(&name, &format!("{mark}{}", written(&short)), &want, &got);
                }
                println!("{STOPPED}{round},{case}");
                break 'rounds;
            } else {
                report.passed += 1;
            }
        }
        if only.is_some() {
            break;
        }
    }
    host.trust_test.set(false);
    choose(host, report, &Options::default());
}

/// Bỏ bớt từng khúc mà vẫn sai.
fn shorten(host: &mut Host, there: &str, acts: &[Act]) -> Vec<Act> {
    let mut best = acts.to_vec();
    let mut piece = best.len() / 2;
    let mut tries = 0;
    while piece > 0 && tries < 250 {
        let mut at = 0;
        let mut cut = false;
        while at < best.len() && tries < 250 {
            let mut fewer = best.clone();
            fewer.drain(at..(at + piece).min(best.len()));
            tries += 1;
            let (want, got) = type_out(host, there, &fewer);
            if want != got && !stolen() {
                best = fewer;
                cut = true;
            } else {
                at += piece;
            }
        }
        if !cut || piece > 1 {
            piece /= 2;
        }
    }
    best
}

/// In `count` dãy phím và chữ mong đợi, ngăn bằng Tab, mỗi dãy một dòng. Chỉ giữ dãy mà ô cho đọc lại chữ và ô không cho
/// (IMM32) phải ra như nhau.
pub(crate) fn print_cases(count: usize, seed: u64, method: InputMethod) -> ExitCode {
    let options = Options {
        input_method: method,
        ..Options::default()
    };
    let mut rng = Rng(seed.rotate_left(43) | 1);
    let (mut reads, mut blind) = (Engine::new(options.clone()), Engine::new(options.clone()));
    blind.set_final(true);
    let mut printed = 0;
    for turn in 0.. {
        if printed >= count || turn > count * 50 {
            break;
        }
        let words = 2 + rng.below(8);
        let habits = Habits {
            inside: false,
            moves: turn % 2 == 0,
        };
        let acts = typist(&mut rng, &options, words, habits);
        // Delete và phím trong dấu nháy thì `type-window` không có; hai lần đổi V/E gần nhau là chữa câu.
        let toggles = acts
            .iter()
            .filter(|a| **a == Act::Type(Key::Toggle))
            .count();
        let odd = acts
            .iter()
            .any(|a| matches!(a, Act::Delete | Act::Select(_)));
        if odd || toggles > 2 || near_toggles(&acts) {
            continue;
        }
        let mut results = Vec::new();
        for (engine, blind) in [(&mut reads, false), (&mut blind, true)] {
            let mut engine = engine.clone();
            engine.reset();
            engine.forget_sentence();
            let mut place = Place::new(engine, "", blind);
            for &act in &acts {
                place.act(act);
            }
            let text = place.text();
            // Ở cửa sổ dòng lệnh, bài thử bấm Enter để đọc chữ: Enter cũng kết thúc từ cuối, nên không được sửa gì nữa.
            let engine = place.model.engine.clone();
            place.act(Act::Type(Key::Char('\r')));
            let ended = place.text();
            let same = ended.replace('\r', "") == text.replace('\r', "");
            results.push((if same { text } else { String::new() }, engine));
        }
        let (Some((other, far)), Some((text, near))) = (results.pop(), results.pop()) else {
            continue;
        };
        if other != text || text.is_empty() {
            continue;
        }
        (reads, blind) = (near, far);
        println!("{}\t{}", written(&acts), text.replace('\r', "⏎"));
        printed += 1;
    }
    ExitCode::SUCCESS
}

/// Giữa hai lần đổi V/E có ít hơn hai dấu cách.
fn near_toggles(acts: &[Act]) -> bool {
    let at: Vec<usize> = (0..acts.len())
        .filter(|&i| acts[i] == Act::Type(Key::Toggle))
        .collect();
    at.windows(2).any(|pair| {
        let between = &acts[pair[0]..pair[1]];
        between
            .iter()
            .filter(|a| **a == Act::Type(Key::Char(' ')))
            .count()
            < 2
    })
}
