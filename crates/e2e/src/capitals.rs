//! Tự viết hoa đầu câu, ở cả V lẫn E.

use super::*;
use crate::rescue::fill;
use phimmoc_config::Output;
use phimmoc_engine::starts_sentence;
use windows::Win32::UI::TextServices::{IS_CHAT, IS_FILE_FILENAME, IS_SEARCH, IS_URL};

/// Phím gõ khi bắt đầu ở V, và chữ phải thấy. "⌫": xoá lùi; "⇄": đổi V/E; "✂": ứng dụng tự chốt chữ đang gõ.
const CASES: &[(&str, &str)] = &[
    ("xin chaof. hoom nay ddepj. ", "Xin chào. Hôm nay đẹp. "),
    ("ddepj quas! thaatj af? uwf ", "Đẹp quá! Thật à? Ừ "),
    ("moojt\rhai\r\rba ", "Một\rHai\r\rBa "),
    ("xong. (anh ", "Xong. (Anh "),
    // Từ mở đầu bằng phím dấu.
    ("wng. ddi ", "Ưng. Đi "),
    ("oong. aas ", "Ông. Ấ "),
    // Chữ viết tắt, địa chỉ, dấu ba chấm, dấu phẩy.
    (
        "owr TP. hues, cos v.v. cho em ",
        "Ở TP. huế, có v.v. cho em ",
    ),
    ("xem vi.du/a?b nhes ", "Xem vi.du/a?b nhé "),
    ("mail an@vi.vn. xong ", "Mail an@vi.vn. xong "),
    ("uwf... ddeer xem ", "Ừ... để xem "),
    ("C:\\tamj. xong ", "C:\\tạm. xong "),
    // Xoá lùi ngay sau chữ vừa viết hoa thì chữ thường trở lại, và ở đó thôi không viết hoa.
    ("a⌫nh. ", "anh. "),
    ("a⌫nh. ddi ", "anh. Đi "),
    ("w⌫ng ", "ưng "),
    ("d⌫di ", "đi "),
    ("a⌫⌫a ", "a "),
    ("a⌫⌫b, c dd. d ", "b, c đ. D "),
    ("a⌫⌫b, cos. d ", "b, có. D "),
    ("an⌫⌫c ", "C "),
    ("an⌫ ⌫s ", "Á "),
    // Người dùng tự giữ Shift thì như thường.
    ("Anh. Em. EM⌫ ", "Anh. Em. E "),
    // Sửa chính tả, trả lại từ tiếng Anh: vẫn giữ chữ hoa.
    (
        "suy nghir ky. nghix ngowi ddi ",
        "Suy nghĩ ky. Nghỉ ngơi đi ",
    ),
    ("suwr lys xong. suwr lys ", "Xử lý xong. Xử lý "),
    ("vietj. nhieuf nguoif ", "Việt. Nhiều người "),
    (
        "this option is new. this is ",
        "This option is new. This is ",
    ),
    ("office. password ", "Office. Password "),
    // Quay lại sửa từ đầu câu, ứng dụng chốt ngang.
    ("xong. Vieet ⌫j ", "Xong. Việt "),
    ("xong. vieet✂j ", "Xong. Việt "),
    // Gõ tắt theo chữ hoa.
    ("ko. ko bieets ", "Không. Không biết "),
    // Ở E, và đổi qua lại.
    (
        "⇄hello. how are you? fine! e.g. this, that. ",
        "Hello. How are you? Fine! E.g. this, that. ",
    ),
    ("⇄one\rtwo. (see) x.y ", "One\rTwo. (See) x.y "),
    ("⇄a⌫ dog. it ", "a dog. It "),
    ("⇄ok. a⌫⌫b, c. ", "Ok. b, c. "),
    ("⇄ok. ab⌫⌫c. ", "Ok. C. "),
    ("ddaay. ⇄then ⇄vaayj. ⇄ok ", "Đây. Then vậy. Ok "),
];

