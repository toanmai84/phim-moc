//! Lõi xử lý gõ tiếng Việt của Phím Mộc.
//!
//! Thiết kế:
//! - Mỗi từ giữ **chuỗi phím gốc**; mỗi phím mới thì tính lại toàn bộ từ.
//! - Backspace = bỏ chữ cuối nhìn thấy: tìm chuỗi phím cho ra phần còn lại.
//! - Kết quả trả về là một [`Edit`]: số ký tự cần xoá + chuỗi cần chèn,
//!   để lớp nền tảng (TSF, hook…) áp vào văn bản.
//!
//! Crate này không phụ thuộc Windows, không dùng `unsafe` và không được panic
//! với bất kỳ chuỗi phím nào (có property test kiểm tra).
//!
//! ```
//! use phimmoc_engine::{convert, Options};
//! assert_eq!(convert("Tieengs Vieejt", &Options::default()), "Tiếng Việt");
//! ```

#![forbid(unsafe_code)]

mod capital;
mod charset;
mod compose;
mod english;
mod formula;
#[cfg(test)]
mod golden;
mod letters;
mod macros;
mod mend;
mod quick;
mod real;
mod rescue;
mod sentence;
mod spell;
mod syllable;
mod words;

pub use capital::starts_sentence;
pub use charset::{Charset, convert_charset, detect_charset, read_charset};
pub use letters::{LetterStyle, restyle};
pub use macros::{
    MAX_MACRO_NAME, MAX_MACRO_TEXT, MacroError, Macros, Refused, Symbols, ends_macro, fill_time,
    glues_word, is_function_name,
};
pub use rescue::{Extent, Rescue, Rescuer};
pub use sentence::Earlier;

/// Số phím tối đa của một từ. Quá số này engine ngừng xử lý từ đó
/// (cho phím đi thẳng) để không tốn thời gian với chuỗi rất dài.
pub const MAX_WORD_KEYS: usize = 32;

/// Kiểu gõ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InputMethod {
    #[default]
    Telex,
    /// Telex nhưng `w` đứng riêng không thành "ư".
    SimpleTelex,
    Vni,
}

/// Kiểu đặt dấu thanh.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ToneStyle {
    /// Kiểu cũ: òa, úy
    Old,
    /// Kiểu mới: oà, uý
    #[default]
    Modern,
}

/// Tuỳ chọn của engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub input_method: InputMethod,
    pub tone_style: ToneStyle,
    /// Cho phép đặt dấu thanh sau phụ âm cuối (ví dụ "hoanf" → "hoàn").
    pub free_marking: bool,
    /// Âm tiết không hợp lệ thì trả lại nguyên chữ đã gõ.
    pub spell_check: bool,
    /// Telex: phím `[` ra "ơ", `]` ra "ư". Gõ đúp thì ra chính dấu ngoặc.
    pub bracket_vowels: bool,
    /// Gõ nhanh phụ âm: "cca" → cha, "fa" → pha, "nhah" → nhanh, "cag" → cang.
    pub quick_consonants: bool,
    /// Gõ xong từ thì sửa chữ viết sai chính tả: "suy nghỉ" → suy nghĩ, "sữa chữa" → sửa chữa.
    pub fix_spelling: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            input_method: InputMethod::default(),
            tone_style: ToneStyle::default(),
            free_marking: true,
            spell_check: true,
            bracket_vowels: false,
            quick_consonants: false,
            fix_spelling: true,
        }
    }
}

/// Thay đổi cần áp vào văn bản sau mỗi phím.
///
/// Đơn vị là ký tự Unicode (scalar). Mọi chữ tiếng Việt dựng sẵn đều nằm trong
/// BMP nên một ký tự cũng là một đơn vị UTF-16.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Edit {
    /// Số ký tự cần xoá trước con trỏ.
    pub delete: usize,
    /// Chuỗi cần chèn sau khi xoá.
    pub insert: String,
}

impl Edit {
    /// Áp thay đổi vào cuối một chuỗi (dùng cho test và nền tảng đơn giản).
    pub fn apply_to(&self, text: &mut String) {
        for _ in 0..self.delete {
            if text.pop().is_none() {
                break;
            }
        }
        text.push_str(&self.insert);
    }
}

/// Engine xử lý một từ đang gõ.
#[derive(Debug, Default, Clone)]
pub struct Engine {
    options: Options,
    /// Các phím gốc của từ hiện tại.
    keys: Vec<char>,
    /// Chuỗi đang hiển thị cho từ hiện tại.
    shown: String,
    /// Từ hiện tại đã quá [`MAX_WORD_KEYS`]: cho phím đi thẳng đến hết từ.
    overflow: bool,
    /// Sau khi xoá lùi, không chuỗi phím nào ra được chữ còn lại ("oocf"): `keys` là chính chữ đó,
    /// hiện nguyên và gõ thêm gì thì nối vào. Cũng dùng cho từ tiếng Anh đang xoá dở ("horro")
    /// và từ mà người dùng đã bỏ hết dấu.
    literal: bool,
    /// Từ sắp gõ dính liền một chữ số: "w" mở đầu là đơn vị watt ("65w"), không phải "ư".
    after_digit: bool,
    /// Ngay trước từ đang gõ là một từ viết thường và một dấu cách.
    after_small: bool,
    /// Đang kể tên các chữ cái ("á, à, ả, ã", "chữ ẹ", "dấu ngã: ã").
    after_letter: bool,
    /// Các từ đứng trước trong câu, để nhận ra câu tiếng Anh.
    sentence: sentence::Sentence,
    /// Dòng đang gõ có phải công thức bảng tính không.
    formula: formula::Formula,
    /// Các từ tiếng Anh mà người dùng đã phải tự sửa.
    taught: words::Taught,
    /// Ô nhập không cho sửa lại từ đã chốt (xem [`Engine::set_final`]).
    is_final: bool,
    /// Các từ đứng ngay trước, để sửa chính tả.
    nearby: spell::Nearby,
    /// Phím của từ vừa chốt mà đã được sửa chính tả, và chữ đã sửa.
    spelled: Option<(String, String)>,
    /// Đang gõ tiếp một từ đã được sửa ("tron" → "trong"): các phím người dùng đã gõ. Phím kế ghép với chúng ra
    /// một từ thật ("trong") thì đó mới là từ định gõ, không phải "trongg".
    misspelt: Option<Vec<char>>,
}

impl Engine {
    pub fn new(options: Options) -> Self {
        Self {
            options,
            ..Self::default()
        }
    }

    pub fn options(&self) -> &Options {
        &self.options
    }

    pub fn set_options(&mut self, options: Options) {
        self.options = options;
        self.reset();
        self.forget_sentence();
    }

    /// Từ chốt rồi là không sửa lại được (Excel, Notepad++, Telegram…): nền tảng bỏ qua kết quả của
    /// [`end_word`](Self::end_word), nên chỉ để nguyên phím từ nào đã đủ chắc là tiếng Anh.
    pub fn set_final(&mut self, is_final: bool) {
        self.is_final = is_final;
    }

    /// Chuỗi đang hiển thị của từ hiện tại.
    pub fn current_word(&self) -> &str {
        &self.shown
    }

    /// Các phím gốc của từ hiện tại (rỗng nếu từ đã quá dài).
    pub fn current_keys(&self) -> String {
        self.keys.iter().collect()
    }

    /// Phím này có thuộc từ đang gõ không (theo kiểu gõ hiện tại).
    /// Phím không thuộc từ thì nền tảng nên kết thúc từ và cho phím đi tiếp.
    pub fn accepts_key(&self, key: char) -> bool {
        // Từ quá dài thì `keys` trống: dấu ngoặc không được mở một từ mới ở giữa.
        compose::continues_word(&self.keys, key, &self.options)
            && !(self.overflow && !key.is_ascii_alphanumeric())
    }

    /// Kết thúc từ hiện tại (Space, Enter, click chuột, đổi cửa sổ…).
    pub fn reset(&mut self) {
        self.keys.clear();
        self.shown.clear();
        self.overflow = false;
        self.literal = false;
        self.after_digit = false;
        self.misspelt = None;
    }

    /// Từ sắp gõ dính liền một chữ số không đi qua [`push_key`](Self::push_key).
    pub fn follows_digit(&mut self) {
        self.after_digit = true;
    }

    /// Từ hiện tại đã quá dài, phím đi thẳng đến hết từ.
    pub fn is_overflowing(&self) -> bool {
        self.overflow
    }

    /// Phần đầu của một từ quá dài vừa được chốt: phần còn lại vẫn thuộc từ đó, cho phím đi thẳng
    /// tới khi [`reset`](Self::reset).
    pub fn skip_rest_of_word(&mut self) {
        self.reset();
        self.overflow = true;
    }

