//! Nhận ra phím tắt đổi V/E chỉ gồm phím bổ trợ (Ctrl+Shift, Alt+Shift, một mình Ctrl…): bấm rồi thả, không
//! kèm phím khác (giống Unikey). Ctrl+Shift+T, Ctrl+Shift+click… không tính.

use phimmoc_config::ToggleKey;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
    VIRTUAL_KEY, VK_CONTROL, VK_ESCAPE, VK_LBUTTON, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN,
    VK_MBUTTON, VK_MENU, VK_RBUTTON, VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT,
    VK_XBUTTON1, VK_XBUTTON2,
};

/// Một mình Ctrl hay Shift phải được thả trong bấy nhiêu mili giây: giữ lâu là để làm việc khác.
const TAP_MS: u64 = 350;
/// Ctrl+Shift, Alt+Shift giữ lâu hơn chừng này cũng vậy (bôi đen, kéo thả, lăn ngang).
const HOLD_MS: u64 = 1000;
/// Đổi V/E thì cả lần bấm chỉ chừng này. Lần nhập lạ tới sớm hơn thường là chuột nhích ở mép màn hình, không phải
/// lăn chuột: đừng vì nó mà bỏ mất một lần đổi.
const QUICK_MS: u64 = 150;
/// Phím đang giữ tự lặp nhanh nhất 30 lần mỗi giây: hai lần nhập sát nhau hơn thì có một lần không phải nó.
const REPEAT_GAP_MS: u32 = 20;

/// Những phím [`ChordPoll`] hỏi thẳng bàn phím, và không hỏi phím nào khác: phím bổ trợ, nút chuột, và Esc vì
/// Ctrl+Shift+Esc mở Task Manager mà không tới ứng dụng nào. Phím ra chữ thì không bao giờ hỏi, chỉ đợi Windows
/// đưa tới ([`ChordPoll::spoil`]).
pub(crate) const BESIDE: [VIRTUAL_KEY; 11] = [
    VK_CONTROL,
    VK_MENU,
    VK_SHIFT,
    VK_LWIN,
    VK_RWIN,
    VK_LBUTTON,
    VK_RBUTTON,
    VK_MBUTTON,
    VK_XBUTTON1,
    VK_XBUTTON2,
    VK_ESCAPE,
];

/// Phím không có thật, gửi trong lúc giữ Alt để Windows không mở menu của ứng dụng khi thả Alt.
const MASK: u16 = 0xE8;

/// Các phím bổ trợ đang giữ.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Mods {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
}

/// Giữ đủ tổ hợp tối đa bao lâu thì vẫn là đổi V/E.
fn longest(wanted: ToggleKey) -> u64 {
    if wanted.is_tap() { TAP_MS } else { HOLD_MS }
}

impl Mods {
    /// Các phím bổ trợ của một phím tắt.
    pub fn of(key: ToggleKey) -> Self {
        Self {
            ctrl: key.ctrl,
            alt: key.alt,
            shift: key.shift,
            win: false,
        }
    }

    /// Phím bổ trợ mang mã `vk`; mọi trường đều `false` nếu là phím khác.
    pub fn key(vk: u32) -> Self {
        let is = |keys: &[VIRTUAL_KEY]| keys.iter().any(|k| u32::from(k.0) == vk);
        Self {
            ctrl: is(&[VK_CONTROL, VK_LCONTROL, VK_RCONTROL]),
            alt: is(&[VK_MENU, VK_LMENU, VK_RMENU]),
            shift: is(&[VK_SHIFT, VK_LSHIFT, VK_RSHIFT]),
            win: is(&[VK_LWIN, VK_RWIN]),
        }
    }

    pub fn any(self) -> bool {
        self != Self::default()
    }

    pub fn and(self, other: Self) -> Self {
        Self {
            ctrl: self.ctrl && other.ctrl,
            alt: self.alt && other.alt,
            shift: self.shift && other.shift,
            win: self.win && other.win,
        }
    }

