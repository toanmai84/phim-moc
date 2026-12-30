//! Tải nặng: bộ gõ có làm ứng dụng chậm, rò bộ nhớ hay rò handle khi dùng lâu không.
//!
//! Mỗi việc chạy một lượt cho nóng máy, rồi đo hai lượt bằng nhau. Rò thật thì lượt nào cũng
//! tăng; bộ đệm của Windows thì chỉ tăng lúc đầu.

use super::*;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Memory::{
    GetProcessHeaps, HeapLock, HeapUnlock, HeapWalk, PROCESS_HEAP_ENTRY,
};
use windows::Win32::System::Threading::{
    GR_GDIOBJECTS, GR_USEROBJECTS, GetCurrentProcess, GetGuiResources, GetProcessHandleCount,
};

const PROCESS_HEAP_ENTRY_BUSY: u32 = 4;
/// Người gõ nhanh nhất cũng cách nhau vài chục ms; quá mức này là bắt đầu thấy khựng.
const SLOW_KEY: Duration = Duration::from_millis(8);
/// Mỗi thao tác giữ lại hơn Windows quá mức này thì coi là rò.
const LEAK_BYTES: f64 = 64.0;
const LEAK_OBJECTS: f64 = 0.05;
/// Số việc trong bài ngâm.
const SOAK: usize = 2000;

/// Byte heap, handle, đối tượng GDI, đối tượng USER.
fn usage() -> [i64; 4] {
    let mut handles = 0u32;
    unsafe {
        let me = GetCurrentProcess();
        let _ = GetProcessHandleCount(me, &mut handles);
        [
            heap_bytes(),
            i64::from(handles),
            i64::from(GetGuiResources(me, GR_GDIOBJECTS)),
            i64::from(GetGuiResources(me, GR_USEROBJECTS)),
        ]
    }
}

/// Tổng số byte đang dùng trong mọi heap của tiến trình.
fn heap_bytes() -> i64 {
    let mut heaps = [HANDLE::default(); 64];
    let count = unsafe { GetProcessHeaps(&mut heaps) } as usize;
    let mut total = 0;
    for &heap in heaps.iter().take(count) {
        let mut entry = PROCESS_HEAP_ENTRY::default();
        unsafe {
            if HeapLock(heap).is_err() {
                continue;
            }
            while HeapWalk(heap, &mut entry).is_ok() {
                if u32::from(entry.wFlags) & PROCESS_HEAP_ENTRY_BUSY != 0 {
                    total += i64::from(entry.cbData);
                }
            }
            let _ = HeapUnlock(heap);
        }
    }
    total
}

/// Mỗi lần `work` giữ lại bao nhiêu byte, handle, đối tượng GDI và USER: số nhỏ hơn của hai lượt đo.
fn kept(times: usize, mut work: impl FnMut()) -> [f64; 4] {
    let mut round = || {
        for _ in 0..times {
            work();
        }
        pump();
        usage()
    };
    let marks = [round(), round(), round()];
    std::array::from_fn(|k| {
        let grown = |i: usize| (marks[i + 1][k] - marks[i][k]) as f64 / times as f64;
        grown(0).min(grown(1))
    })
}

/// `windows`: phần Windows và ô nhập tự giữ khi làm đúng việc đó mà không có Phím Mộc.
fn leaks(report: &mut Report, name: &str, windows: [f64; 4], times: usize, work: impl FnMut()) {
    let started = Instant::now();
    let mine = kept(times, work);
    println!(
        "  {name}: {:.2} ms/lần; mỗi lần giữ {:.0} byte (riêng Windows {:.0}); handle/GDI/USER {:.2?}",
        started.elapsed().as_secs_f64() * 1000.0 / (3 * times) as f64,
        mine[0],
        windows[0],
        &mine[1..]
    );
    let leaking =
        mine[0] - windows[0] > LEAK_BYTES || (1..4).any(|k| mine[k] - windows[k] > LEAK_OBJECTS);
    report.check(
        name,
        &[],
        "không rò",
        if leaking { "RÒ" } else { "không rò" },
    );
}