    /// Nhận một phím ký tự và trả về thay đổi cần áp.
    ///
    /// Phím không thuộc từ (dấu cách, dấu câu, chữ ngoài ASCII…) kết thúc từ
    /// hiện tại và được chèn nguyên.
    pub fn push_key(&mut self, key: char) -> Edit {
        let literal = Edit {
            delete: 0,
            insert: key.to_string(),
        };
        if !self.accepts_key(key) {
            let restored = self.restored(Some(key));
            if !self.keys.is_empty() {
                self.after_letter = is_letter(restored.as_deref().unwrap_or(&self.shown));
            }
            self.after_letter &= separates_letters(key);
            let earlier = self.end_word_as(key, restored.as_deref());
            let edit = if let Some(first) = earlier {
                let word = restored.as_deref().unwrap_or(&self.shown);
                let before = format!("{}{}{}", first.shown, first.gap, self.shown);
                let after = format!("{}{}{word}{key}", first.keys, first.gap);
                diff(&before, &after)
            } else if let Some(mut keys) = restored {
                keys.push(key);
                diff(&self.shown, &keys)
            } else {
                literal
            };
            self.after_small = key == ' ' && is_small(&self.shown);
            self.reset();
            self.after_digit = key.is_ascii_digit();
            return edit;
        }
        if self.overflow {
            return literal;
        }
        if self.keys.len() >= MAX_WORD_KEYS {
            self.keys.clear();
            self.shown.clear();
            self.overflow = true;
            return literal;
        }
        if self.keys.is_empty() && self.after_digit && matches!(key, 'w' | 'W') {
            self.literal = true;
        }
        if let Some(mut typed) = self.misspelt.take() {
            typed.push(key);
            if compose::makes_real_word(&typed, &self.options) {
                self.keys = typed;
                return self.recompute();
            }
            // "ng", "nh" tới bằng hai phím: "thững" sau "thữ" (đã sửa thành "thử") phải chờ thêm.
            self.misspelt = key.eq_ignore_ascii_case(&'n').then_some(typed);
        }
        self.keys.push(key);
        self.literal |= self.formula.claims(&self.keys, None);
        self.recompute()
    }

    /// Xử lý Backspace. Trả về `None` nếu engine không theo dõi từ nào
    /// (để nền tảng cho phím Backspace đi tiếp bình thường).
    ///
    /// Xoá đúng chữ cuối đang thấy ("tiếng" → "tiến", dù phím cuối là dấu sắc). Riêng từ
    /// đang hiện nguyên phím đã gõ thì bỏ phím cuối, để gõ nhầm một phím ("vieetjd") xoá đi
    /// là chữ có dấu trở lại.
    pub fn backspace(&mut self) -> Option<Edit> {
        self.misspelt = None;
        if self.overflow || self.keys.is_empty() {
            // Ứng dụng tự xoá chữ đứng trước: không còn biết ở đó có gì.
            self.sentence = sentence::Sentence::default();
            self.formula.pop();
            self.nearby.pop();
            return None;
        }
        let mut target = self.shown.clone();
        target.pop();
        let raw = self.shown.chars().eq(self.keys.iter().copied());
        if raw {
            let english = compose::is_english(&self.keys, &self.options);
            self.keys.pop();
            let shown = compose::transform(&self.keys, &self.options);
            if shown == target && target.is_ascii() {
                self.literal = false;
            } else {
                self.literal |= english;
            }
        } else {
            self.keys = compose::keys_for(&self.keys, &target, &self.options);
            let shown = compose::transform(&self.keys, &self.options);
            if shown != target && syllable::fold_tone(&shown) != syllable::fold_tone(&target) {
                self.keys = target.chars().collect();
                self.literal = true;
            }
        }
        let edit = self.recompute();
        if self.keys.is_empty() {
            self.literal = false;
        }
        Some(edit)
    }

    /// Bỏ hết dấu của từ đang gõ, trả lại nguyên các phím ("tét" → "test"); gõ tiếp thì nối thêm
    /// vào, không bỏ dấu nữa. `None`: từ không có gì để bỏ.
    pub fn undo_marks(&mut self) -> Option<Edit> {
        self.literal |= self.has_marks();
        self.has_marks().then(|| self.recompute())
    }

    /// Chữ đang hiện khác các phím đã gõ.
    pub fn has_marks(&self) -> bool {
        !self.overflow && !self.shown.chars().eq(self.keys.iter().copied())
    }

    /// Từ vừa gõ xong cần đổi khi chốt: có dấu nhưng không phải tiếng Việt ("yés", "ủe") thì về các phím đã
    /// gõ; gõ lỡ tay ("vietj", "chwua") hay viết sai chính tả ("cũa") thì thành chữ đúng. Từ bình thường thì
    /// `None`.
    /// `next`: ký tự của phím kết thúc từ, nếu có. Không có thì chỉ trả về nguyên phím.
    pub fn restored(&self, next: Option<char>) -> Option<String> {
        if self.literal {
            return None;
        }
        if self.formula.claims(&self.keys, next) {
            return self.has_marks().then(|| self.current_keys());
        }
        let composed = compose::compose(&self.keys, &self.options);
        let english = self.knows_english()
            && (self
                .sentence
                .wants_raw(&self.keys, &self.shown, next, self.is_final)
                || self.sentence.is_initial(&self.keys, next)
                || self.is_taught()
                || self.nearby.ends_with_file_name()
                    && english::is_one_of(english::EXTENSIONS, &self.keys)
                    && !self.sentence.is_typed_again(&self.keys)
                || compose::is_plural_code(&self.keys, &composed)
                    && !self.sentence.is_typed_again(&self.keys))
            || self.is_vni_code();
        // Dính liền chữ số, "_", "@" thì là tên: "lieux2", "tiens_1".
        let ends = next.is_some_and(|c| !c.is_ascii_digit() && !matches!(c, '_' | '@'));
        // Xoá từ đã được sửa rồi gõ lại y như vậy: người dùng muốn đúng các phím đó.
        let mends = ends && !english && !self.sentence.is_typed_again(&self.keys);
        if mends && let Some(keys) = mend::mend_composed(&self.keys, &composed, &self.options) {
            let mended = compose::transform(&keys, &self.options);
            return self.fix_spelling(&mended, next).or(Some(mended));
        }
        compose::raw_if_unfinished(&self.keys, &composed, next, &self.options)
            .or_else(|| {
                let made_up = self.knows_english()
                    && !self.sentence.is_typed_again(&self.keys)
                    && compose::is_made_up(&self.keys, &composed);
                (english || made_up).then(|| self.current_keys())
            })
            .or_else(|| {
                let sure = mends && composed.is_ok();
                sure.then(|| self.fix_spelling(&self.shown, next)).flatten()
            })
    }

    fn fixes_spelling(&self) -> bool {
        self.options.spell_check && self.options.fix_spelling
    }

    fn fix_spelling(&self, text: &str, next: Option<char>) -> Option<String> {
        let next = next.filter(|_| self.fixes_spelling())?;
        self.nearby.fix(text, next, &self.options)
    }

    /// Chữ của từ vừa gõ xong khi chưa sửa chính tả.
    fn unfixed(&self) -> String {
        mend::mend(&self.keys, &self.options).map_or_else(
            || self.shown.clone(),
            |keys| compose::transform(&keys, &self.options),
        )
    }

    /// Lần trước gõ từ này, người dùng đã phải tự trả nó về tiếng Anh.
    fn is_taught(&self) -> bool {
        self.taught.has(&self.keys, self.sentence.word_before())
            && !self.sentence.is_typed_again(&self.keys)
    }

    /// Người dùng vừa nhờ chữa câu. Nếu đó là một từ tiếng Anh lẻ thì từ sau gõ nó sẽ giữ nguyên phím; bảo trả
    /// lại như cũ thì quên. Từ mà chữ Việt cùng phím ngày nào cũng gõ thì không nhớ. Chỉ nhớ trong bộ nhớ, tới
    /// khi bỏ engine này.
    pub fn heed(&mut self, rescue: &Rescue) {
        match &rescue.lesson {
            Some((word, true)) => self.taught.learn(word),
            Some((word, false)) => self.taught.forget(&word.chars().collect::<Vec<_>>()),
            None => {}
        }
    }

    /// Từ vừa gõ xong hiện chữ `text`: rút ra điều người dùng vừa dạy.
    fn learn_from(&mut self, text: &str) {
        if text.is_ascii() {
            // "Lisst" → list, hay bỏ hết dấu bằng phím tắt.
            let undone = self.literal || !text.chars().eq(self.keys.iter().copied());
            if undone && !self.keys.is_empty() {
                self.taught.learn(text);
            }
        } else if self.sentence.is_typed_again(&self.keys) {
            self.taught.forget(&self.keys);
        }
    }

    /// Kiểu VNI: chữ số là của một mã ("A4", "lớp A2", "core i5"), không phải phím dấu.
    fn is_vni_code(&self) -> bool {
        if !self.options.spell_check || self.after_letter || self.keys.len() < 2 {
            return false;
        }
        if compose::is_sheet_size(&self.keys, &self.options) {
            // "Ầm ĩ", "ồn ã" là từ ghép.
            return !matches!(self.nearby.last().as_str(), "ầm" | "ồn");
        }
        self.after_small && compose::is_label(&self.keys, &self.options)
            || compose::is_room_or_size(&self.keys, &self.nearby.last(), &self.options)
            || compose::is_processor(&self.keys, &self.options)
                && matches!(
                    self.nearby.last().as_str(),
                    "core" | "cpu" | "chip" | "intel"
                )
    }