    pub fn or(self, other: Self) -> Self {
        Self {
            ctrl: self.ctrl || other.ctrl,
            alt: self.alt || other.alt,
            shift: self.shift || other.shift,
            win: self.win || other.win,
        }
    }

    #[cfg(test)]
    fn without(self, other: Self) -> Self {
        Self {
            ctrl: self.ctrl && !other.ctrl,
            alt: self.alt && !other.alt,
            shift: self.shift && !other.shift,
            win: self.win && !other.win,
        }
    }
}

/// Dò theo các phím mà ứng dụng đưa cho bộ gõ.
#[derive(Debug, Default)]
pub(crate) struct ToggleChord {
    armed: bool,
    /// Lúc bắt đầu giữ đủ tổ hợp (mili giây).
    since: u64,
}

impl ToggleChord {
    /// Một phím được bấm trong lúc đang giữ `mods`. `repeat`: phím đang giữ tự lặp (bit 30 của lParam).
    /// Trả về `true` khi vừa giữ đủ tổ hợp.
    pub fn key_down(
        &mut self,
        vk: u32,
        repeat: bool,
        mods: Mods,
        wanted: ToggleKey,
        now: u64,
    ) -> bool {
        let key = Mods::key(vk);
        if key.any() && repeat {
            return false;
        }
        let was_armed = self.armed;
        self.armed = key.any() && mods.or(key) == Mods::of(wanted);
        if !(self.armed && was_armed) {
            self.since = now;
        }
        self.armed && !was_armed
    }

    /// Ứng dụng đã đưa tới đủ các phím của tổ hợp, chưa đưa phím nào khác.
    pub fn is_complete(&self) -> bool {
        self.armed
    }

    /// Lần bấm này đã xong ở nơi khác ([`ChordPoll`]).
    pub fn cancel(&mut self) {
        self.armed = false;
    }

    /// Một phím được thả; `true` nghĩa là đổi chế độ.
    pub fn key_up(&mut self, vk: u32, wanted: ToggleKey, now: u64) -> bool {
        let in_time = now.saturating_sub(self.since) <= longest(wanted);
        std::mem::take(&mut self.armed) && Mods::key(vk).and(Mods::of(wanted)).any() && in_time
    }
}

/// Bộ dò thứ hai, đọc thẳng bàn phím thật (`GetAsyncKeyState`, chỉ các phím trong [`BESIDE`]) theo nhịp trong lúc đang
/// giữ phím bổ trợ. Cần vì có ứng dụng (Notepad mới, Windows Terminal) không đưa phím bổ trợ thứ hai cho bộ gõ:
/// chỉ thấy "Ctrl xuống, Ctrl lên".
#[derive(Debug, Default)]
pub(crate) struct ChordPoll {
    pub armed: bool,
    /// Đang giữ đủ tổ hợp, và số lần đã giữ đủ kể từ lúc bấm phím đầu tiên.
    all: bool,
    times: u32,
    /// Trong đó bao nhiêu lần [`ToggleChord`] đã thấy và đã đổi.
    told: u32,
    /// Lúc bắt đầu giữ đủ tổ hợp (mili giây).
    since: u64,
    /// Đã có phím khác bấm kèm (Ctrl+Shift+T, Ctrl+Shift+→…): không đổi chế độ cho tới khi thả hết, kể
    /// cả khi phím kia được thả trước.
    pub spoiled: bool,
    /// Nhịp trước có một lần nhập không rõ là gì.
    unknown: bool,
    /// Số lần nhập lạ rời nhau trong [`QUICK_MS`] đầu.
    early: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum PollStep {
    /// Còn đang giữ phím, đọc tiếp.
    Continue,
    /// Đã thả hết sau một hay nhiều lần giữ đủ tổ hợp (giữ Ctrl, bấm Shift hai lần): còn phải đổi chế độ bấy
    /// nhiêu lần.
    Fire(u32),
    /// Đã thả hết, không có gì để làm.
    Done,
}

impl ChordPoll {
    /// `held`: phím bổ trợ của phím tắt đang được giữ. `other`: có phím khác trong [`BESIDE`] đang giữ.
    pub fn step(&mut self, held: Mods, other: bool, wanted: ToggleKey, now: u64) -> PollStep {
        let all = held == Mods::of(wanted);
        if all && !self.all {
            self.since = now;
            self.early = 0;
        }
        if other {
            // Nút chuột chưa kịp nhả lúc mới giữ một phím bổ trợ thì chưa tính.
            if self.armed || all {
                self.spoil();
            }
        } else if all && !self.spoiled {
            self.armed = true;
            self.times += u32::from(!self.all);
        }
        self.all = all;
        if all && now.saturating_sub(self.since) > longest(wanted) {
            self.spoil();
        }
        if held.any() {
            return PollStep::Continue;
        }
        let done = std::mem::take(self);
        match done.times.saturating_sub(done.told) {
            left @ 1.. if done.armed => PollStep::Fire(left),
            _ => PollStep::Done,
        }
    }

