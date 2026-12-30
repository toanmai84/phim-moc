//! Âm tiết có thật trong tiếng Việt.
//!
//! [`syllable::is_valid`] chỉ biết luật ghép vần, nên "ghân", "mớc", "pỉa" cũng đúng vần dù không chữ nào
//! có thật: đó là Ghana, Moscow, Pisa. Bảng dưới đây ghi các âm tiết đã gặp trong văn bản tiếng Việt công
//! khai (đếm trên hơn 20 triệu chữ của Wikipedia và Wikisource) hoặc có trong Wiktionary tiếng Việt, thêm từ
//! tượng thanh, tiếng địa phương và chữ hay dùng khi trò chuyện; bớt những âm tiết hiếm trùng phím với tên
//! nước ngoài (Pisa, Rosa).

use std::collections::HashMap;
use std::sync::OnceLock;

use crate::syllable::{self, Letter, Mark, Tone, Word};

/// Các vần, theo thứ tự của các cột trong [`ROWS`].
const RIMES: &str = "\
    a ac ach am an ang anh ap at ă ăc ăch ăm ăn ăng ănh \
    ăp ăt â âc âch âm ân âng ânh âp ât e ec ech em en \
    eng enh ep et ê êc êch êm ên êng ênh êp êt i ic ich \
    im in ing inh ip it o oc och om on ong onh op ot ô \
    ôc ôch ôm ôn ông ônh ôp ôt ơ ơc ơm ơn ơng ơp ơt u \
    uc um un ung unh up ut ư ưc ưch ưm ưn ưng ưnh ưt y \
    ych ynh yt ai ain ao aoc au aut ay âu ây eo eon êu ia \
    ian iê iêc iêm iên iêng iêp iêt iu oa oac oach oam oan oang oanh \
    oap oat oăc oăch oăm oăn oăng oăt oe oen oet oi ôi ôing ơi oo \
    ooc oon oong ua uach uam uan uang uâ uâc uâm uân uâng uât uê uêch \
    uên uênh uêt ui uinh uô uôc uôm uôn uông uôp uôt uơ uơc uơm uơn \
    uơng uơt ưa ưang ưi ươ ươc ươch ươm ươn ương ươnh ươp ươt ưu uy \
    uych uynh uyt yêm yên yêng yêt iêu yêu oai oay oeo uây uôi ươi ươu \
    uya uyê uyêch uyên uyêt uyu";