    /// Chữ đứng trước từ đang gõ, để nhận ra câu tiếng Anh. `cut`: chữ bị cắt ngang ở đầu.
    /// `keys`: phím gốc của từ ngay trước, nếu còn nhớ.
    pub fn read_before(&mut self, text: &str, cut: bool, keys: Option<&str>) {
        self.sentence = sentence::Sentence::default();
        self.formula = formula::Formula::read(text, cut);
        self.after_small = text
            .strip_suffix([' ', '\u{a0}'])
            .and_then(|text| text.rsplit(|c: char| !c.is_alphabetic()).next())
            .is_some_and(is_small);
        self.after_letter = text
            .trim_end_matches(separates_letters)
            .rsplit(|c: char| !c.is_alphabetic())
            .next()
            .is_some_and(is_letter);
        self.nearby.read(text, keys.is_some(), self.is_final);
        // Từ ngay trước đã được sửa chính tả: phím của nó không ra chữ đang thấy.
        let keys = keys.filter(|k| {
            let fixed = |(typed, word): &(String, String)| {
                let text = text.trim_end_matches(|c: char| !c.is_alphabetic());
                typed == k && text.to_lowercase().ends_with(&word.to_lowercase())
            };
            !self.spelled.as_ref().is_some_and(fixed)
        });
        if self.knows_english() {
            self.sentence.read(text, cut, keys, &self.options);
        } else {
            self.sentence.notice_deleted(text, keys, &self.options);
        }
    }

    /// Từ đang gõ chắc chắn mở đầu văn bản, dù [`set_final`](Self::set_final) nói là không đọc được chữ đứng trước:
    /// chữ hoa của nó không phải là tên riêng.
    pub fn opens_text(&mut self) {
        self.nearby.open();
    }

    /// Từ hiện tại sắp được chốt vì ký tự `next`, hoặc `next` đứng ngoài mọi từ: ghi nhận để hiểu
    /// các từ sau. Đọc lại được văn bản thì [`read_before`](Self::read_before) đúng hơn.
    ///
    /// Trả về từ ngay trước nếu từ vừa xong cho thấy nó là tiếng Anh, hay viết sai chính tả: nền tảng nên thay
    /// nó bằng [`Earlier::keys`].
    pub fn end_word(&mut self, next: char) -> Option<Earlier> {
        let restored = self.restored(Some(next));
        self.end_word_as(next, restored.as_deref())
    }

    /// Như [`end_word`](Self::end_word), khi đã có sẵn kết quả của [`restored`](Self::restored).
    fn end_word_as(&mut self, next: char, restored: Option<&str>) -> Option<Earlier> {
        let in_formula = self.formula.claims(&self.keys, Some(next));
        self.keys.iter().for_each(|&key| self.formula.push(key));
        self.formula.push(next);
        let misspelt = self.end_spelling(next, restored, in_formula);
        if in_formula {
            // Tên ô, tên hàm không nói lên câu văn quanh đó là tiếng gì.
            self.sentence = sentence::Sentence::default();
            return None;
        }
        if !self.knows_english() {
            return misspelt;
        }
        let mut earlier = None;
        if self.overflow {
            self.forget_sentence();
        } else if !self.keys.is_empty() {
            let text = restored.unwrap_or(&self.shown).to_owned();
            self.learn_from(&text);
            earlier = self.sentence.finish(&self.keys, &text, &self.options);
        }
        self.sentence.separate(next);
        earlier.or(misspelt)
    }

    /// Phần việc của [`end_word`](Self::end_word) cho chính tả. Trả về từ ngay trước nếu nó viết sai.
    fn end_spelling(
        &mut self,
        next: char,
        restored: Option<&str>,
        in_formula: bool,
    ) -> Option<Earlier> {
        // Thêm dấu ngăn sau từ vừa sửa ("Nguyễn ("): xoá lùi về vẫn phải mở lại được nó.
        if !self.keys.is_empty() || self.overflow {
            self.spelled = None;
        }
        if self.overflow {
            self.nearby.forget();
            return None;
        }
        if self.keys.is_empty() {
            self.nearby.push("", "", next, false);
            return None;
        }
        let word = restored.unwrap_or(&self.shown).to_owned();
        if !self.fixes_spelling() {
            // Tắt sửa chính tả thì vẫn cần biết từ đứng trước ("ầm ĩ" ở VNI).
            self.nearby.push(&word, &word, next, false);
            return None;
        }
        let raw = word.chars().eq(self.keys.iter().copied());
        let typed = match restored {
            Some(_) if !raw => self.unfixed(),
            _ => word.clone(),
        };
        if typed != word {
            self.spelled = Some((self.current_keys(), word.clone()));
        }
        let earlier = (!self.is_final && !in_formula)
            .then(|| self.nearby.revise(&word, &self.options))
            .flatten();
        let own = !self.literal && !in_formula && !self.sentence.is_typed_again(&self.keys);
        self.nearby.push(&typed, &word, next, own);
        earlier.map(|(shown, keys)| Earlier {
            shown,
            keys,
            gap: ' ',
        })
    }

    /// Như [`end_word`](Self::end_word), nhưng `word` là từ cuối và chưa có gì theo sau: chỉ xem nó có cho biết
    /// từ ngay trước viết sai, hay đã bị sửa oan, không.
    pub(crate) fn revised_by(&mut self, word: &str) -> Option<Earlier> {
        if !self.fixes_spelling() || self.overflow || self.keys.is_empty() || self.is_final {
            return None;
        }
        let (shown, keys) = self.nearby.revise(word, &self.options)?;
        Some(Earlier {
            shown,
            keys,
            gap: ' ',
        })
    }

    /// Không biết chữ đứng trước là gì.
    pub fn forget_sentence(&mut self) {
        self.sentence = sentence::Sentence::default();
        self.formula = formula::Formula::default();
        self.nearby.forget();
    }

    /// Phím dấu của VNI là chữ số: từ tiếng Anh không bao giờ bị bỏ dấu.
    fn knows_english(&self) -> bool {
        self.options.spell_check && self.options.input_method != InputMethod::Vni
    }

    /// Gõ tiếp một từ đã chốt: `keys` là phím gốc lúc chốt, `text` là chữ còn lại trong văn
    /// bản (có thể đã bị xoá bớt ở cuối, hoặc được ứng dụng viết hoa, viết thường).
    /// Không khớp thì engine về trạng thái trống và trả về `false`.
    pub fn resume(&mut self, keys: &str, text: &str) -> bool {
        // Ô ép viết hoa ("HỌ TÊN" trên các trang khai thông tin) hay viết thường (tên đăng nhập)
        // đổi cả từ; Word chỉ đổi chữ đầu.
        self.resume_cased(keys, text)
            || (!text.chars().any(char::is_lowercase)
                && self.resume_cased(
                    &keys.chars().map(|k| self.raise(k)).collect::<String>(),
                    text,
                ))
            || (!text.chars().any(char::is_uppercase)
                && self.resume_cased(&keys.to_ascii_lowercase(), text))
    }

    /// Phím này khi viết hoa.
    fn raise(&self, key: char) -> char {
        match key {
            '[' if self.options.bracket_vowels => '{',
            ']' if self.options.bracket_vowels => '}',
            key => key.to_ascii_uppercase(),
        }
    }

    fn resume_cased(&mut self, keys: &str, text: &str) -> bool {
        if self.resume_keys(keys, text) {
            return true;
        }
        if let Some((typed, word)) = &self.spelled
            && typed.eq_ignore_ascii_case(keys)
        {
            let whole = word.chars().count() == text.chars().count();
            let mut typed: Vec<char> = typed.chars().collect();
            let keys: String = compose::keys_for(&[], word, &self.options).iter().collect();
            if self.resume_keys(&keys, text) {
                // Ứng dụng có thể đã viết hoa chữ đầu.
                if let (Some(old), Some(&now)) = (typed.first_mut(), self.keys.first())
                    && old.eq_ignore_ascii_case(&now)
                {
                    *old = now;
                }
                self.misspelt = whole.then_some(typed);
                return true;
            }
        }
        let typed: Vec<char> = keys.chars().collect();
        // Từ đã được sửa lúc chốt ("vietj" → "việt"): gõ tiếp như thể đã gõ đúng từ đầu.
        mend::mend(&typed, &self.options)
            .is_some_and(|keys| self.resume_keys(&keys.iter().collect::<String>(), text))
    }