    /// [`ToggleChord`] vừa đổi chế độ.
    pub fn toggled(&mut self) {
        self.told += 1;
    }

    /// Gọi trước [`Self::step`], cùng tham số. `rolled`: từ nhịp trước có thêm một lần nhập không rõ là gì, cách
    /// lần trước đó bấy nhiêu mili giây. `first_repeat`: giữ bao lâu thì phím bắt đầu tự lặp. Windows ghi lần
    /// nhập trước khi đổi trạng thái phím, nên đó có thể chính là phím này vừa thả: tới nhịp sau vẫn còn giữ thì
    /// mới là lăn chuột.
    pub fn saw_unknown_input(
        &mut self,
        rolled: Option<u32>,
        first_repeat: u64,
        held: Mods,
        other: bool,
        wanted: ToggleKey,
        now: u64,
    ) {
        let still = self.all && !other && held == Mods::of(wanted);
        if std::mem::take(&mut self.unknown) && still {
            self.spoil();
        }
        let age = now.saturating_sub(self.since);
        let quick = !wanted.is_tap() && age < QUICK_MS;
        // Bấm rồi thả một phím là hai lần nhập rời nhau: phím nóng của phần mềm khác, không tới ứng dụng này.
        self.early += u32::from(quick && still && rolled.is_some_and(|gap| gap >= REPEAT_GAP_MS));
        let unknown = rolled.is_some_and(|gap| age < first_repeat || gap < REPEAT_GAP_MS);
        self.unknown = unknown && still && (!quick || self.early > 1);
    }

    /// Đã thấy điều mà [`ToggleChord`] không thấy được: lăn chuột, bấm chuột, phím không tới bộ gõ.
    pub fn refuses(&self) -> bool {
        self.spoiled
    }

    pub fn spoil(&mut self) {
        self.armed = false;
        self.spoiled = true;
    }
}

/// Phím do [`mask_alt`] gửi: không phải của ai.
pub(crate) fn is_mask(vk: u32) -> bool {
    vk == u32::from(MASK)
}

/// Gọi trong lúc Alt đang giữ: ứng dụng không thấy phím nào đi kèm (bộ gõ đã nhận phím đó) thì lúc thả Alt
/// sẽ nhảy lên thanh menu.
pub(crate) fn mask_alt() {
    let key = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(MASK),
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    let inputs = [key(KEYBD_EVENT_FLAGS(0)), key(KEYEVENTF_KEYUP)];
    unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
}

#[cfg(test)]
mod tests {
    use super::*;

