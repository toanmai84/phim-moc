//! Bảng mã cũ: chữ trong ô nằm dưới TCVN3 hay VNI Windows, bộ gõ ghi vào và đọc ra đều theo bảng mã đó.

use super::*;
use crate::rescue::{fill, mode, twice};
use phimmoc_config::Output;
use phimmoc_engine::{Charset, convert_charset};

/// Unicode đứng đầu để đối chiếu: cùng những ca này thì bảng mã nào cũng phải ra cùng chữ.
const CHOICES: [(Output, Charset, &str); 3] = [
    (Output::Normal, Charset::Unicode, "Unicode"),
    (Output::Tcvn3, Charset::Tcvn3, "TCVN3"),
    (Output::Vni, Charset::Vni, "VNI Windows"),
];

/// Phím gõ, và chữ đọc được từ ô. "⌫": xoá lùi; "✂": ứng dụng tự chốt chữ đang gõ; "⇄": đổi V/E.
const CASES: [(&str, &str); 16] = [
    (
        "Tieengs Vieejt ddepj quas, nguwowif ",
        "Tiếng Việt đẹp quá, người ",
    ),
    ("VIEEJT NAM DDAATS NUWOWCS OWR ", "VIỆT NAM ĐẤT NƯỚC Ở "),
    ("text windows ddooir ", "text windows đổi "),
    // Sửa chính tả: từ vừa gõ, rồi từ đứng trước nó.
    ("em suy nghir cuxa ", "em suy nghĩ của "),
    ("nghix ngowi ddi ", "nghỉ ngơi đi "),
    // Câu tiếng Anh: gõ xong từ sau mới biết từ trước là tiếng Anh.
    ("This option is new ", "This option is new "),
    ("anh nois this is most of ", "anh nói this is most of "),
    // Xoá lùi về từ vừa chốt rồi gõ tiếp.
    ("xin Vieet ⌫j nam ", "xin Việt nam "),
    ("xin tieengs ⌫⌫⌫m ", "xin tiếm "),
    ("TIEENG ⌫S ", "TIẾNG "),
    ("chwua ⌫s cos ", "chứa có "),
    ("xin Vieet✂j nam ", "xin Việt nam "),
    ("dduwowngf✂ sang ", "đường sang "),
    ("dduwowngf ⇄dduwowngf ⇄sangs ", "đường dduwowngf sáng "),
    ("dduwowng⌫⌫⌫⌫a ", "đa "),
    ("=if(max(1,x) ", "=if(max(1,x) "),
];

/// Đang ở V: chữ có sẵn trong ô, và chữ sau khi bấm phím đổi V/E hai lần liền.
const RESCUES: [(&str, &str); 3] = [
    ("gửi em cái lít", "gửi em cái list"),
    ("Thí í the bét ", "This is the best "),
    ("hôm nay đẹp trời", "hôm nay đẹp trời"),
];

fn keys(text: &str) -> Vec<Key> {
    text.chars()
        .map(|c| match c {
            '⌫' => Key::Back,
            '⇄' => Key::Toggle,
            '✂' => Key::Cut,
            c => Key::Char(c),
        })
        .collect()
}

fn choose(host: &mut Host, report: &mut Report, output: Output) -> bool {
    let saved = phimmoc_config::save_app_output(&own_exe_name(), output);
    host.reset();
    let done = saved.is_ok() && reload_settings(host, report);
    host.reset();
    done
}

pub(crate) fn run(host: &mut Host, report: &mut Report) {
    for (output, charset, name) in CHOICES {
        if !choose(host, report, output) {
            report.check(name, &[], "chọn được", "không");
            continue;
        }
        let encode = |text: &str| convert_charset(text, Charset::Unicode, charset);
        for (typed, want) in CASES {
            host.reset();
            let keys = keys(typed);
            for &k in &keys {
                host.press(k);
            }
            report.check(name, &keys, &encode(want), &host.text(0));
        }
        // Chữ Unicode đứng trước con trỏ: không phải bảng mã đã chọn thì không đụng tới.
        for old in ["đường này ", "một hai "] {
            fill(host, old, None);
            let keys = keys("vieejt nam ");
            for &k in &keys {
                host.press(k);
            }
            let want = format!("{old}{}", encode("việt nam "));
            report.check(
                &format!("{name}: sau chữ Unicode"),
                &keys,
                &want,
                &host.text(0),
            );
        }
        // Đổi ô giữa từ.
        host.reset();
        for &k in &keys("ddaay Vieejt") {
            host.press(k);
        }
        host.switch_to(1);
        for &k in &keys("nhes ") {
            host.press(k);
        }
        let got = format!("{}|{}", host.text(0), host.text(1));
        let want = format!("{}|{}", encode("đây Việt"), encode("nhé "));
        report.check(&format!("{name}: đổi ô"), &[], &want, &got);

        let _ = phimmoc_config::save(phimmoc_config::rescue_setting(true));
        host.reset();
        reload_settings(host, report);
        for (there, want) in RESCUES {
            fill(host, &encode(there), None);
            twice(host);
            // Câu chữa ra tiếng Anh thì ở lại E.
            host.english = mode(host) == "E";
            let name = format!("{name}: chữa câu {there:?}");
            report.check(&name, &[], &encode(want), &host.text(0));
        }
        let _ = phimmoc_config::save(phimmoc_config::rescue_setting(false));
        host.reset();
        reload_settings(host, report);
    }
    choose(host, report, Output::Normal);
    let keys = keys("Vieejt ");
    for &k in &keys {
        host.press(k);
    }
    report.check("trở về Unicode", &keys, "Việt ", &host.text(0));
}

/// Phím ngẫu nhiên: mỗi bảng mã phải ra đúng chữ Unicode của mô hình, đổi sang bảng mã ấy.
pub(crate) fn random(host: &mut Host, report: &mut Report, random: usize, seed: u64) {
    let mut rng = Rng(seed.rotate_left(17) | 1);
    for (output, charset, name) in CHOICES {
        if !choose(host, report, output) {
            report.check(name, &[], "chọn được", "không");
            continue;
        }
        let encode = |text: &str| convert_charset(text, Charset::Unicode, charset);
        for _ in 0..random {
            let mut keys = random_keys(&mut rng, false);
            // Một chữ VNI có dấu là hai ký tự trong ô: phím xoá lùi của ứng dụng chỉ bỏ ký tự dấu.
            keys.retain(|k| charset != Charset::Vni || *k != Key::Back);
            run_case_in(host, report, &format!("{name}: ngẫu nhiên"), &keys, encode);
        }
    }
    choose(host, report, Output::Normal);
}