/// Mỗi phụ âm đầu một hàng, mỗi vần một ký tự: `'0'` cộng 1, 2, 4, 8, 16, 32 cho từng dấu thanh có thật,
/// theo thứ tự ngang, huyền, sắc, hỏi, ngã, nặng.
const ROWS: &[(&str, &str)] = &[
    (
        "",
        r"oUTM5=O4U1U0I1?0559Q0oOS0U5oT0==00UUo1U511CT4o0T=_0K1UoU0K;O0TToU17kO1TToUE5[4ToT?;O0UUoU000O10o400_0?4107O_o03I0001114083TT2m37PTP01:9T_00n?4g0404n0000000=0T=0004n0102=M0P140004U010U05Co0449=T>4m==41M]0P9171000940",
    ),
    (
        "b",
        r"oTUFoo_4T0U0k_o0TT1T0ooO0TUo40:o<0TTo0P0_1S4To0T>Q0oTUoT0K_o0TToT03oo0TToTSo1TT_TZ>o0TTUU008?0TE000o0oP^0Oooo0c_00T5o=0Wn000000000000000000N_0O0005n00000P2;1000000V02QR330T040000o0005P77?040M00040000o00000o95000000",
    ),
    (
        "c",
        r"oTTooooTT0T0Woo0TT140ooI0UT100000000000000000000000000oT0S_o0TToT0W__0TTo0ee1PToT_No0UToT000M040000o0_0_0WoWQ001000000000000000000000000000oo0O040TO0000000W0000104n00U@Wg000000;0o0J0T020o040o00000000000000\O0000:00",
    ),
    (
        "ch",
        r"oTT____TT1U0goo0TT1T0oo80TTo00Og40TTgPTaQ0oTTo0T?O0OUToT0JZO04To40K_?2TTo0?W0TToToOO0PTOT005o040000o0oPW0oo__0Uk04U7_WTTfNT026_P00000004^:Tno0_0002700000P0IST4P4T0g00T53S0T000010O080T020O0PPY>0000000o0f000o80000o40",
    ),
    (
        "d",
        r"oTTnooOTT1U0g_o0TT140ooQ0TTo40W700TTo001_03PTo0T6G0oTToT0>Wo00TkT03Wg0PTo0]o1TToTV6o04ToT000o0T`000o0_P^0ooo_0bj00Tgo7TTVT000n0300000000000oo0W0002g0000000I0PP0020n00TP330P00011Po000T425o00PlQ0000000o00000Mn0000UP0",
    ),
    (
        "đ",
        r"oUTooooTU1U0ggo0TU100gk_0TUO405W10TTo0TW?0K0TO0T130o5ToT0?W_00ToTP7Wo0TUoPO_UTToT7go0UTOW000o040000o0oPW0oooO0?o00Too5PTW\400o:30T000000000_o0W000:O0000000000000:0o00T8A50T0P00205000U4P2S0000A4000000o06000mV0000000",
    ),
    (
        "g",
        r"oTTQW3_TT0T0WWW0TT040o700TP4000Q000T0004P020Po042202TTk401VX0TTKT07130TTK46S00PgP02204T300006000000o0V460ogoT000000000000400000000000000000^W0j00022000000000000000j00T0020P000000B0H000SRc000010000000000000880000000",
    ),
    (
        "gh",
        r"000000000000000000000000000o0043004TW0T010:0T30P24070T000000000200000000004000000000000000000000000000000000P000004120040000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    ),
    (
        "gi",
        r"oT0ooo;4T0T0cfW0PT040gg82TTN406000T474PWS720T000000000oT00Vo04TkT003W0TTO0Tn00POTV76044kT00000T0000o0_0Z0nWo]0i0000000000400010000000010200no0?0000b000000004000000n00P00400000010m0004000g000000000000000000@00000000",
    ),
    (
        "h",
        r"oVTooooTU0T0?OO044050kUD0T4oT0KWT0TToPT2o0K4Uo0T@90O55_T0O;o0UUoT0KkO2TTo0V?4UToVf;?0TToT020O00O000o0oPV0moo_0<9000oo7TT?oTP0oO^0TUP5:C4S9TOo0o0400>000000Q554W4P5T^01P24404100J907080T0WBO00PiOT740000o0n400:91000oU0",
    ),
    (
        "k",
        r"?440P2800000000004000620040oT0OW90TTo0T671g4To0T?V0oTT40003Q00450001Q00T3010000A002F000<T000000o000=0400023Qo03[004ooOTTD000000000000000000000100008000000000000010000400000000000800000002040400000000o00000400000000",
    ),
    (
        "kh",
        r"oT4M?]=TT1T0=MM044040]O40TTOP047204T_00000Y00o0T020I0T?40W2>00TM400MO1P47006040oT5@?00Po0004V000000=0o440Mm8?0;^004=OI44^?T40M=90T40S544O24L=0I0000?0000000I1494010000001500040000V0004011a004504;0000070?4;5804114=4X",
    ),
    (
        "l",
        r"oTTooooTT0T0_oo0TT140ooA0UTo40oo?0TUk0T4?0k0TW0T[30oTToT0ooo0TToT0__k0TTo0k_1UToTnno0TToT000o04g000o0o4_0__oo0oW00Too_TT_OP00Wn00T00013460Too0o000:n0000000]0P00000o00TQ7O0T0000Q0o000T0WSo00Tgm0440000o0R0000N0000U00",
    ),
    (
        "m",
        r"oTU<oooPT4TP5oW00U000oo;0TUo406720TTo04B?0W0To0TLo0o4ToT0Noo0TToT023W00Uo06]240oTL_n0TT3T004;0To000o0oPG0oooo06m00P0oo0T>000000000000000000oo0W0400W000000051000000o000BUO04000P00m020400WW04T500000000O00000o7D000000",
    ),
    (
        "n",
        r"oTT__oWTT0T0_Wg040040gfe0TT_005V00TUk00UW01T4o0T150W4ToT0?mW04Uo40SQO0TTo0A0544UT61G044iT000W048000o0oT60oeoO05I014SoBTTUR000H000P000000400oo050000I000000000000000f00T4410T040000M000U02070P0aP0000000m00000704000000",
    ),
    (
        "ng",
        r"kTT6WG^4T0T0oWH0PT040ooH0TT00000000P200000000h0P000000nT0n_n04ToT0:oK0PTo0c50T4oTX:?0PToP020K0T0000o0_P60?o_200@000Q10P00iTTRa8X4PT00:BT484Fc0k0000P00000000001T00PJ00003000000100o0J0T029j0041S004000000^\^[S_0000kP8",
    ),
    (
        "ngh",
        r"00P000>00000000000000000000W000e000Tk0T0\8KPTo0P8:0i0P000000000000000000000000000000000000000000000000000000n0oL00Pkg1QPX000000000000000000000000000000000000000000000000000000000000000000000000000000100060000000000",
    ),
    (
        "nh",
        r"oT4_og_TT0T0Woo04T140oo90TUo00_W00TTI0T0Q00PPo044g0:TToT0NlN04TM40;]S00ToP7O04TmT4No00To400AoAU0000o0gP_0n_oo0o400Tmc0TTV60020V0000000007:TlW0;0000T0000000R20T0000Z004U2004000000R000P000g000@P0000000O02400400000I00",
    ),
    (
        "p",
        r"_T00<204404002100004000000084000100000000010030405000470000P015100011004300010070004000000000000000200000010000P0000020000000000000000000000000000PP000000000000000000P00000000000@00000000000000000000000000010000000",
    ),
    (
        "ph",
        r"_TTRo[3UT0T015[0TT200Jo00TT3T003604TW0T0A0R4To0T520N007T022o00T?T033k044?00M004oT57o0PT1400230T0000O07010<J=60NV0004W10TP4000000000000000002M0?00000000000000000000Z00P20100040010TP00U00Ek00P@00000000]0000010P000000",
    ),
    (
        "qu",
        r"oTT2OoW0T0T0W_[0TT9500o:00TO400W00PTU0P0U020To0000060TR000000000U0040000O00;8040000000004003000o4>To0V0W0o0o_0200000300040000000000000000000P0400000000000000000000000000000000000000000000000000000o0T400000000000000",
    ),
    (
        "r",
        r"oTTWoooUT4T0WW_0TT100ogR0TUOT02700TTo041W03TTo0TU`0[TToT0nW_00ToT0Q_o1TTo0_o0T4OTVOo0TTKT000[0T0000o0o0?0oSo_0_k00T223TTV00000200P00000000Poo0S0000j000000000P10000n004P0c0T0P0000o000T46W700T000000000g00000noQ000000",
    ),
    (
        "s",
        r"oTT_oo?TT1U4UOO0TT140oo00TTO405?804To0T0?0;TTo0T1?0?TT_T0V7G00ToT02W?0TTo07?044_TWUO0TToT002o0TI000o0o470Mo_^05X004II;T4;DP00TZ00T00010000PO;0m0400i000010010410000?00001704000000M000T002_00TM500T000050f400590000N40",
    ),
    (
        "t",
        r"oTT__oWTT0U07Wg04T1T0_o30TUOT07O00TTo04135KP4o0T?o0o4ToT0O2Z0UToT01Oo04U_48]2T4oToH_0TTo5000;04o000o0_4V0?_?_07M00TWoOTUnoT00OW40400000473To_070402=0000000g2TTT22Tn00T0330T0000]0_R00T034o0TTio0040000o0V400N=2000OT0",
    ),
    (
        "th",
        r"oTTO?OoTU0T4o7o04T440oo32UTO002S00T4o04;Y0944o0T460o4ToT0;9G04ToT03o]0TTo05710ToT:2o0PToU000G0P0000O0o4=0O?__0;>004o_ST]_o400NL00T00014T000OO070002;0000X00o0T=0000_00UPG:0TH400S0O120T00Bo00TDn0800000o0^000040010740",
    ),
    (
        "tr",
        r"oTTn^oWTT0T47S704T0P0oo50TTo006B000Tk0P0=0U0To0T000o0T_T0Fj_00ToT0QW_004o0RW04T_TV2o00ToP000?000000o0_0;0Z?;_0W^00P9oSTTf00002000000000000P^o0W0000P000000090T00000b000023040400:01020U002o00P>_0000P00_00000R00000_40",
    ),
    (
        "v",
        r"oTTRoonTT0T02_O04T3P0Wo30TTO40Po000T_0T0P090To04PU0o0ToT02?k0PTO4007?004o00:10ToT@Sk00TST000k04`000o0V400o>oo07>00U1o7PU4200000000000000000_W0_0P023000000000000000300T0A10T000010b000P40c_00T100000000000000620000000",
    ),
    (
        "x",
        r"oVT^47?4TQT07?K044040k<00T4O405?:0TTo0T190;TTo0T5]0O4TmT060G0T4oT0?_?0T4?07=0TToTW0?0TToT000?004000>0o0R0O?[^0SM00T9O?44^OPP2S:20T00050021T?=0?0400?0000000944?0020_000P4?040000509000T000O000060040000O0:500U00000G40",
    ),
];

/// Âm tiết này có trong bảng. Chữ có phụ âm đầu ngoài chính tả ("zậy") thì coi như có thật.
pub(crate) fn is_real(word: &Word) -> bool {
    let letters = &word.letters;
    // "viêt": vần đóng bằng c, ch, p, t mà chưa có thanh là quên dấu, tính như đã có.
    let forgotten = word.tone == Tone::None
        && matches!(letters.last(), Some(l) if matches!(l.base, 'c' | 'p' | 't'))
        || letters.ends_with(&[Letter::from_key('c'), Letter::from_key('h')]);
    let wanted = if forgotten {
        1 << Tone::Acute as u8 | 1 << Tone::Dot as u8
    } else {
        1 << word.tone as u8
    };
    tones(word).is_none_or(|t| t & wanted != 0)
}

/// Đúng âm tiết này, kể cả thanh, có trong bảng.
pub(crate) fn is_attested(word: &Word) -> bool {
    tones(word).is_some_and(|t| t & 1 << word.tone as u8 != 0)
}

/// Thêm mũ, móc, trăng vào các chữ này thì có ra được âm tiết có thật mang thanh này không.
pub(crate) fn is_real_with_marks(keys: &[char], tone: Tone) -> bool {
    let mut words = vec![Vec::new()];
    for &key in keys {
        let letter = Letter::from_key(key);
        let marks: &[Mark] = match letter.base {
            'a' => &[Mark::None, Mark::Hat, Mark::Breve],
            'e' => &[Mark::None, Mark::Hat],
            'o' => &[Mark::None, Mark::Hat, Mark::Horn],
            'u' => &[Mark::None, Mark::Horn],
            _ => &[Mark::None],
        };
        words = words
            .iter()
            .flat_map(|word: &Vec<Letter>| {
                marks.iter().map(|&mark| {
                    let mut word = word.clone();
                    word.push(Letter { mark, ..letter });
                    word
                })
            })
            .take(MAX_VARIANTS)
            .collect();
    }
    words
        .into_iter()
        .any(|letters| is_attested(&Word { letters, tone }))
}

/// Một âm tiết có nhiều nhất ba nguyên âm.
const MAX_VARIANTS: usize = 27;

/// Có chữ nào mang vần này không, với phụ âm đầu nào cũng được: "iet", "uan", "enh" thì không.
pub(crate) fn has_rime(word: &Word) -> bool {
    static USED: OnceLock<Vec<bool>> = OnceLock::new();
    let used = USED.get_or_init(|| {
        let taken = |column| {
            ROWS.iter()
                .any(|(_, row)| tones_at(row, Some(column)).is_some_and(|t| t != 0))
        };
        (0..RIMES.split(' ').count()).map(taken).collect()
    });
    let mut letters = word.letters.clone();
    syllable::settle(&mut letters);
    column(&letters).is_some_and(|column| used[column])
}

/// Cột của vần này trong [`RIMES`].
fn column(letters: &[Letter]) -> Option<usize> {
    static COLUMNS: OnceLock<HashMap<&str, usize>> = OnceLock::new();
    let columns = COLUMNS.get_or_init(|| RIMES.split(' ').zip(0..).collect());
    columns.get(rime(letters).as_str()).copied()
}

fn tones_at(row: &str, column: Option<usize>) -> Option<u8> {
    Some(row.as_bytes().get(column?)? - b'0')
}

/// Các chữ từ nguyên âm đầu tiên, không kể thanh.
fn rime(letters: &[Letter]) -> String {
    let (start, _) = syllable::split(letters);
    letters[start..]
        .iter()
        .map(|l| syllable::vowel_char(l.base, l.mark, Tone::None))
        .collect()
}

/// Các thanh đi được với phụ âm đầu và vần của từ này. `None`: phụ âm đầu ngoài bảng.
fn tones(word: &Word) -> Option<u8> {
    let mut letters = word.letters.clone();
    syllable::settle(&mut letters);
    let (start, _) = syllable::split(&letters);
    let initial: String = letters[..start]
        .iter()
        .map(|l| if l.mark == Mark::Stroke { 'đ' } else { l.base })
        .collect();
    let (_, row) = ROWS.iter().find(|(i, _)| *i == initial)?;
    Some(tones_at(row, column(&letters)).unwrap_or(0))
}

/// Mọi chữ có trong bảng, dấu thanh đặt kiểu mới.
#[cfg(test)]
pub(crate) fn all() -> Vec<String> {
    use Tone::{Acute, Dot, Grave, Hook, None, Tilde};
    const EACH: [Tone; 6] = [None, Grave, Acute, Hook, Tilde, Dot];
    let mut all = vec![];
    for (initial, row) in ROWS {
        for (rime, tones) in RIMES.split(' ').zip(row.bytes()) {
            let there = |t: &Tone| (tones - b'0') & 1 << *t as u8 != 0;
            for tone in EACH.into_iter().filter(there) {
                let letters = format!("{initial}{rime}")
                    .chars()
                    .map(|c| {
                        let (base, mark, _) = syllable::take_apart(c);
                        let mut letter = Letter::from_key(base);
                        letter.mark = mark;
                        letter
                    })
                    .collect();
                let word = Word { letters, tone };
                all.push(syllable::render(&word, crate::ToneStyle::Modern));
            }
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Options, convert};

    #[test]
    fn every_row_has_a_column_for_each_rime() {
        let columns = RIMES.split(' ').count();
        for (initial, row) in ROWS {
            assert_eq!(row.len(), columns, "{initial}");
            assert!(
                row.bytes().all(|b| (b'0'..b'0' + 64).contains(&b)),
                "{initial}"
            );
        }
    }

    fn check(cases: &[(&str, &str)]) {
        for (keys, text) in cases {
            let got = convert(&format!("{keys} "), &Options::default());
            assert_eq!(got.trim_end(), *text, "{keys}");
        }
    }

    /// Bảng thiếu chữ nào thì gõ nó theo thứ tự lạ sẽ bị trả lại nguyên phím. Ở đây dấu gõ ngay sau nguyên
    /// âm đầu hoặc dồn ra cuối từ, là cách ít gặp nhất mà vẫn có người gõ.
    #[test]
    fn real_words_may_be_typed_in_any_order() {
        check(&[
            ("mija", "mịa"),
            ("khija", "khịa"),
            ("quajo", "quạo"),
            ("ngoerm", "ngoẻm"),
            ("hejo", "hẹo"),
            ("hero", "hẻo"),
            ("teesu", "tếu"),
            ("vietje", "việt"),
            ("viete", "viêt"),
            ("congo", "công"),
            ("nhieufe", "nhiều"),
            ("chufa", "chùa"),
            ("cuarw", "cửa"),
            ("hojio", "hội"),
            ("ddejpp", "đẹpp"),
            ("towsii", "tớii"),
            // Chữ có trong từ điển mà ít gặp trong sách báo.
            ("vosngo", "vống"),
            ("bisa", "bía"),
            ("hoxngo", "hỗng"),
            ("chueejch", "chuệch"),
            ("chuejche", "chuệch"),
            ("khufa", "khùa"),
        ]);
    }

    #[test]
    fn foreign_names_keep_their_letters() {
        for word in [
            "Ghana", "Moscow", "Pisa", "Parma", "Rosa", "Corsair", "Karma", "Vietjet", "VietJet",
            "Nauru", "NASA", "peso", "trojan", "hangar", "gara", "meme", "karst", "Susan",
        ] {
            check(&[(word, word)]);
        }
    }

    /// Gõ theo thứ tự thường thì chữ không có thật vẫn để nguyên: người dùng cố ý.
    #[test]
    fn made_up_words_typed_the_usual_way_stay() {
        check(&[("piar", "pỉa"), ("coats", "coats"), ("roas", "roá")]);
    }
}