    const CTRL: u32 = 0x11;
    const SHIFT: u32 = 0x10;
    const ALT: u32 = 0x12;
    const T: u32 = 0x54;
    const CTRL_SHIFT: ToggleKey = ToggleKey::CTRL_SHIFT;
    const ALT_SHIFT: ToggleKey = ToggleKey {
        ctrl: false,
        alt: true,
        shift: true,
        key: 0,
    };
    const ONLY_CTRL: ToggleKey = ToggleKey {
        ctrl: true,
        alt: false,
        shift: false,
        key: 0,
    };

    /// Bấm (`+`) và nhả các phím theo thứ tự, mỗi phím cách nhau `gap` ms; trả về số lần đổi chế độ.
    fn press(wanted: ToggleKey, gap: u64, keys: &[(bool, u32)]) -> usize {
        let mut chord = ToggleChord::default();
        let mut mods = Mods::default();
        let mut fired = 0;
        for (i, &(down, vk)) in (0..).zip(keys) {
            if down {
                chord.key_down(vk, false, mods, wanted, i * gap);
                mods = mods.or(Mods::key(vk));
            } else {
                mods = mods.without(Mods::key(vk));
                fired += usize::from(chord.key_up(vk, wanted, i * gap));
                // TSF có thể báo cùng một lần thả qua cả OnTestKeyUp lẫn OnKeyUp.
                fired += usize::from(chord.key_up(vk, wanted, i * gap));
            }
        }
        fired
    }

    #[test]
    fn a_clean_chord_toggles_once_in_any_order() {
        for (wanted, a, b) in [(CTRL_SHIFT, CTRL, SHIFT), (ALT_SHIFT, ALT, SHIFT)] {
            for (a, b) in [(a, b), (b, a)] {
                for (c, d) in [(a, b), (b, a)] {
                    let keys = [(true, a), (true, b), (false, c), (false, d)];
                    assert_eq!(press(wanted, 450, &keys), 1, "{wanted:?}");
                    assert_eq!(press(wanted, 1100, &keys), 0, "giữ lâu {wanted:?}");
                }
            }
            let twice = [
                (true, a),
                (true, b),
                (false, b),
                (true, b),
                (false, b),
                (false, a),
            ];
            assert_eq!(press(wanted, 100, &twice), 2);
        }
    }

    #[test]
    fn other_keys_and_other_modifiers_do_not_toggle() {
        let with_letter = |a, b| {
            [
                (true, a),
                (true, b),
                (true, T),
                (false, T),
                (false, b),
                (false, a),
            ]
        };
        assert_eq!(press(CTRL_SHIFT, 50, &with_letter(CTRL, SHIFT)), 0);
        assert_eq!(press(ALT_SHIFT, 50, &with_letter(ALT, SHIFT)), 0);
        for wanted in [CTRL_SHIFT, ALT_SHIFT] {
            assert_eq!(press(wanted, 50, &[(true, SHIFT), (false, SHIFT)]), 0);
            let three = [
                (true, CTRL),
                (true, ALT),
                (true, SHIFT),
                (false, SHIFT),
                (false, ALT),
                (false, CTRL),
            ];
            assert_eq!(press(wanted, 50, &three), 0);
        }
        assert_eq!(
            press(
                CTRL_SHIFT,
                50,
                &[(true, ALT), (true, SHIFT), (false, SHIFT), (false, ALT)]
            ),
            0
        );
    }

    #[test]
    fn held_keys_repeating_do_not_arm_again() {
        let mut c = ToggleChord::default();
        let both = Mods::of(CTRL_SHIFT);
        c.key_down(CTRL, false, Mods::default(), CTRL_SHIFT, 0);
        c.key_down(SHIFT, false, Mods::key(CTRL), CTRL_SHIFT, 0);
        c.key_down(T, false, both, CTRL_SHIFT, 0);
        c.key_down(CTRL, true, both, CTRL_SHIFT, 0);
        assert!(!c.key_up(SHIFT, CTRL_SHIFT, 0) && !c.key_up(CTRL, CTRL_SHIFT, 0));
    }