/// Thời gian ứng dụng phải chờ bộ gõ ở mỗi phím.
fn key_times(host: &mut Host, text: &str) -> Vec<Duration> {
    let mut times = Vec::new();
    let mut asked = Duration::ZERO;
    for c in text.chars() {
        let mut buf = [0u16; 2];
        let vk = unsafe { VkKeyScanW(c.encode_utf16(&mut buf)[0]) } as u16 & 0xff;
        let (w, l) = (WPARAM(usize::from(vk)), lparam_for(vk, false));
        set_held(&[vk]);
        let start = Instant::now();
        let eaten = unsafe {
            let wanted = host.keystroke.TestKeyDown(w, l).is_ok_and(|b| b.as_bool());
            asked += start.elapsed();
            wanted && host.keystroke.KeyDown(w, l).is_ok_and(|b| b.as_bool())
        };
        times.push(start.elapsed());
        if !eaten {
            let msg = MSG {
                hwnd: host.edits[host.focus],
                message: WM_KEYDOWN,
                wParam: w,
                lParam: l,
                ..Default::default()
            };
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        set_held(&[]);
        pump();
    }
    println!("  (hỏi phím: trung bình {:?})", asked / times.len() as u32);
    times.sort();
    times
}

fn latency(host: &mut Host, report: &mut Report, name: &str, text: &str) {
    let times = key_times(host, text);
    let at = |percent: usize| times[(times.len() - 1) * percent / 100];
    println!(
        "  {name}: {} phím, giữa {:?}, 99% dưới {:?}, lâu nhất {:?}",
        times.len(),
        at(50),
        at(99),
        at(100)
    );
    let verdict = if at(99) < SLOW_KEY { "nhanh" } else { "CHẬM" };
    report.check(name, &[], "nhanh", verdict);
}

fn capitalize(host: &mut Host, report: &mut Report, on: bool) {
    let _ = phimmoc_config::save(phimmoc_config::capitalize_setting(on));
    reload_settings(host, report);
}

/// Trộn ngẫu nhiên mọi việc người dùng hay làm, `times` việc liền. Trả về phần giữ lại sau mỗi việc, và thời gian
/// lâu nhất của một việc ở nửa đầu, nửa sau.
fn soak(host: &mut Host, seed: u64, times: usize) -> ([f64; 4], [Duration; 2]) {
    const WORDS: [&str; 10] = [
        "nguwowif ",
        "Vieejt ",
        "ddepj, ",
        "this ",
        "option ",
        "is ",
        "list ",
        "tieengs",
        "THANHF. ",
        "khoong",
    ];
    /// Dọn ô nhập sau chừng này việc, để chữ dài ra không bị tính là rò.
    const CLEAN: usize = 50;
    let mut rng = Rng(seed);
    let mut slowest = [Duration::ZERO; 2];
    let mut marks = Vec::new();
    for turn in 0..times {
        if turn % CLEAN == 0 {
            // Chữa câu thì bộ gõ tự chọn chế độ, không phải lần nào cũng đổi qua đổi lại.
            host.english = label(host) == "E";
            host.reset();
            pump();
            marks.push(usage());
        }
        let started = Instant::now();
        let keys = match rng.below(20) {
            0..=9 => keys_of(WORDS[rng.below(WORDS.len())]),
            10 | 11 => vec![Key::Back; 1 + rng.below(8)],
            12 => vec![Key::Toggle],
            13 | 14 => vec![Key::Toggle; 2],
            15 => vec![Key::Toggle; 4],
            16 => vec![Key::Cut],
            17 => vec![Key::Esc],
            18 => {
                host.switch_to(1 - host.focus);
                Vec::new()
            }
            _ => keys_of("dduw"),
        };
        for key in keys {
            host.press(key);
        }
        let half = usize::from(turn * 2 >= times);
        slowest[half] = slowest[half].max(started.elapsed());
    }
    host.english = label(host) == "E";
    host.reset();
    // Phần đầu là lúc Windows còn dựng bộ đệm: chỉ so hai mốc ở nửa sau.
    let (Some(from), Some(to)) = (marks.get(marks.len() / 2), marks.last()) else {
        return ([0.0; 4], slowest);
    };
    let turns = ((marks.len() - 1 - marks.len() / 2) * CLEAN).max(1);
    let kept = std::array::from_fn(|k| (to[k] - from[k]) as f64 / turns as f64);
    (kept, slowest)
}

/// Chạy mọi phần, hoặc chỉ phần được gọi tên: `do-tre`, `ro`, `ngam`, `chua-cau`, `go-tat`.
pub(super) fn run(only: Option<&str>) -> ExitCode {
    let wants = |part: &str| only.is_none_or(|name| name == part);
    let mut host = match Host::new() {
        Ok(h) => h,
        Err(e) => {
            eprintln!("Không dựng được môi trường kiểm thử: {e}");
            return ExitCode::from(2);
        }
    };
    let mut report = Report {
        passed: 0,
        failed: 0,
    };
    bring_to_front(host.main);
    wait_pumping(200);
    if let Err(e) = host.switch_language() {
        println!("Không chuyển được sang Tiếng Việt: {e}");
        return ExitCode::FAILURE;
    }
    host.switch_to(0);
    host.reset();
    let sentence = "Tieengs Vieejt ddepj quas, nguwowif Phims Mocj goox raats nhanh. ";

    if wants("do-tre") {
        println!("Độ trễ mỗi phím:");
        latency(&mut host, &mut report, "ô trống", &sentence.repeat(12));
        let long = windows_core::HSTRING::from("Chữ có sẵn trong ô. ".repeat(15_000));
        unsafe {
            SendMessageW(
                host.edits[0],
                windows::Win32::UI::Controls::EM_SETLIMITTEXT,
                Some(WPARAM(2_000_000)),
                None,
            );
            let _ = SetWindowTextW(host.edits[0], &long);
        }
        latency(
            &mut host,
            &mut report,
            "văn bản 300 nghìn chữ",
            &sentence.repeat(4),
        );
        host.reset();
        // Giữ lì một phím khoảng một phút: phím cuối phải nhanh như phím đầu.
        let _ = key_times(&mut host, &"a".repeat(1800));
        latency(&mut host, &mut report, "giữ lì một phím", &"a".repeat(200));
        host.reset();
        // Đọc chữ trước con trỏ ở đầu mỗi từ, cả ở E.
        capitalize(&mut host, &mut report, true);
        let short = sentence.to_lowercase().repeat(12);
        latency(&mut host, &mut report, "tự viết hoa", &short);
        host.reset();
        host.press(Key::Toggle);
        latency(&mut host, &mut report, "tự viết hoa, ở E", &short);
        host.reset();
        capitalize(&mut host, &mut report, false);
    }

    if wants("ro") {
        println!("Rò tài nguyên:");
        let type_sentence = |host: &mut Host| {
            for k in keys_of(sentence) {
                host.press(k);
            }
            host.reset();
        };
        let change_box = |host: &mut Host| {
            host.press(Key::Char('d'));
            host.press(Key::Char('d'));
            let other = 1 - host.focus;
            host.switch_to(other);
        };
        let _ = host.switch_to_english_language();
        let plain_sentence = kept(15, || type_sentence(&mut host));
        let plain_change = kept(150, || change_box(&mut host));
        host.reset();
        let _ = host.switch_to_phimmoc();
        let none = [0.0; 4];
        leaks(&mut report, "gõ một câu", plain_sentence, 15, || {
            type_sentence(&mut host)
        });
        leaks(
            &mut report,
            "đổi ô giữa từ",
            plain_change,
            150,
            || change_box(&mut host),
        );
        host.reset();
        capitalize(&mut host, &mut report, true);
        let raise = |host: &mut Host| {
            for key in parse_keys("a⌫n. an ⇄a⌫n. an ⇄") {
                host.press(key);
            }
            host.reset();
        };
        leaks(
            &mut report,
            "tự viết hoa rồi trả lại",
            plain_sentence,
            40,
            || raise(&mut host),
        );
        capitalize(&mut host, &mut report, false);
        leaks(&mut report, "vẽ nút V/E", none, 2000, || {
            if let Ok(button) = indicator(&host) {
                unsafe {
                    if let Ok(icon) = button.GetIcon() {
                        let _ = DestroyIcon(icon);
                    }
                    let _ = button.GetTooltipString();
                }
            }
        });
        leaks(
            &mut report,
            "đổi V/E bằng Ctrl+Shift",
            none,
            200,
            || host.press(Key::Toggle),
        );
        host.reset();
        leaks(
            &mut report,
            "phím gỗ V/E hiện rồi mất",
            none,
            40,
            || {
                host.press(Key::Toggle);
                wait_pumping(60);
            },
        );
        host.reset();
        let wrong = "hoom nay ddi hocj";
        let _ = unsafe { SetWindowTextW(host.edits[0], &HSTRING::from(wrong)) };
        let end = LPARAM(wrong.len() as isize);
        unsafe {
            SendMessageW(
                host.edits[0],
                EM_SETSEL,
                Some(WPARAM(wrong.len())),
                Some(end),
            )
        };
        // Ô RichEdit ghi lại 32 byte cho mỗi lần thay chữ, trong heap riêng của nó.
        let notes = [64.0, 0.0, 0.0, 0.0];
        leaks(
            &mut report,
            "chữa câu rồi trả lại",
            notes,
            200,
            || {
                for _ in 0..4 {
                    host.press(Key::Toggle);
                }
            },
        );
        report.check("chữa rồi trả lại nhiều lần", &[], wrong, &host.text(0));
        host.reset();
        leaks(
            &mut report,
            "tắt rồi bật bộ gõ giữa từ",
            none,
            60,
            || {
                host.press(Key::Char('d'));
                let _ = host
                    .switch_to_english_language()
                    .and_then(|()| host.switch_to_phimmoc());
            },
        );
        host.reset();
        leaks(
            &mut report,
            "tạo rồi thả bộ gõ",
            none,
            2000,
            || {
                let made: Result<IUnknown> =
                    unsafe { CoCreateInstance(&CLSID_PHIMMOC, None, CLSCTX_INPROC_SERVER) };
                drop(made);
            },
        );
    }

    if wants("ngam") {
        println!("Ngâm: trộn ngẫu nhiên mọi thao tác");
        let _ = host.switch_to_english_language();
        let (windows, _) = soak(&mut host, 20_261_226, SOAK);
        let _ = host.switch_to_phimmoc();
        let started = Instant::now();
        let (mine, slowest) = soak(&mut host, 20_261_226, SOAK);
        println!(
            "  {SOAK} việc trong {:.1?}; mỗi việc giữ {:.0} byte (riêng Windows {:.0}), handle/GDI/USER {:.3?}; lâu \
         nhất nửa đầu {:?}, nửa sau {:?}",
            started.elapsed(),
            mine[0],
            windows[0],
            &mine[1..],
            slowest[0],
            slowest[1]
        );
        let leaking = mine[0] - windows[0] > LEAK_BYTES
            || (1..4).any(|k| mine[k] - windows[k] > LEAK_OBJECTS);
        let verdict = if leaking { "RÒ" } else { "không rò" };
        report.check("ngâm lâu", &[], "không rò", verdict);
        for key in keys_of("Tieengs Vieejt ddepj, thaatj ") {
            host.press(key);
        }
        let text = host.text(0);
        report.check("ngâm xong vẫn gõ đúng", &[], "Tiếng Việt đẹp, thật ", &text);
        host.reset();
    }

    if wants("chua-cau") {
        println!("Chữa câu dài:");
        let text = "hoom nay ddi hocj, ".repeat(53);
        let mut took: Vec<Duration> = (0..20)
            .map(|_| {
                host.reset();
                let _ = unsafe { SetWindowTextW(host.edits[0], &HSTRING::from(text.as_str())) };
                let end = LPARAM(text.len() as isize);
                unsafe {
                    SendMessageW(
                        host.edits[0],
                        EM_SETSEL,
                        Some(WPARAM(text.len())),
                        Some(end),
                    )
                };
                pump();
                host.press(Key::Toggle);
                let started = Instant::now();
                host.press(Key::Toggle);
                started.elapsed()
            })
            .collect();
        took.sort();
        let fixed = host.text(0).ends_with("hôm nay đi học, ");
        println!(
            "  ô có {} ký tự: giữa {:?}, lâu nhất {:?}",
            text.len(),
            took[took.len() / 2],
            took[took.len() - 1]
        );
        // Dưới một phần mười giây thì người dùng thấy là tức thì.
        let fast = took[took.len() / 2] < Duration::from_millis(100);
        let verdict = match (fixed, fast) {
            (true, true) => "đúng, nhanh",
            (true, false) => "CHẬM",
            _ => "SAI",
        };
        report.check("chữa câu dài", &[], "đúng, nhanh", verdict);
        host.english = label(&host) == "E";
        host.reset();
    }

    if wants("go-tat") {
        println!("Bảng gõ tắt rất lớn:");
        let letters = |mut n: usize| -> String {
            let mut name = String::from("q");
            for _ in 0..3 {
                name.push(char::from(b'a' + (n % 26) as u8));
                n /= 26;
            }
            name
        };
        for n in 0..5000 {
            let _ = phimmoc_config::save_macro(&letters(n), "nội dung gõ tắt dài vừa phải");
        }
        let start = Instant::now();
        let count = phimmoc_config::macros().iter().count();
        let took = start.elapsed();
        println!("  đọc {count} mục: {took:?}");
        // Chạy từ một ứng dụng MSIX thì registry là bản ảo, chậm hơn hàng chục lần: so với việc chỉ
        // liệt kê tên, là mức ít nhất phải tốn.
        let start = Instant::now();
        let names = phimmoc_config::registry::value_names(
            HKEY_CURRENT_USER,
            &format!(r"{}\Macros", test_settings_key()),
        );
        let least = start.elapsed();
        println!("  chỉ liệt kê {} tên: {least:?}", names.len());
        let quick = Duration::from_millis(60).max(least * 2);
        let verdict = if took < quick { "nhanh" } else { "CHẬM" };
        report.check("đọc bảng gõ tắt lớn", &[], "nhanh", verdict);
        if reload_settings(&mut host, &mut report) {
            latency(
                &mut host,
                &mut report,
                "gõ với 5000 mục gõ tắt",
                &sentence.repeat(4),
            );
        }
    }

    println!("[tải nặng] {} đúng, {} sai", report.passed, report.failed);
    if report.failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