fn set(host: &mut Host, report: &mut Report, on: bool) -> bool {
    let saved = phimmoc_config::save(phimmoc_config::capitalize_setting(on));
    host.reset();
    saved.is_ok() && reload_settings(host, report)
}

fn keys_in(text: &str) -> Vec<Key> {
    let mut keys = parse_keys(text);
    for key in &mut keys {
        if *key == Key::Char('✂') {
            *key = Key::Cut;
        }
    }
    keys
}

fn type_all(host: &mut Host, keys: &[Key]) -> String {
    for &k in keys {
        host.press(k);
    }
    host.text(0).replace("\r\n", "\r")
}

pub(crate) fn run(host: &mut Host, report: &mut Report) {
    const NAME: &str = "viết hoa đầu câu";
    let _ = phimmoc_config::save_macro("ko", "không");
    if !set(host, report, true) {
        report.check(NAME, &[], "bật được", "không");
        return;
    }
    for trust in [false, true] {
        host.trust_test.set(trust);
        for (typed, want) in CASES {
            // Gõ lại y như cũ một chữ vừa bị sửa thì bộ gõ để yên chữ đó.
            if trust && typed.contains("nghix") {
                continue;
            }
            host.reset();
            let keys = keys_in(typed);
            let got = type_all(host, &keys);
            report.check(NAME, &keys, want, &got);
        }
    }
    host.trust_test.set(false);
    let _ = phimmoc_config::delete_macro("ko");
    host.reset();
    reload_settings(host, report);

    // Con trỏ đứng sau chữ có sẵn.
    for (there, want) in [
        ("Chữ cũ. ", "Đi "),
        ("chữ cũ ", "đi "),
        ("dòng trên\r", "Đi "),
        ("gồm: ", "đi "),
    ] {
        for (typed, want) in [
            ("ddi ", want.to_owned()),
            ("⇄ddi ", want.replace('Đ', "Dd").replace('đ', "dd")),
        ] {
            host.reset();
            fill(host, there, None);
            let keys = keys_in(typed);
            let got = type_all(host, &keys);
            let name = format!("{NAME}: sau {there:?}");
            report.check(&name, &keys, &format!("{there}{want}"), &got);
        }
    }

    // Ô để nhập địa chỉ, tên file, mật khẩu, tìm kiếm.
    let edit = host.edits[0];
    for (scope, vietnamese, english) in [
        (IS_CHAT, "Đi ", "Ddi "),
        (IS_URL, "đi ", "ddi "),
        (IS_SEARCH, "đi ", "ddi "),
        (IS_FILE_FILENAME, "đi ", "ddi "),
        (IS_EMAIL_SMTPEMAILADDRESS, "ddi ", "ddi "),
        (IS_LOGINNAME, "ddi ", "ddi "),
        (IS_PASSWORD, "ddi ", "ddi "),
        (IS_DEFAULT, "Đi ", "Ddi "),
    ] {
        let marked = unsafe { set_input_scope(edit, scope) };
        for (typed, want) in [("ddi ", vietnamese), ("⇄ddi ", english)] {
            host.reset();
            let keys = keys_in(typed);
            let got = type_all(host, &keys);
            report.check(
                &format!("{NAME}: ô {scope:?} {marked:?}"),
                &keys,
                want,
                &got,
            );
        }
    }

    // Ứng dụng bị loại, hoặc đang gõ thẳng.
    let app = own_exe_name();
    let keys = keys_in("xong. ddi ⇄ok. a ");
    for (name, on, output, want) in [
        ("loại ứng dụng", false, Output::Normal, "xong. đi ok. a "),
        ("ứng dụng gõ thẳng", true, Output::Direct, "xong. đi ok. a "),
        (
            "ứng dụng như thường",
            true,
            Output::Normal,
            "Xong. Đi ok. A ",
        ),
    ] {
        let saved = phimmoc_config::save_app_capitals(&app, on)
            .and_then(|()| phimmoc_config::save_app_output(&app, output));
        host.reset();
        reload_settings(host, report);
        host.reset();
        let got = type_all(host, &keys);
        report.check(&format!("{NAME}: {name} {saved:?}"), &keys, want, &got);
    }

    set(host, report, false);
    let got = type_all(host, &keys);
    report.check(&format!("{NAME}: tắt"), &keys, "xong. đi ok. a ", &got);
    host.reset();
}