    #[test]
    fn a_single_key_must_be_tapped() {
        let tap = [(true, CTRL), (false, CTRL)];
        assert_eq!(press(ONLY_CTRL, 100, &tap), 1);
        assert_eq!(press(ONLY_CTRL, 1000, &tap), 0, "giữ lâu");
        let copy = [(true, CTRL), (true, T), (false, T), (false, CTRL)];
        assert_eq!(press(ONLY_CTRL, 20, &copy), 0);
        let chord = [(true, CTRL), (true, SHIFT), (false, SHIFT), (false, CTRL)];
        assert_eq!(press(ONLY_CTRL, 20, &chord), 0);
        let mut p = ChordPoll::default();
        let ctrl = Mods::key(CTRL);
        assert_eq!(p.step(ctrl, false, ONLY_CTRL, 0), PollStep::Continue);
        assert_eq!(
            p.step(Mods::default(), false, ONLY_CTRL, 0),
            PollStep::Fire(1)
        );
        // Ctrl+click.
        p.step(ctrl, false, ONLY_CTRL, 0);
        p.step(ctrl, true, ONLY_CTRL, 0);
        p.step(ctrl, false, ONLY_CTRL, 0);
        assert_eq!(p.step(Mods::default(), false, ONLY_CTRL, 0), PollStep::Done);
        // Đo bằng giờ thật: nhịp dò nhanh hay chậm thì vẫn chừng ấy mili giây.
        for (gap, times, expected) in [
            (1, 340, PollStep::Fire(1)),
            (100, 3, PollStep::Fire(1)),
            (1, 360, PollStep::Done),
            (100, 5, PollStep::Done),
        ] {
            for n in 0..times {
                p.step(ctrl, false, ONLY_CTRL, 1000 + n * gap);
            }
            let end = p.step(Mods::default(), false, ONLY_CTRL, 1000 + times * gap);
            assert_eq!(end, expected, "{gap} ms × {times}");
        }
    }

    #[test]
    fn an_unknown_input_counts_only_while_the_key_stays_down() {
        let ctrl = Mods::key(CTRL);
        let none = Mods::default();
        let watch = |wanted, ticks: &[(Mods, bool, u64)]| {
            let mut p = ChordPoll::default();
            let (mut last, mut before) = (PollStep::Done, 0);
            for &(held, rolled, now) in ticks {
                let gap = rolled.then(|| (now - std::mem::replace(&mut before, now)) as u32);
                p.saw_unknown_input(gap, 240, held, false, wanted, now);
                last = p.step(held, false, wanted, now);
            }
            last
        };
        let run = |ticks: &[(Mods, bool, u64)]| watch(ONLY_CTRL, ticks);
        let (down, up) = (|rolled, now| (ctrl, rolled, now), |now| (none, true, now));
        assert_eq!(
            run(&[down(false, 0), down(true, 50), down(false, 60), up(100)]),
            PollStep::Done,
            "lăn chuột"
        );
        assert_eq!(
            run(&[down(false, 0), down(true, 50), up(60)]),
            PollStep::Fire(1),
            "chính là lúc thả phím"
        );
        assert_eq!(
            run(&[down(false, 0), down(true, 260), down(true, 290), up(300)]),
            PollStep::Fire(1),
            "phím đang giữ tự lặp"
        );
        let both = Mods::of(CTRL_SHIFT);
        let run = |ticks: &[(bool, u64)], end| {
            let mut all = vec![(both, false, 0)];
            all.extend(ticks.iter().map(|&(rolled, now)| (both, rolled, now)));
            all.push((none, true, end));
            watch(CTRL_SHIFT, &all)
        };
        assert_eq!(
            run(&[(true, 200), (false, 210)], 400),
            PollStep::Done,
            "Ctrl+Shift+lăn"
        );
        assert_eq!(
            run(&[(true, 60), (false, 70)], 120),
            PollStep::Fire(1),
            "chuột nhích trong lúc bấm nhanh"
        );
        let repeats: Vec<_> = (0..12).map(|i| (true, 500 + i * 31)).collect();
        assert_eq!(run(&repeats, 880), PollStep::Fire(1), "phím giữ tự lặp");
        let mut rolled = repeats.clone();
        rolled.insert(4, (true, 500 + 3 * 31 + 16));
        assert_eq!(
            run(&rolled, 880),
            PollStep::Done,
            "lăn giữa lúc phím tự lặp"
        );
    }

