//! Âm tiết có thật trong tiếng Việt.
//!
//! [`syllable::is_valid`] chỉ biết luật ghép vần, nên "ghân", "mớc", "pỉa" cũng đúng vần dù không chữ nào
//! có thật: đó là Ghana, Moscow, Pisa. Bảng dưới đây ghi các âm tiết đã gặp trong văn bản tiếng Việt công
//! khai (đếm trên hơn 20 triệu chữ của Wikipedia và Wikisource), thêm từ tượng thanh, tiếng địa phương và
//! chữ hay dùng khi trò chuyện.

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
        r"oUTM5=M4U1U0I1?055910oO10U5_T0==00U5O1U511A44O0T==031U_U09;O0TTO517KO1TToUA5[04oT?;O0UUWU100O10O400_1?4115O_o03I1001114003TP2m35PTP01:8T]00n?4G0400n0020000=0T=0004n0100=M0P140004U010U05Co0441=P80m=841M]0P9171000900",
    ),
    (
        "b",
        r"oTU6oo_4T0U0[?o04T1T0oo30TUo408o00TTo0P0_1S4To0T>Q0oTUoT0A__04ToT03oo0TToTSm044WTZ>o04TUU008?0TE000o0oPV0O_oo0S[00T4o=0Wn000000000000000000>_0O0001n00800P2;1000000V02QR330T040000O0005P777800I00040000o00000k95000000",
    ),
    (
        "c",
        r"oTTooooTT0T0Woo0TT140ooA0UT100000000000000000000000000oT0S_o0TToT0W__0TTo0a110PoT_>oBUToT000E040000O0_0_0W_WQ001000000000000000000000000000om0O000TO0000000W0000104n00U0Wg000000;0m0J0T020g040o00000000000000\N0000:00",
    ),
    (
        "ch",
        r"oTT____TT1U0Woo0TT1T0oo00TTo00?g404TgPTaQ0m4To0T7O0OUToT0:RO44To40K_?2PTo0?W0TToTo7O0PTOT005o000000o0oPW0oo__0Uk04U7_744f>P006_P00000004^2T^o0_00007008P0P0ISP40440g00T53S0T000010O080T020O00P0:0000000o0`000o80000o40",
    ),
    (
        "d",
        r"oTPnooOTT1U0gW_0TT140ooQ0TTo003700TTo001_03PTo0T672oTToTP>Wo00TkT03WW00To0]o1TToTV6o24ToT000o0T`000o0_PR0ooo_0Bj00Tgo7TTVP000n0300000000000oo0W1000g0000000I0PP0020n004P130P00011Po000T425o00PHQ0000000o00000Mn0000UP0",
    ),
    (
        "đ",
        r"oUTooooTU1U0geo0TU100gk>0TUO405700TTo0TW?0K0TO0T110o4ToTP?7_00ToTP7Wo0TUoPK_U4PoT7Wo4TTCW000o040000o0oPW0oooO0?o00Too5PTW\000o:30P000000000^o0W0008K000000000000000o00T8150T0P0020500PU4P2S000010000000o06000M60000000",
    ),
    (
        "g",
        r"oTTQW3_TT0T0WVW0TT040o700TP4000Q000T0004P0000o442202TTK401VX0TTKT07130TTK06R000SP02204T300002000000O0V460ogoT000000000000400000000000000000^W0j00022010000000000000j00T00200001000B0H0003RS000010000000000000880000000",
    ),
    (
        "gh",
        r"000000000000000000000000000o0041004T70T010:0430P240304000000000200000000004000000000000000000000000000000000P000004120040000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    ),
    (
        "gi",
        r"oT0ooo34T0T0aVS00T040gg00TTN402000T4740US720T000000000_T00Rg04PKT003W04TK0Pn000OTR16044kT00000T0000o0_0R0nWo]0I0000000000400010000000000000nf070000`000000004000000^00P00000000010m0004000g000000000000000000000000000",
    ),
    (
        "h",
        r"oVTooooTU0T07OO044050kU@0T4_4PKW40TToP42o0K4Uo2T010O55_TPO;o0UUoT0Kk?2TTo0V?4UToV63?0TToT000O00O000o0oPV0M_o_0<9000oo3TT;oTP0oK^0TUP52C4S94Oo0o0400:P04200Q554W0P1T^21P24400100J906000T07BO00PiOP740000o0j400:91000oU0",
    ),
    (
        "k",
        r"?440P2800000000004000620040O40OW90TTo0T670S4To0T741oTT40003Q00050001Q00T3010000A002F000<T000000o000=0400023Qo03[004ooOTTD000000000000000000000000008000000000000000000400040000000800000002040400000000o00000400000000",
    ),
    (
        "kh",
        r"OT4M?]=TT1T09MM044040]O40TTKP003004T_00000Y00o0T000I0T?40W2>000M400MO1P43002040W45@;00PO00044000000=0o440MM8703V004=OI44P=440M=90440R544O04L=0I0000=0000000I149401000000150004000060004001Q00450010000050?435804114=4X",
    ),
    (
        "l",
        r"oTTooooTT0T0?oo0TT140ooA0TTo40oo;PTUk0T4?0[0TW0T[30oT4oT0ooo0TToT0?_k0TTo0h_0UPoTfVo0TToT000k04W000o0o4?0__oo4?W00Too_TTUO000Wl00T00000460Too0o000:n00P0000Y0P00000o00TP7?0T0000Q0o000T0WSk00Tgm0040000o0R0000N0000T00",
    ),
    (
        "m",
        r"oTU<oooPT4TP5oWX0U000oo:0TUo406700TTg042?0W0To0TLo2o4ToT0Noo0TToT023W00Uo04]200oTL_N00T1T00030To000o0oPG0oooo06m00P0oo0T>000000000000000000oo0W04107000000051000000o000@UO04000P00i020400VW04T100000000O00000o7@000000",
    ),
    (
        "n",
        r"oT4W_oSTT0T0WWg040040gVE0TT_005600TUk00UW01T4O0T150W4ToT0=mW04Um40SQO0TTo0A0544QT61G044IT000W048000o0oT60oeOO05I014SkBT4UR000@000P000000400oo0500001000000000000000F0040410T040000M000U02070P0`P0000000m00000704000000",
    ),
    (
        "ng",
        r"kTT6WG^4T0T0mWH0PT040oo80TT000000000200000000h0P000000nT0>Wn04TmT0:oK00To0P40T4kTX:30PToP020K0T0000o0_P20?o_200@000Q10P00iPTRa0X0PT0020T484Fc0k0000P00000000001P00PJ00003000000100o0J0T029j0041S004000000^<^XS_0000kP8",
    ),
    (
        "ngh",
        r"00P000>00000000000000000000W000e000Tk0T0\8KP4oPP020i0P000000000000000000000000000000000000000000000000000000j0ML00Pkg1QPX000000000000000000000000000000000000000000000000000000000000000000000000000000100060000000000",
    ),
    (
        "nh",
        r"oT4_og_TT0T0Woo04T140oo80TUo00SQ00TTA0T0Q00PPo044W0:TToT0N\>04TM40;\S00ToP7O04TmT4NO00To400AOAU0000o0gP?0n_ko0O400TmS0TPV60020V00000000038TLW0;000040000000R20T0000Z004T0004000000P000P000g0000P0000000O02000400000H00",
    ),
    (
        "p",
        r"?T00<20040400210000000000000400011000000001003040500003000000151000110041000000700040000000000000002000000000000000002000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    ),
    (
        "ph",
        r"_TTRo[3UT0T015;00T200Jo00TT34003604TU0401004To0T528N007T022O00T?T003k044?00E004oT57_00T140023040000O07010<J=60NV0004W10TP4000000000000000000M0?00000000000000000000Z000001000400104P00U00Ek000000000000=00000100000000",
    ),
    (
        "qu",
        r"oTT2OoW0T0T0VWY0TT9500o:00TO400W000TU0005000To0000060TR000000000U0040000O0030000000000004003000o0>4o0R0U0o0o_0000000300040000000000000000000P0400000000000000000000000000000000000000000000000000000o0T400000000000000",
    ),
    (
        "r",
        r"oTTWoooUT4T0WW_0TT100oW20TUO402700TTo041W03TTo4T1P1[TToT0fW?00TkT0Q_o1TTo07k0P4OTVOo0TTKT000[0T0000o0o070oSo=0_k00T223PTV00000000P00000000Poo0S0000j000000000P00000n004P0c0T0P0000o000T46W700T000000000g00000joQ000000",
    ),
    (
        "s",
        r"oTTWoo?TT1U4UOO0TT144oo00T4O405=80447040?0;TTo1T1?074T_T065700ToT02U?0TTo07?044_TWUO0TToT000o0TI000o0o470=o_^05X004II;0434P00TZ00T00010000PO30m0000i000010010410000?00001704000000M000T002_00TI500T000050F400580000L40",
    ),
    (
        "t",
        r"oTT__oWTT0U07Wc04T1T0_o30TUO403A00TTo041359P4o0T?]8o4TOT0O2Z05ToT01Oo04U_48]244oTo8_0TTo5000;04o000o0_4V0?_?_05M00TWoOTUnoT00O740400000071To_070000=0040000G24T420Tn00T0330T0000]0RR00T010o040ho0040000o0V000L=2000OT0",
    ),
    (
        "th",
        r"oTTO??oTU044o7o04T440oo32UTO002S0044o04;Y0944oTT420o4ToT0;9G04TOT01]]0P4o015104oT20o0PToU000C0P0000O0o4=0O?__0;>004__ST]_O400NL00T00014T000OO070002;0008X00o0T50000_00UP1:0PH400S0O100T002o00T4n0800000o0\000000010340",
    ),
    (
        "tr",
        r"oTTn^oWTT0T47S704T0P0oo40TTo002B0004k0P0=0Q0Po0T000_0T_T02Z_00To40QW_004o00U00TWTR2o00TOP000?000000o0_030:?;_0WX00P9kS4TF00002000000000000PVo0S0000P000000090T00000b000023040400:01000U002o00P:[0000P00_00000R00000_40",
    ),
    (
        "v",
        r"oTTRoon4T0T02_O04T3P0Wo30TTO40Pm000T_000P090To040Q0o0ToT02?k0PTK40073004o00:10ToT@Sk00TST000k04`000o0V400o>oo07>00U1o7PU4200000000000000000_W0_0P023000000000000000300T0A10T000010b000P40c_00T100000000000000620000000",
    ),
    (
        "x",
        r"oVT^47?4TQT07?K044040k<00T0O405?80TTo0T090;TTo0T5=0O4TmT0607004oT0?U?0T4?075004oTW0=0TToT000?00400060o020O?[^01I2049??04^OP02S:00T00050021T==050400;0000000944;0020W00004?040000509000T000M000060040000M0:500U00000740",
    ),
];

/// Âm tiết này có trong bảng. Chữ có phụ âm đầu ngoài chính tả ("zậy") thì coi như có thật.
pub(crate) fn is_real(word: &Word) -> bool {
    let mut letters = word.letters.clone();
    syllable::settle(&mut letters);
    let (start, end) = syllable::split(&letters);
    let initial: String = letters[..start]
        .iter()
        .map(|l| if l.mark == Mark::Stroke { 'đ' } else { l.base })
        .collect();
    let Some((_, row)) = ROWS.iter().find(|(i, _)| *i == initial) else {
        return true;
    };
    let vowels = letters[start..end]
        .iter()
        .map(|l| syllable::vowel_char(l.base, l.mark, Tone::None));
    let rime: String = vowels
        .chain(letters[end..].iter().map(|l| l.base))
        .collect();
    let tones = RIMES
        .split(' ')
        .position(|r| r == rime)
        .and_then(|column| row.as_bytes().get(column));
    // "viêt": vần đóng bằng c, ch, p, t mà chưa có thanh là quên dấu, tính như đã có.
    let forgotten = word.tone == Tone::None
        && matches!(letters.last(), Some(l) if matches!(l.base, 'c' | 'p' | 't'))
        || letters.ends_with(&[Letter::from_key('c'), Letter::from_key('h')]);
    let wanted = if forgotten {
        1 << Tone::Acute as u8 | 1 << Tone::Dot as u8
    } else {
        1 << word.tone as u8
    };
    tones.is_some_and(|t| (t - b'0') & wanted != 0)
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
        check(&[
            ("ghaan", "ghân"),
            ("piar", "pỉa"),
            ("coats", "coats"),
            ("roas", "roá"),
        ]);
    }
}