    fn resume_keys(&mut self, keys: &str, text: &str) -> bool {
        self.reset();
        let is_upper = |text: &str| text.chars().next().is_some_and(char::is_uppercase);
        self.keys = keys.chars().take(MAX_WORD_KEYS).collect();
        self.recompute();
        // Ứng dụng đã viết hoa chữ đầu. "wW" thì tự nó đã ra "W".
        if let (true, Some(&first)) = (is_upper(text) && !is_upper(&self.shown), self.keys.first())
        {
            self.keys[0] = self.raise(first);
            self.recompute();
        }
        let len = text.chars().count();
        while self.shown.chars().count() > len {
            let before = self.shown.chars().count();
            if self.backspace().is_none() || self.shown.chars().count() >= before {
                break;
            }
        }
        let mut same = !text.is_empty() && self.shown == text;
        if !same
            && self.keys.iter().copied().eq(text.chars())
            && compose::lacks_more(&self.keys, &self.options)
        {
            // Quên dấu thanh nên bị trả lại nguyên phím: gõ thêm dấu thì ghép tiếp.
            text.clone_into(&mut self.shown);
            same = true;
        }
        if !same && !text.is_empty() && keys.starts_with(text) {
            // Từ đã chốt nguyên phím ([`Self::restored`]) rồi bị xoá bớt.
            self.keys = text.chars().collect();
            self.recompute();
            same = self.shown == text;
        }
        if !same {
            self.reset();
        }
        same
    }

    fn recompute(&mut self) -> Edit {
        let next = if self.literal {
            self.keys.iter().collect()
        } else {
            compose::transform(&self.keys, &self.options)
        };
        let edit = diff(&self.shown, &next);
        self.shown = next;
        edit
    }
}

/// Một từ viết thường cả.
fn is_small(word: &str) -> bool {
    !word.is_empty() && word.chars().all(char::is_lowercase)
}

/// Một nguyên âm có dấu đứng riêng ("ả"), hoặc từ đi trước một chữ cái ("chữ", "dấu ngã").
fn is_letter(word: &str) -> bool {
    let mut chars = word.chars();
    let alone = chars.next().is_some_and(|c| !c.is_ascii()) && chars.next().is_none();
    let word = word.to_lowercase();
    alone || ["chữ", "vần", "âm", "dấu", "ngã", "hỏi"].contains(&word.as_str())
}

/// Dấu câu đứng giữa các chữ cái đang được kể tên.
fn separates_letters(c: char) -> bool {
    matches!(c, ' ' | '\u{a0}' | ',' | ';' | ':' | '/' | '-' | '(' | '"')
}

/// Gõ cả một chuỗi qua engine và trả về văn bản thu được.
pub fn convert(input: &str, options: &Options) -> String {
    let mut engine = Engine::new(options.clone());
    engine.read_before("", false, None);
    let mut out = String::new();
    for key in input.chars() {
        engine.push_key(key).apply_to(&mut out);
    }
    out
}