    /// Phần mềm khác nhận Ctrl+Shift+phím làm phím nóng thì phím ấy không tới ứng dụng: chỉ thấy có thêm hai lần
    /// nhập, lúc bấm và lúc thả. Chuột nhích ở mép màn hình thì chỉ một lần, hoặc cả tràng sát nhau.
    #[test]
    fn a_quick_hotkey_of_another_program_is_not_a_toggle() {
        let (both, none) = (Mods::of(CTRL_SHIFT), Mods::default());
        // Từng lần nhập lạ: lúc nào, cách lần trước đó bao nhiêu mili giây.
        let run = |inputs: &[(u64, u32)]| {
            let mut p = ChordPoll::default();
            for now in (0..=130).step_by(10) {
                let rolled = inputs.iter().find(|i| i.0 == now).map(|i| i.1);
                p.saw_unknown_input(rolled, 240, both, false, CTRL_SHIFT, now);
                p.step(both, false, CTRL_SHIFT, now);
            }
            p.step(none, false, CTRL_SHIFT, 140)
        };
        assert_eq!(run(&[(40, 40), (90, 50)]), PollStep::Done, "phím nóng");
        assert_eq!(run(&[(60, 60)]), PollStep::Fire(1), "chuột nhích");
        let push = [(60, 60), (70, 10), (80, 8), (90, 10), (100, 9)];
        assert_eq!(run(&push), PollStep::Fire(1), "chuột tì vào mép");
    }

    /// Hỏi bàn phím lần lượt cho cả một dải mã phím là cách của phần mềm ghi phím: không chỗ nào trong bộ gõ được
    /// làm vậy. Phím chữ thì đợi Windows đưa tới.
    #[test]
    fn the_keyboard_is_never_read_key_by_key() -> std::io::Result<()> {
        let mut asked = 0;
        for crate_dir in ["tsf", "settings", "keyboard", "setup", "config"] {
            let dir = format!("{}/../{crate_dir}/src", env!("CARGO_MANIFEST_DIR"));
            for entry in std::fs::read_dir(dir)? {
                let path = entry?.path();
                let text = std::fs::read_to_string(&path)?;
                // Bỏ ghi chú và phần bài thử, rồi xem từng hàm.
                let code = text.split("#[cfg(test)]").next().unwrap_or_default();
                let code: Vec<&str> = (code.lines())
                    .map(|l| l.split("//").next().unwrap_or_default())
                    .collect();
                for body in code.join("\n").split("fn ") {
                    if !body.contains("GetAsyncKeyState(") {
                        continue;
                    }
                    asked += 1;
                    // `1u16..=254`: hai đầu đều là con số.
                    let digit = |c: char| c.is_ascii_digit();
                    let range = body.match_indices("..").any(|(at, _)| {
                        let (from, to) = body.split_at(at);
                        let from = from.rsplit(|c: char| !c.is_alphanumeric() && c != '_');
                        let to = to.trim_start_matches(['.', '=']);
                        to.starts_with(digit) && from.take(1).any(|n| n.starts_with(digit))
                    });
                    assert!(
                        !range,
                        "{}: {}",
                        path.display(),
                        body.lines().next().unwrap_or_default()
                    );
                }
            }
        }
        assert!(asked > 3, "bài thử không đo được gì");
        Ok(())
    }