pub(crate) fn random(host: &mut Host, report: &mut Report, random: usize, seed: u64) {
    set(host, report, true);
    let mut rng = Rng(seed.rotate_left(31) | 1);
    for _ in 0..random {
        run_random(host, report, &mut rng);
    }
    set(host, report, false);
}

/// Phím ngẫu nhiên: phải ra đúng như khi người dùng tự giữ Shift ở mỗi chữ đầu câu.
fn run_random(host: &mut Host, report: &mut Report, rng: &mut Rng) {
    host.reset();
    let mut engine = std::mem::take(&mut host.taught);
    engine.reset();
    engine.forget_sentence();
    let mut model = Model {
        engine,
        ..Model::default()
    };
    let (mut english, mut raised, mut refused) = (false, None, false);
    // `unsure`: trong ô từng có chữ, giờ chỉ còn dấu cách. Bộ gõ viết hoa hay không tuỳ nó đã kịp đọc chữ ấy chưa (S9).
    let (mut doubted, mut seen, mut unsure) = (false, false, false);
    let mut keys = Vec::new();
    for mut key in random_keys(rng, false) {
        // Nhiều đầu câu hơn.
        match key {
            Key::Char(',') => key = Key::Char('.'),
            Key::Char('=') => key = Key::Char('\r'),
            _ => {}
        }
        keys.push(key);
        if key == Key::Toggle {
            english = !english;
        }
        let typed = std::mem::take(&mut raised);
        match key {
            // Đổi V/E không phải là gõ thêm: xoá lùi vẫn trả chữ vừa viết hoa về chữ thường.
            Key::Toggle => {
                model.key(key, english);
                raised = typed;
            }
            Key::Back if typed.is_some() => {
                refused = true;
                model.key(key, english);
                if let Some(c) = typed {
                    model.went_back = false;
                    model.key(Key::Char(c), english);
                }
            }
            Key::Char(c) if c.is_lowercase() && model.composed.is_empty() && !refused => {
                let before = model.text();
                let cut = before.chars().count() >= 128;
                // Mới chỉ gõ dấu cách: chưa biết ô có cho thấy chữ hay không.
                let blank =
                    !before.is_empty() && before.trim().is_empty() && !before.contains('\r');
                doubted |= blank;
                // Gõ chữ sau dấu cách ấy rồi xoá sạch ô cũng vậy.
                unsure |= blank && seen || before.is_empty() && doubted;
                // Từ vừa chốt được mở lại thì chữ ấy không mở đầu từ nào, mà khi đó trước con trỏ là một chữ cái.
                if starts_sentence(&before, cut) && !blank {
                    raised = Some(c);
                    model.key(Key::Char(c.to_ascii_uppercase()), english);
                    // Đã chắc là đầu câu mới viết hoa: bộ gõ cho engine biết luôn.
                    model.engine.opens_text();
                } else {
                    model.key(key, english);
                }
            }
            _ => model.key(key, english),
        }
        // Enter: chưa sửa tiếp được từ đứng trước (S12).
        if key == Key::Char('\r') {
            model.recent = None;
        }
        seen |= !model.text().trim().is_empty();
        refused &= match key {
            Key::Char(c) => c.is_alphabetic(),
            _ => true,
        };
    }
    let got = type_all(host, &keys);
    let want = model.text();
    if !unsure {
        report.check("viết hoa đầu câu: ngẫu nhiên", &keys, &want, &got);
    }
    host.taught = std::mem::take(&mut model.engine);
    if doubted {
        // Ô mới có mỗi dấu cách thì bộ gõ chưa tin là ô cho thấy chữ, tới khi đọc được chữ thật trong ô.
        host.reset();
        fill(host, "a ", None);
        host.press(Key::Char('b'));
    }
}