/// Tính thay đổi tối thiểu để biến `old` thành `new` (giữ phần đầu chung).
fn diff(old: &str, new: &str) -> Edit {
    let common = old
        .chars()
        .zip(new.chars())
        .take_while(|(a, b)| a == b)
        .count();
    Edit {
        delete: old.chars().count().saturating_sub(common),
        insert: new.chars().skip(common).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts(method: InputMethod) -> Options {
        Options {
            input_method: method,
            ..Options::default()
        }
    }

    fn check(method: InputMethod, cases: &[(&str, &str)]) {
        let o = opts(method);
        for (input, expected) in cases {
            assert_eq!(convert(input, &o), *expected, "{method:?}: {input}");
        }
    }

    /// Gõ các phím này rồi dấu cách. `cut`: lỡ một dấu cách sau bấy nhiêu phím, xoá đi rồi gõ tiếp.
    fn typed_with_a_slip(keys: &[char], cut: Option<usize>, options: &Options) -> Option<String> {
        const ENGLISH: &[&str] = &[
            "aws", "ux", "oar", "born", "buys", "cheer", "des", "disc", "dir", "down", "hex",
            "hoax", "pawn", "pos", "risc", "sees", "soon", "torn", "trees",
        ];
        let mut engine = Engine::new(options.clone());
        engine.read_before("", false, None);
        let (first, rest) = keys.split_at(cut.unwrap_or(0));
        if !first.is_empty() {
            for &key in first {
                engine.push_key(key);
            }
            let typed = engine.current_keys();
            let word = engine
                .restored(Some(' '))
                .unwrap_or_else(|| engine.current_word().to_owned());
            engine.end_word(' ');
            engine.reset();
            engine.backspace();
            if !engine.resume(&typed, &word) {
                // Từ tiếng Anh hay mã ("a4") đã gõ xong thì không ghép tiếp.
                let is_code = word.ends_with(|c: char| c.is_ascii_digit()) && word.len() == 2;
                let kept = is_code || ENGLISH.contains(&word.as_str());
                return if kept { None } else { Some(word) };
            }
            engine.read_before("", false, None);
        }
        for &key in rest {
            engine.push_key(key);
        }
        let word = engine.restored(Some(' '));
        Some(word.unwrap_or_else(|| engine.current_word().to_owned()))
    }

    /// Chữ đã sửa ("tron" → "trong") hay đã trả về phím ("naw") mà quay lại gõ tiếp thì vẫn ra từ định gõ.
    #[test]
    fn a_slipped_space_changes_nothing() {
        let mut wrong = vec![];
        for method in [
            InputMethod::Telex,
            InputMethod::SimpleTelex,
            InputMethod::Vni,
        ] {
            let options = opts(method);
            for word in real::all() {
                let keys = compose::keys_for(&[], &word, &options);
                // "gếm" sai luật viết phụ âm đầu: bảng chỉ nhận cho rộng.
                if !keys.iter().all(char::is_ascii) || matches!(keys[..], ['g', 'e', ..]) {
                    continue;
                }
                let whole = typed_with_a_slip(&keys, None, &options).unwrap_or_default();
                for cut in 1..keys.len() {
                    let Some(slipped) = typed_with_a_slip(&keys, Some(cut), &options) else {
                        continue;
                    };
                    if slipped != whole {
                        let (a, b) = keys.split_at(cut);
                        let (a, b): (String, String) = (a.iter().collect(), b.iter().collect());
                        wrong.push(format!(
                            "{method:?}: {a} ⌫{b} -> {slipped}, không phải {whole}"
                        ));
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "{}\n{}", wrong.len(), wrong.join("\n"));
    }

    /// Quay lại từ đã sửa mà muốn thêm vào chính chữ đã sửa thì vẫn được.
    #[test]
    fn a_fixed_word_can_still_be_extended() {
        let options = Options::default();
        let slip = |first: &str, rest: &str| {
            let keys: Vec<char> = first.chars().chain(rest.chars()).collect();
            typed_with_a_slip(&keys, Some(first.chars().count()), &options)
        };
        assert_eq!(slip("tron", "g").as_deref(), Some("trong"));
        assert_eq!(slip("oon", "g").as_deref(), Some("ông"));
        assert_eq!(slip("naw", "m").as_deref(), Some("năm"));
        assert_eq!(slip("nghir", "x").as_deref(), Some("nghĩ"));
        assert_eq!(slip("nghanh", "f").as_deref(), Some("ngành"));
    }

    /// "Nguyeenr (" rồi xoá cả ngoặc lẫn dấu cách: từ đã sửa thành "Nguyễn" vẫn mở lại được.
    #[test]
    fn a_fixed_word_reopens_after_more_separators() {
        let mut engine = Engine::new(Options::default());
        for key in "Nguyeenr".chars() {
            engine.push_key(key);
        }
        let keys = engine.current_keys();
        assert_eq!(engine.restored(Some(' ')).as_deref(), Some("Nguyễn"));
        engine.end_word(' ');
        engine.reset();
        engine.end_word('(');
        engine.backspace();
        engine.backspace();
        assert!(engine.resume(&keys, "Nguyễn"));
        assert_eq!(engine.current_word(), "Nguyễn");
    }

    #[test]
    fn common_english_double_letters_survive() {
        for word in [
            "password",
            "PASSWORD",
            "Office",
            "officer",
            "sessions",
            "error",
            "errors",
            "message",
            "different",
            "miss",
            "missing",
            "possible",
            "sorry",
            "coffee",
            "current",
            "issue",
            "arrays",
            "tomorrow",
            "traffic",
            "mirror",
            "pass",
            "horror",
            "Russia",
            "Messi",
            "Nassr",
            "warrior",
            "offload",
            "lesser",
            "dessert",
            "loss",
            "tariff",
            "giraffes",
            "Larissa",
            "swiss",
            "www",
            "wwwroot",
        ] {
            let typed = format!("{word} ");
            assert_eq!(convert(&typed, &Options::default()), typed);
        }
        // Gõ đúp để huỷ dấu vẫn như cũ.
        for (typed, wanted) in [
            ("carr", "car"),
            ("off", "of"),
            ("tesst", "test"),
            ("ass", "as"),
            ("passte", "paste"),
            ("buss", "bus"),
            ("yess", "yes"),
            ("Loss", "Los"),
        ] {
            assert_eq!(convert(typed, &Options::default()), wanted, "{typed}");
        }
    }

    /// Các chuỗi mà người dùng những bộ gõ khác từng báo là gõ ra sai.
    /// Xoá lùi rồi gõ tiếp: không hiện chữ cái chưa ai gõ.
    #[test]
    fn backspacing_never_invents_a_letter() {
        for (keys, rest) in [("worr", "ld"), ("wrr", "ap"), ("wiss", "e")] {
            let mut engine = Engine::default();
            keys.chars().for_each(|k| drop(engine.push_key(k)));
            engine.backspace();
            rest.chars().for_each(|k| drop(engine.push_key(k)));
            assert!(
                !engine.current_word().contains('u'),
                "{keys}: {}",
                engine.current_word()
            );
        }
    }

    /// Từ tiếng Anh có chữ đúp: mỗi lần xoá lùi bớt đúng một chữ, xoá tới phần không còn nhầm được
    /// với dấu thì gõ tiếng Việt lại như thường.
    #[test]
    fn backspacing_an_english_word_removes_one_letter_at_a_time() {
        for word in ["horror", "password", "tariff", "www", "sorry"] {
            let mut engine = Engine::default();
            word.chars().for_each(|k| drop(engine.push_key(k)));
            for left in (0..word.len()).rev() {
                assert!(engine.backspace().is_some());
                assert_eq!(engine.current_word(), &word[..left]);
            }
        }
        let mut engine = Engine::default();
        "horror".chars().for_each(|k| drop(engine.push_key(k)));
        engine.backspace();
        engine.push_key('r');
        assert_eq!(engine.current_word(), "horror");
        (0..4).for_each(|_| drop(engine.backspace()));
        engine.push_key('f');
        assert_eq!(engine.current_word(), "hò");
    }

    /// Đuôi tên file dính liền tên.
    #[test]
    fn file_extensions_keep_their_letters() {
        let options = Options::default();
        for (typed, wanted) in [
            ("hinhf.gif ", "hình.gif "),
            ("file backup.tar.gz ", "file backup.tar.gz "),
            ("taif anh (1).rar ", "tài anh (1).rar "),
            ("lichj.ics, sources.list ", "lịch.ics, sources.list "),
            ("phim.ass ", "phim.ass "),
            // Câu mới thì vẫn là chữ Việt.
            ("xong. gif ", "xong. gì "),
            ("... gif ", "... gì "),
            ("hinhf.ddepj ", "hình.đẹp "),
        ] {
            assert_eq!(convert(typed, &options), wanted, "{typed}");
        }
    }

    /// Phải tự sửa "lít" về "list" một lần thì lần sau khỏi sửa.
    #[test]
    fn a_word_corrected_once_is_remembered() {
        let options = Options::default();
        for (typed, wanted) in [
            (
                "lisst cuar anh, cais list ddos ",
                "list của anh, cái list đó ",
            ),
            ("ddawtj rooom. moowr room ", "đặt room. mở room "),
            ("xem Lisst ddi, xem list ", "xem List đi, xem list "),
            // Chữ Việt ngày nào cũng gõ thì không nhớ.
            ("beeen nayf, been kia ", "been này, bên kia "),
            ("lisst ddos, mootj list xawng ", "list đó, một lít xăng "),
            // Không sửa thì như cũ.
            ("gửi list ", "gửi lít "),
        ] {
            assert_eq!(convert(typed, &options), wanted, "{typed}");
        }
        // Xoá đi gõ lại đúng từ đó: người dùng muốn chữ Việt, và từ nay lại là chữ Việt.
        let mut engine = Engine::new(options);
        let mut text = String::new();
        let mut typed = |engine: &mut Engine, keys: &str| {
            for key in keys.chars() {
                engine.push_key(key).apply_to(&mut text);
            }
            text.clone()
        };
        assert_eq!(typed(&mut engine, "lisst "), "list ");
        assert_eq!(typed(&mut engine, "cais list "), "list cái list ");
        engine.read_before("list cái ", false, Some("list"));
        assert_eq!(typed(&mut engine, "list ").split(' ').nth(3), Some("lít"));
        engine.read_before("cái ", false, None);
        assert_eq!(typed(&mut engine, "list ").split(' ').nth(4), Some("lít"));
    }

    #[test]
    fn a_field_that_cannot_be_corrected_gets_no_bold_guesses() {
        let typed = |line: &str, is_final: bool| {
            let mut engine = Engine::default();
            engine.set_final(is_final);
            let mut out = String::new();
            for key in line.chars() {
                if engine.accepts_key(key) {
                    engine.push_key(key);
                    continue;
                }
                let word = engine.restored(Some(key));
                out += word.as_deref().unwrap_or(engine.current_word());
                out.push(key);
                engine.end_word(key);
                engine.reset();
            }
            out
        };
        // Đoán hớ thì chờ từ sau để sửa; không sửa được thì đừng đoán.
        let line = "thank you for your email, been em ";
        assert_eq!(typed(line, false), "thank you for your email, been em ");
        assert_eq!(typed(line, true), "thank you for your email, bên em ");
        // Câu Anh rõ ràng thì đâu cũng giữ nguyên.
        for line in [
            "the list is on the last page of this book. ",
            "I know where the file is. ",
        ] {
            assert_eq!(typed(line, true), line);
        }
    }

    #[test]
    fn a_rescued_word_is_remembered_until_it_is_put_back() {
        let options = Options::default();
        let mut engine = Engine::new(options.clone());
        let mut rescuer = Rescuer::default();
        let typed = |engine: &mut Engine| {
            engine.read_before("cái ", false, None);
            let mut text = String::new();
            for key in "list".chars() {
                engine.push_key(key).apply_to(&mut text);
            }
            let word = engine.restored(None).unwrap_or(text);
            engine.reset();
            word
        };
        assert_eq!(typed(&mut engine), "lít");
        let rescue = rescuer.rescue("gửi em cái lít", Extent::Line, &options);
        rescue.iter().for_each(|rescue| engine.heed(rescue));
        assert_eq!(typed(&mut engine), "list");
        let back = rescuer.rescue("gửi em cái list", Extent::Line, &options);
        back.iter().for_each(|rescue| engine.heed(rescue));
        assert_eq!(typed(&mut engine), "lít");
    }

    #[test]
    fn undoing_the_marks_gives_the_keys_back() {
        let mut engine = Engine::default();
        assert_eq!(engine.undo_marks(), None);
        "Test".chars().for_each(|k| drop(engine.push_key(k)));
        let mut text = "Tét".to_string();
        engine
            .undo_marks()
            .into_iter()
            .for_each(|edit| edit.apply_to(&mut text));
        assert_eq!((text.as_str(), engine.current_word()), ("Test", "Test"));
        assert_eq!(engine.undo_marks(), None);
        engine.push_key('s');
        assert_eq!(engine.current_word(), "Tests");
        assert_eq!(engine.restored(Some(' ')), None);
        engine.push_key(' ');
        "vaf".chars().for_each(|k| drop(engine.push_key(k)));
        assert_eq!(engine.current_word(), "và");
    }

    #[test]
    fn words_reported_against_other_input_methods() {
        check(
            InputMethod::Telex,
            &[
                // Chữ viết tắt có "đ" không ở đầu; gõ thêm "d" thì huỷ.
                ("SDDT sddt", "SĐT sđt"),
                ("HDDLDD QDD plhdd", "HĐLĐ QĐ plhđ"),
                ("HddLDD HDDD", "HđLĐ HDD"),
                ("add odd address ", "add odd address "),
                ("UWCLN UWB WC wc ", "ƯCLN UWB WC wc "),
                // Phím dấu lặp lại ở xa không phải gõ đúp: không được mất chữ.
                (
                    "deeper seemed misuse versus ",
                    "deeper seemed misuse versus ",
                ),
                ("useEffect userEffect ", "useEffect userEffect "),
                ("rests dduowjcd ", "rests dduowjcd "),
                ("torr dataa momoo tesst ", "tor data momo test "),
                // Bỏ nhầm dấu rồi bỏ lại.
                ("dduoxwcj dduowxcj ", "được được "),
                ("texts nexts sorts ", "texts nexts sorts "),
                // Kéo dài chữ rồi mới bỏ dấu.
                ("vaoooof tuuuus hoaiiiif", "vàoooo túuuu hoàiiii"),
                ("quasaaaa nhesee dajaaa ", "quáaaa nhée dạaa "),
                ("ddeeee quaaaas DAJAAA ", "đeee quáaa DẠAA "),
                ("yeeees freeee cooool ", "yeees freeee coool "),
                // Dấu gõ trước rồi mới kéo dài một chữ.
                ("nayfy thowifi dduwowcjc ", "nàyy thờii đượcc "),
                ("chaofo lamfm thifi chiri ", "chàoo làmm thìi chỉi "),
                ("uwfu uwfuu dduru nhuwsuu ", "ừu ừuu đủu nhứuu "),
                ("mifngg quasa Daja nhese ", "mìngg quáa Dạa nhée "),
                ("Siri Miri guru ", "Siri Miri guru "),
                ("gifii gifiii giaf", "gìii gìiii già"),
                ("heyyy hmmms okkk", "heyyy hmmms okkk"),
                // Âm đầu z, dz; từ tiếng Anh thì để yên.
                ("zoo zaayj dzungx dzoo ", "zoo zậy dzũng dzô "),
                ("zero zoom Zalo ", "zero zoom Zalo "),
                ("Wi-Fi uwi guwir ", "Wi-Fi ưi gửi "),
                // Tên đánh số; từ Việt kèm số thì vẫn có dấu.
                ("test1 List2 ver3.0 ", "test1 List2 ver3.0 "),
                ("test lowps12 cos2 ", "test lớp12 có2 "),
                (
                    "test_case list_item test@abc ",
                    "test_case list_item test@abc ",
                ),
                ("tuwf_ddieenr ddepj@ ", "từ_điển đẹp@ "),
                ("is_valid max_size max_soos ", "is_valid max_size max_số "),
                // Dấu nháy chỉ đi với từ Anh.
                ("won't there's how's ", "won't there's how's "),
                ("won there how ", "ươn thể hơ "),
                // "w" dính liền chữ số là đơn vị watt; cách ra thì vẫn là "ư".
                ("65w 65W 5watt 5w. wa w ", "65w 65W 5watt 5w. ưa ư "),
                ("www.google.com USA Usa ", "www.google.com USA Úa "),
                ("sofa Paris horse ", "sofa Paris horse "),
                // Địa danh và họ Tây Nguyên.
                ("Proong Ploong Pawh Kpaw ", "Prông Plông Păh Kpă "),
                ("Ddrawks Hree Braau ", "Đrắk Hrê Brâu "),
                ("plow prow brawn proof ", "plow prow brawn proof "),
                ("ootoo Mootoo KILOOGAM ", "ôtô Môtô KILÔGAM "),
                ("Ddrawng Ddaj Terh Niee Hmoong ", "Đrăng Đạ Tẻh Niê Hmông "),
                // Từ mượn viết liền, dấu thanh gõ ở đâu cũng được.
                ("Kitoo Gieesu kiloomets ", "Kitô Giêsu kilômét "),
                ("kiloomest beetoong NSUWT ", "kilômét bêtông NSƯT "),
                ("aloo baloo patee caroo gatoo ", "alô balô patê carô gatô "),
                ("loogarits toopoo niutown ", "lôgarít tôpô niutơn "),
                ("broom eetilen proopan ", "brôm êtilen prôpan "),
                ("Peeru Meehicoo Nanoo ", "Pêru Mêhicô Nanô "),
                ("ximawng kioots ioots viruts ", "ximăng kiốt iốt virút "),
                ("Arraapj Xeeuts Libawng ", "Ảrập Xêút Libăng "),
                // Dài hơn một chữ thì không còn là từ mượn.
                ("aloof aloofness ", "aloof aloofness "),
                // Chữ viết tắt thêm "s" số nhiều; giữ Shift mà nhả sớm thì vẫn là chữ Việt.
                ("casc CEOs, masy VIPs ", "các CEOs, máy VIPs "),
                ("KOCs SOPs ICs OEMs HDDs ", "KOCs SOPs ICs OEMs HDDs "),
                ("CAs HAf NOOIj COOs ", "CÁ HÀ NỘI CỐ "),
                // Tên nước ngoài có chữ đôi.
                ("Luffy Torres Messi Cassini ", "Luffy Torres Messi Cassini "),
                ("Mississippi Hoffman Essex ", "Mississippi Hoffman Essex "),
                // Bỏ móc rồi đổi sang mũ.
                ("vuotwo tuowngo vuowtjo ", "vuôt tuông vuột "),
                // Tên viết hoa xen kẽ.
                ("MoMo YoYo Vieetj ", "MoMo YoYo Việt "),
                ("cuaa cuaan chuwaa ", "cuaa cuân chưaa "),
            ],
        );
        check(
            InputMethod::Vni,
            &[
                ("10.000d9 5D9 10d99", "10.000đ 5Đ 10d9"),
                ("SD9T hd9ld9", "SĐT hđlđ"),
                ("o6to6 vaoooo2", "ôtô vàoooo"),
                ("Kito6 kilo6me1t ", "Kitô kilômét "),
                ("alo6 balo6 xima8ng kio61t ", "alô balô ximăng kiốt "),
                ("vuot76 tuong76 nuoc761 ", "vuôt tuông nuốc "),
                ("d9a6u2u mo7i1i u72uu na2yy ", "đầuu mớii ừuu nàyy "),
                ("mi2ngg do39o ", "mìngg đỏo "),
            ],
        );
        // Từ gõ thiếu bị trả lại nguyên phím thì quay lại gõ tiếp vẫn được.
        for (keys, next, expected) in [("tiee", "ns", "tiến"), ("wc", "s", "ức")] {
            let mut e = Engine::default();
            assert!(e.resume(keys, keys));
            next.chars().for_each(|k| drop(e.push_key(k)));
            assert_eq!(e.current_word(), expected);
        }
        // Xoá lùi trong chữ viết tắt.
        let mut e = Engine::default();
        "SDDT".chars().for_each(|k| drop(e.push_key(k)));
        for left in ["SĐ", "S"] {
            e.backspace();
            assert_eq!(e.current_word(), left);
        }
    }

    #[test]
    fn backspace_keeps_text_no_keys_can_type() {
        for spell_check in [true, false] {
            let mut e = Engine::new(Options {
                spell_check,
                ..Options::default()
            });
            for k in "ooocfa".chars() {
                e.push_key(k);
            }
            assert_eq!(e.current_word(), "oocfa");
            for left in ["oocf", "ooc", "oo", "o", ""] {
                assert!(e.backspace().is_some());
                assert_eq!(e.current_word(), left);
            }
            assert_eq!(e.push_key('w').insert, "ư");
        }
    }

    #[test]
    fn brackets_type_horned_vowels_when_asked() {
        let o = Options {
            bracket_vowels: true,
            ..Options::default()
        };
        for (input, expected) in [
            ("n][cs", "nước"),
            ("dd][ngf", "đường"),
            ("t[", "tơ"),
            ("[i", "ơi"),
            ("m]a", "mưa"),
            ("ng]]a", "ng]a"),
            ("}ng", "Ưng"),
            ("TH{F", "THỜ"),
            // Gõ đúp ra dấu ngoặc, chữ sau đó vẫn bỏ dấu được.
            ("[[", "["),
            ("[[vieejt]", "[việt]"),
            ("[[a]", "[a]"),
            // Không ghép được thì là dấu ngoặc thường, từ trước đó giữ nguyên.
            ("vieejt[", "việt["),
            ("arr[i]", "arr[i]"),
            // Đứng riêng thì luôn là chữ, nên tuỳ chọn này mặc định tắt.
            ("[1]", "ơ1ư"),
        ] {
            assert_eq!(convert(input, &o), expected, "{input}");
        }
        // Mặc định, và VNI: ngoặc luôn là ngoặc.
        assert_eq!(convert("n][c", &Options::default()), "n][c");
        let vni = Options {
            input_method: InputMethod::Vni,
            ..o.clone()
        };
        assert_eq!(convert("[]", &vni), "[]");
        // Xoá lùi và sửa từ đã chốt.
        let mut e = Engine::new(o);
        for k in "[[vieejt".chars() {
            e.push_key(k);
        }
        e.backspace();
        assert_eq!(e.current_word(), "[việ");
        assert!(e.resume("[i", "Ơi"));
        e.push_key('s');
        assert_eq!(e.current_word(), "Ới");
    }

    #[test]
    fn telex_words() {
        check(
            InputMethod::Telex,
            &[
                ("vieejt", "việt"),
                ("tieengs", "tiếng"),
                ("nguwowif", "người"),
                ("dduwowngf", "đường"),
                ("nuwowcs", "nước"),
                ("ruouwj", "rượu"),
                ("muaw", "mưa"),
                ("quaw", "quă"),
                ("quas", "quá"),
                ("gif", "gì"),
                ("giaf", "già"),
                ("giuwax", "giữa"),
                ("uoongs", "uống"),
                ("nguyeenx", "nguyễn"),
                ("tooi", "tôi"),
                // "y" sau "qu" có được phụ âm cuối.
                ("Quynhf", "Quỳnh"),
                ("quyts", "quýt"),
                ("quyj", "quỵ"),
                ("quyeets", "quyết"),
                // Móc gõ ở cuối vần "ưu".
                ("luuw", "lưu"),
                ("cuuws", "cứu"),
                ("huuwx", "hữu"),
                ("luuww", "luuw"),
                // Cặp "uo": móc một chữ là đủ, và "uơ" ở cuối từ sau h, kh, th.
                ("dduwocj", "được"),
                ("nguwoif", "người"),
                ("ruwouj", "rượu"),
                ("thuowr", "thuở"),
                ("huow", "huơ"),
                ("khuow", "khuơ"),
                ("huowng", "hương"),
                ("thuowngf", "thường"),
                ("huwow", "hươ"),
                // Sơn Đoòng, rơ moóc; huỷ dấu cho tiếng Anh vẫn như cũ.
                ("ddooongf", "đoòng"),
                ("mooocs", "moóc"),
                ("mooons", "moons"),
                ("sooon", "soon"),
                // Kéo dài chữ cuối.
                ("ddejppp", "đẹppp"),
                ("trowfiii", "trờiii"),
                ("ddiii", "điii"),
                ("DDEEMMM", "ĐÊMMM"),
                ("vaanggg", "vânggg"),
                ("ddejppa", "ddejppa"),
                ("wii", "wii"),
                // Địa danh Tây Nguyên.
                ("Ddawks", "Đắk"),
                ("Lawks", "Lắk"),
                ("Kroong", "Krông"),
                ("lawk", "lăk"),
                ("hawks", "hawks"),
                ("kraft", "kraft"),
                ("ddoongf", "đồng"),
                ("tw", "tư"),
                ("nhw", "như"),
                ("hoanf", "hoàn"),
                ("hoafn", "hoàn"),
                ("chuyeenj", "chuyện"),
                ("khuyeen", "khuyên"),
                ("ngoaif", "ngoài"),
                ("awn", "ăn"),
                ("awa", "â"),
                ("did", "đi"),
            ],
        );
    }

    /// Từ tiếng Anh bị bỏ dấu trong lúc gõ được trả lại nguyên phím khi gõ xong.
    #[test]
    fn unfinished_rime_is_restored_at_word_end() {
        check(
            InputMethod::Telex,
            &[
                ("yes ", "yes "),
                ("user,", "user,"),
                ("lies tier ", "lies tier "),
                ("yes", "ýe"),
                ("tieengs quys uys thuees ", "tiếng quý uý thuế "),
                ("ddieuf ", "điều "),
                ("ngoef nhuwx ", "ngoè nhữ "),
            ],
        );
        check(
            InputMethod::Telex,
            &[
                ("data keep MEET root ", "data keep MEET root "),
                ("does more those Away ", "does more those Away "),
                ("queue raw war Wrong ", "queue raw war Wrong "),
                // "Beef" cũng là cách gõ "bề".
                ("beef Beef ddaauf ", "bề Bề đầu "),
                (
                    "town soon Door taxi virus poor ",
                    "town soon Door taxi virus poor ",
                ),
                (
                    "law saws Jaw tests posts uses ",
                    "law saws Jaw tests posts uses ",
                ),
                // Chữ ă viết riêng, và từ tiếng Việt gần giống.
                ("aw lawn sawts daws ", "ă lăn sắt daws "),
                ("tonw sonf toons vius ", "tơn sòn tốn víu "),
                // Đủ dấu thanh, hoặc chỉ quên dấu thanh: vẫn là tiếng Việt.
                ("mootj datas keeps ddeets ", "một dất kếp đết "),
                ("vieet chawc nuwowc ddoocj ", "viêt chăc nươc độc "),
                ("lawks caan soong ", "lắk cân sông "),
                ("moets thoes moer ", "moét thoé moẻ "),
            ],
        );
        // Quên dấu thanh thì quay lại gõ thêm vẫn được.
        let mut e = Engine::default();
        assert!(e.resume("moot", "moot"));
        e.push_key('j');
        assert_eq!(e.current_word(), "một");
        check(InputMethod::Vni, &[("ye1 ", "ye1 "), ("d9ie6u2 ", "điều ")]);
        // Phím của chữ đã xoá không được hiện lại.
        let mut engine = Engine::new(opts(InputMethod::Telex));
        "chuws".chars().for_each(|k| drop(engine.push_key(k)));
        engine.backspace();
        "ajk".chars().for_each(|k| drop(engine.push_key(k)));
        assert_eq!(engine.current_word(), "chajk");
        let free = Options {
            spell_check: false,
            ..opts(InputMethod::Telex)
        };
        assert_eq!(convert("yes ", &free), "ýe ");
        // Xoá lùi vào từ đã trả lại nguyên phím rồi sửa tiếp.
        let mut engine = Engine::new(opts(InputMethod::Telex));
        assert!(engine.resume("nguoif", "nguoi"));
        engine.push_key('w');
        engine.push_key('f');
        assert_eq!(engine.current_word(), "người");
    }

    #[test]
    fn a_word_too_long_stays_plain_until_it_ends() {
        let mut engine = Engine::new(Options::default());
        "k".repeat(MAX_WORD_KEYS)
            .chars()
            .for_each(|k| drop(engine.push_key(k)));
        assert!(!engine.is_overflowing());
        engine.push_key('k');
        assert!(engine.is_overflowing());
        engine.skip_rest_of_word();
        let mut text = String::new();
        "dda dda"
            .chars()
            .for_each(|k| engine.push_key(k).apply_to(&mut text));
        assert_eq!(text, "dda đa");
    }

    #[test]
    fn telex_case_is_kept() {
        check(
            InputMethod::Telex,
            &[
                ("Vieejt", "Việt"),
                ("VIEEJT", "VIỆT"),
                ("Dduwowngf", "Đường"),
                ("DD", "Đ"),
                ("W", "Ư"),
                ("Tieengs Vieejt", "Tiếng Việt"),
            ],
        );
    }

    #[test]
    fn telex_double_key_undoes_mark() {
        check(
            InputMethod::Telex,
            &[
                ("ass", "as"),
                ("aaa", "aa"),
                ("ooo", "oo"),
                ("ww", "w"),
                ("tww", "tw"),
                ("ddd", "dd"),
                ("uww", "uw"),
                ("asz", "a"),
                ("asf", "à"),
            ],
        );
    }

    #[test]
    fn telex_restores_non_vietnamese_words() {
        check(
            InputMethod::Telex,
            &[
                ("text", "text"),
                ("windows", "windows"),
                ("chatf", "chatf"),
                ("hello", "hello"),
                ("and", "and"),
                ("az", "az"),
                ("facebook", "facebook"),
                ("dvd", "dvd"),
                ("dd", "đ"),
            ],
        );
    }

    #[test]
    fn abbreviations_may_start_with_d_stroke() {
        check(
            InputMethod::Telex,
            &[
                ("ddc", "đc"),
                ("ddt", "đt"),
                ("ddhs", "đhs"),
                ("DDHQG", "ĐHQG"),
                ("ddcc", "đcc"),
                ("ddca", "ddca"),
                ("dddc", "ddc"),
            ],
        );
        check(InputMethod::Vni, &[("d9c", "đc"), ("D9H", "ĐH")]);
    }

    #[test]
    fn simple_telex_keeps_lone_w() {
        check(
            InputMethod::SimpleTelex,
            &[("w", "w"), ("tw", "tw"), ("uw", "ư"), ("muaw", "mưa")],
        );
    }

    /// Kiểu VNI: mã giấy, mã đường bay, đời máy… có chữ số ngay sau nguyên âm mà không phải bỏ dấu.
    #[test]
    fn vni_codes_keep_their_digits() {
        check(
            InputMethod::Vni,
            &[
                ("giay61 A4 ", "giấy A4 "),
                ("kho63 a4, o4 ", "khổ a4, o4 "),
                ("U23 U17 A380 E10 ip15 ", "U23 U17 A380 E10 ip15 "),
                ("khi1 CO2 ", "khí CO2 "),
                ("lop71 A2 ", "lớp A2 "),
                ("lop71 A1, lop71 A3 ", "lớp A1, lớp A3 "),
                ("giay61 A3, giay61 a3 ", "giấy A3, giấy a3 "),
                ("bang82 lai1 A1 ", "bằng lái A1 "),
                ("trinh2 d9o65 A1 ", "trình độ A1 "),
                ("khoi61 A1, khoi61 A3 Rap65 ", "khối A1, khối Ả Rập "),
                ("chau6 A1, tieng61 A3 Rap65 ", "châu Á, tiếng Ả Rập "),
                ("lop71 a1, a3 ", "lớp á, ả "),
                ("chip I5 ", "chip I5 "),
                ("laptop core i5 mo71i ", "laptop core i5 mới "),
                ("CPU i3, Intel Core i5 ", "CPU i3, Intel Core i5 "),
                ("xe i10 mo71i ", "xe i10 mới "),
                ("giay61 a4 ", "giấy a4 "),
                // "Ầm ĩ", "ồn ã" là từ ghép, không phải khổ giấy.
                ("kho63 a62m i4 lam8 ", "khổ ầm ĩ lăm "),
                ("la2m o6n2 a4 le6n ", "làm ồn ã lên "),
                ("O62n a4 qua1 ", "Ồn ã quá "),
                // Các phím ấy khi đúng là bỏ dấu.
                ("SO2 HUYET61 ", "SÒ HUYẾT "),
                ("chau6 A1 ", "châu Á "),
                ("nuoc71 Y1 ", "nước Ý "),
                ("duong1279 ", "đường "),
                ("tieng126 ", "tiềng "),
                ("a1 e2 o1 u2 ", "á è ó ù "),
                ("a1, a2, a3, a4, a5 ", "á, à, ả, ã, ạ "),
                ("O1/O2/O3/O4/O5 ", "Ó/Ò/Ỏ/Õ/Ọ "),
                ("chu74 e4 va2 chu74 E5 ", "chữ ẽ và chữ Ẹ "),
                ("da61u nga4: u4 ", "dấu ngã: ũ "),
            ],
        );
    }

    #[test]
    fn vni_codes_do_not_need_spelling_fixes() {
        let o = Options {
            fix_spelling: false,
            ..opts(InputMethod::Vni)
        };
        assert_eq!(convert("a62m i4, core i5 ", &o), "ầm ĩ, core i5 ");
    }

    #[test]
    fn vni_words() {
        check(
            InputMethod::Vni,
            &[
                ("vie65t", "việt"),
                ("d9u7o7ng2", "đường"),
                ("a1", "á"),
                ("a11", "a1"),
                ("mua7", "mưa"),
                ("a8n", "ăn"),
                ("b2b", "b2b"),
                ("Vie65t Nam", "Việt Nam"),
            ],
        );
    }

    #[test]
    fn tone_style_old_and_modern() {
        let mut o = Options::default();
        for (input, modern, old) in [
            ("hoaf", "hoà", "hòa"),
            ("thuyr", "thuỷ", "thủy"),
            ("khoer", "khoẻ", "khỏe"),
        ] {
            o.tone_style = ToneStyle::Modern;
            assert_eq!(convert(input, &o), modern);
            o.tone_style = ToneStyle::Old;
            assert_eq!(convert(input, &o), old);
        }
    }

    #[test]
    fn free_marking_off_needs_tone_right_after_vowel() {
        let o = Options {
            free_marking: false,
            ..Options::default()
        };
        assert_eq!(convert("hoafn", &o), "hoàn");
        assert_eq!(convert("hoanf", &o), "hoanf");
    }

    #[test]
    fn diff_keeps_common_prefix() {
        assert_eq!(
            diff("hoa", "hoà"),
            Edit {
                delete: 1,
                insert: "à".into()
            }
        );
        assert_eq!(
            diff("", "a"),
            Edit {
                delete: 0,
                insert: "a".into()
            }
        );
        assert_eq!(diff("ab", "ab"), Edit::default());
    }

    #[test]
    fn backspace_on_empty_word_passes_through() {
        let mut e = Engine::default();
        assert_eq!(e.backspace(), None);
    }

    #[test]
    fn typing_then_backspacing_everything_returns_to_empty() {
        let mut e = Engine::default();
        for k in "vieejt".chars() {
            e.push_key(k);
        }
        assert_eq!(e.current_word(), "việt");
        while e.backspace().is_some() {}
        assert_eq!(e.current_word(), "");
    }

    #[test]
    fn backspace_recomputes_from_keys() {
        let mut e = Engine::default();
        for k in "hoaf".chars() {
            e.push_key(k);
        }
        assert_eq!(e.current_word(), "hoà");
        assert_eq!(
            e.backspace(),
            Some(Edit {
                delete: 1,
                insert: String::new()
            })
        );
        // Dấu huyền đi theo chữ "a" bị xoá.
        assert_eq!(e.current_word(), "ho");
    }

    #[test]
    fn backspace_deletes_the_last_visible_letter() {
        let telex = opts(InputMethod::Telex);
        let vni = opts(InputMethod::Vni);
        let old = Options {
            tone_style: ToneStyle::Old,
            ..Options::default()
        };
        for (o, keys, expected) in [
            (&telex, "tieengs", "tiến"),
            (&telex, "vieetj", "việ"),
            (&telex, "dd", ""),
            (&telex, "uw", ""),
            (&telex, "hoas", "ho"),
            (&telex, "quas", "qu"),
            (&telex, "muaw", "mư"),
            (&telex, "nguwowif", "ngườ"),
            (&telex, "DDUWOWCJ", "ĐƯỢ"),
            (&telex, "ass", "a"),
            // Gõ nhầm làm từ hiện nguyên phím: xoá phím nhầm thì chữ có dấu trở lại.
            (&telex, "vieetjd", "việt"),
            (&vni, "tieng61", "tiến"),
            (&vni, "duong972", "đườn"),
            (&old, "hoaf", "hò"),
            // Bỏ "u" thì dấu về đúng chỗ của kiểu cũ.
            (&old, "khuyur", "khủy"),
        ] {
            let mut e = Engine::new(o.clone());
            keys.chars().for_each(|k| drop(e.push_key(k)));
            assert!(e.backspace().is_some());
            assert_eq!(e.current_word(), expected, "{keys}");
        }
    }

    #[test]
    fn backspace_keeps_a_doubled_letter_plain() {
        let mut e = Engine::new(Options {
            free_marking: false,
            spell_check: false,
            ..opts(InputMethod::Telex)
        });
        for k in "aArbeea".chars() {
            e.push_key(k);
        }
        assert_eq!(e.current_word(), "ảbeea");
        for shown in ["ảbee", "ảbe", "ảb"] {
            e.backspace();
            assert_eq!(e.current_word(), shown);
        }
    }

    #[test]
    fn resume_continues_a_committed_word() {
        let mut e = Engine::default();
        for (keys, text, next, expected) in [
            ("vieet", "viêt", "j", "việt"),
            ("vieetj", "việ", "n", "viện"),
            ("tex", "tẽ", "t", "text"),
            // Word tự viết hoa đầu câu.
            ("vieet", "Viêt", "j", "Việt"),
            ("dduwowng", "Đương", "f", "Đường"),
            // Ô ép viết hoa, viết thường.
            ("Vi", "VI", "eejt", "VIệt"),
            ("VIEe", "VIÊ", "j", "VIỆ"),
            ("asn", "ÁN", "h", "ÁNh"),
            ("As", "á", "n", "án"),
        ] {
            assert!(e.resume(keys, text), "{keys} {text}");
            assert_eq!(e.current_word(), text);
            next.chars().for_each(|k| drop(e.push_key(k)));
            assert_eq!(e.current_word(), expected);
        }
        for (keys, text) in [
            ("vieet", "nam"),
            ("vieet", "viêts"),
            ("vieet", ""),
            ("", "a"),
        ] {
            assert!(!e.resume(keys, text), "{keys} {text}");
            assert_eq!(e.current_word(), "");
        }
    }

    #[test]
    fn backspace_after_a_lone_w_vowel_removes_the_letter() {
        let mut engine = Engine::new(Options {
            spell_check: false,
            ..Options::default()
        });
        for key in "qWur".chars() {
            engine.push_key(key);
        }
        assert_eq!(engine.current_word(), "qƯủ");
        engine.backspace();
        assert_eq!(engine.current_word(), "qƯ");
    }

    /// `w` thứ hai chỉ thay chữ "ư" ngay trước nó ("ww" → "w"); ở xa hơn thì không được làm
    /// mất phím nào đã gõ.
    #[test]
    fn undoing_a_w_vowel_loses_no_key() {
        for spell_check in [true, false] {
            for (keys, shown) in [
                ("ww", "w"),
                ("tww", "tw"),
                ("www", if spell_check { "www" } else { "ww" }),
                ("Wbeew", "Wbeew"),
                ("wngw", "wngw"),
                ("waw", "waw"),
                ("wsw", "wsw"),
            ] {
                let options = Options {
                    spell_check,
                    ..Options::default()
                };
                assert_eq!(
                    convert(keys, &options),
                    shown,
                    "{keys}, chính tả {spell_check}"
                );
            }
        }
    }

    /// Giữ lì phím "d": sau "đ" là huỷ, rồi mỗi lần lặp thêm đúng một chữ, không nhấp nháy thành "đđ".
    #[test]
    fn a_held_d_only_grows() {
        for key in ['d', 'D'] {
            let mut engine = Engine::default();
            let mut text = String::new();
            engine.push_key(key).apply_to(&mut text);
            engine.push_key(key).apply_to(&mut text);
            for length in 2..200 {
                engine.push_key(key).apply_to(&mut text);
                assert_eq!(text, key.to_string().repeat(length));
            }
        }
    }

    #[test]
    fn very_long_word_stops_tracking_without_growing() {
        let mut e = Engine::default();
        let mut text = String::new();
        for _ in 0..10_000 {
            e.push_key('a').apply_to(&mut text);
        }
        assert!(e.keys.len() <= MAX_WORD_KEYS);
        assert_eq!(e.backspace(), None);
        // Kết thúc từ thì engine hoạt động lại bình thường.
        e.push_key(' ');
        e.push_key('a');
        e.push_key('s');
        assert_eq!(e.current_word(), "á");
    }
}