    #[test]
    fn a_cancelled_chord_waits_for_the_next_press() {
        let mut c = ToggleChord::default();
        c.key_down(CTRL, false, Mods::default(), ONLY_CTRL, 0);
        c.cancel();
        assert!(!c.key_up(CTRL, ONLY_CTRL, 10));
        c.key_down(CTRL, false, Mods::default(), ONLY_CTRL, 100);
        assert!(c.key_up(CTRL, ONLY_CTRL, 110));
    }

    #[test]
    fn a_chord_is_counted_once_by_the_two_detectors() {
        let (both, none) = (Mods::of(CTRL_SHIFT), Mods::default());
        // Mỗi lần giữ đủ tổ hợp: sự kiện thả phím đã tới trước lúc bộ dò này kết luận chưa.
        let left = |chords: &[bool]| {
            let mut p = ChordPoll::default();
            for (n, &told) in (0..).zip(chords) {
                p.step(both, false, CTRL_SHIFT, n * 100);
                if told {
                    p.toggled();
                }
                p.step(Mods::key(CTRL), false, CTRL_SHIFT, n * 100 + 50);
            }
            p.step(none, false, CTRL_SHIFT, 1000)
        };
        assert_eq!(left(&[true]), PollStep::Done);
        assert_eq!(left(&[false]), PollStep::Fire(1));
        assert_eq!(left(&[true, true]), PollStep::Done);
        assert_eq!(
            left(&[true, false]),
            PollStep::Fire(1),
            "máy khựng giữa hai lần"
        );
        assert_eq!(left(&[false, false]), PollStep::Fire(2));
        // Nhịp dò tới muộn, không thấy lần giữ phím mà sự kiện đã đổi.
        let mut p = ChordPoll::default();
        p.toggled();
        assert_eq!(p.step(none, false, CTRL_SHIFT, 0), PollStep::Done);
    }

    #[test]
    fn scrolling_is_not_toggling() {
        for wanted in [ONLY_CTRL, CTRL_SHIFT] {
            let mut p = ChordPoll::default();
            p.step(Mods::of(wanted), false, wanted, 0);
            p.spoil();
            p.step(Mods::of(wanted), false, wanted, 10);
            assert_eq!(p.step(Mods::default(), false, wanted, 20), PollStep::Done);
            // Lần sau lại đổi được.
            p.step(Mods::of(wanted), false, wanted, 100);
            assert!(!p.refuses());
            assert_eq!(
                p.step(Mods::default(), false, wanted, 110),
                PollStep::Fire(1)
            );
        }
    }

    #[test]
    fn poll_counts_clean_chords() {
        for wanted in [CTRL_SHIFT, ALT_SHIFT] {
            let all = Mods::of(wanted);
            let one = all.without(Mods::key(SHIFT));
            let none = Mods::default();
            let run = |steps: &[(Mods, bool)]| {
                let mut p = ChordPoll::default();
                for &(held, other) in steps {
                    assert_eq!(p.step(held, other, wanted, 0), PollStep::Continue);
                }
                p.step(none, false, wanted, 0)
            };
            let clean = |held| (held, false);
            assert_eq!(
                run(&[clean(one), clean(all), clean(one)]),
                PollStep::Fire(1)
            );
            assert_eq!(
                run(&[one, all, all, one, all, all, one].map(clean)),
                PollStep::Fire(2)
            );
            // Ctrl+Shift+T bấm như người: thả T trước, vẫn còn giữ Ctrl+Shift một lúc.
            assert_eq!(
                run(&[(all, false), (all, true), (all, false)]),
                PollStep::Done
            );
            assert_eq!(run(&[(all, true)]), PollStep::Done);
            assert_eq!(run(&[(one, true), (one, false)]), PollStep::Done);
            // Phím chữ gõ trước chưa kịp nhả.
            assert_eq!(run(&[(one, true), (all, false)]), PollStep::Fire(1));
        }
    }
}
