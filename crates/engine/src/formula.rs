//! Công thức bảng tính: "=sum(as1:ax5)", "=a1+b2". Trong đó tên ô, tên hàm không bao giờ là chữ Việt, nhưng "as"
//! là phím của "á", và với VNI thì "a1" cũng vậy. Chữ trong nháy kép thì vẫn là tiếng Việt.

/// Dài hơn chừng này thì thôi không theo dõi.
const MAX_LINE: usize = 2048;

/// Dòng đang gõ, nếu nó có thể là công thức.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Formula {
    /// Chữ từ đầu dòng tới con trỏ. `None`: dòng đã mở đầu bằng thứ khác.
    line: Option<String>,
}

/// Từ sắp gõ đứng ở đâu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Text,
    /// Sau dấu "=" đầu dòng, chưa có tên ô hay tên hàm nào: "=D" cũng là mặt cười.
    Maybe,
    /// Trong một công thức, ngoài mọi dấu nháy.
    Inside,
}

impl Default for Formula {
    fn default() -> Self {
        Self {
            line: Some(String::new()),
        }
    }
}

impl Formula {
    /// `text` là chữ đứng trước con trỏ; `cut`: chữ đầu dòng có thể đã bị cắt mất.
    pub(crate) fn read(text: &str, cut: bool) -> Self {
        let start = text.rfind(char::is_control).map(|i| i + 1);
        let mut line = Self {
            line: (!cut || start.is_some()).then(String::new),
        };
        text.get(start.unwrap_or(0)..)
            .unwrap_or_default()
            .chars()
            .for_each(|c| line.push(c));
        line
    }

    /// Một ký tự vừa vào văn bản.
    pub(crate) fn push(&mut self, c: char) {
        if c.is_control() {
            *self = Self::default();
            return;
        }
        let Some(line) = &mut self.line else { return };
        if line.is_empty() && c == ' ' {
            return;
        }
        if line.is_empty() && c != '=' || line.len() >= MAX_LINE {
            self.line = None;
        } else {
            line.push(c);
        }
    }

    /// Xoá lùi một ký tự.
    pub(crate) fn pop(&mut self) {
        if let Some(line) = &mut self.line {
            line.pop();
        }
    }

    /// Các phím này là một phần của công thức. `next`: ký tự đứng ngay sau, nếu đã biết.
    pub(crate) fn claims(&self, keys: &[char], next: Option<char>) -> bool {
        if self.line.as_ref().is_none_or(String::is_empty) {
            return false;
        }
        match self.place() {
            Place::Text => false,
            Place::Inside => true,
            Place::Maybe => {
                let letters = keys.iter().take_while(|k| k.is_ascii_alphabetic()).count();
                let (_, digits) = keys.split_at(letters);
                let cell = (1..=3).contains(&letters) && digits.iter().all(char::is_ascii_digit);
                let numbered =
                    !digits.is_empty() || next.is_some_and(|c| c.is_ascii_digit() || c == '$');
                cell && numbered || letters == keys.len() && next == Some('(')
            }
        }
    }

    fn place(&self) -> Place {
        let line = self.line.as_deref().unwrap_or_default();
        line.strip_prefix('=').map_or(Place::Text, place)
    }
}

/// `rest`: phần sau dấu "=".
fn place(rest: &str) -> Place {
    let mut sure = false;
    let mut depth = 0usize;
    let mut quote = None;
    // Số chữ cái, chữ số liền ngay trước.
    let (mut letters, mut digits) = (0, 0);
    // Ngay trước là một giá trị (tên ô, số, ngoặc đóng), rồi có dấu cách chưa.
    let (mut value, mut gap) = (false, false);
    // Vừa đóng nháy đơn: "='Báo cáo'!A1".
    let mut sheet = false;
    for c in rest.chars() {
        if quote.is_some() {
            if quote == Some(c) {
                (quote, value, sheet) = (None, true, c == '\'');
            }
            continue;
        }
        let sheet = std::mem::take(&mut sheet);
        if c == ' ' {
            if !sure {
                return Place::Text;
            }
            (letters, digits, gap) = (0, 0, true);
            continue;
        }
        if c.is_alphanumeric() || c == '_' {
            // "=A1 là ô đầu tiên": hai giá trị cách nhau bằng dấu cách thì là lời văn.
            if gap && value && depth == 0 {
                return Place::Text;
            }
            if c.is_ascii_digit() {
                sure |= digits == 0 && (1..=3).contains(&letters);
                digits += 1;
            } else {
                letters = if digits > 0 { 4 } else { letters + 1 };
                digits = 0;
            }
            (value, gap) = (true, false);
            continue;
        }
        match c {
            '(' => {
                sure |= letters > 0;
                depth += 1;
                value = false;
            }
            // "=))" là mặt cười.
            ')' if sure || value => {
                depth = depth.saturating_sub(1);
                value = true;
            }
            '$' => (sure, value) = (true, false),
            '"' | '\'' => quote = Some(c),
            '!' if sheet => (sure, value) = (true, false),
            '%' if value => {}
            '+' | '-' => value = false,
            '*' | '/' | '^' | '&' if value => value = false,
            '.' if digits > 0 => {}
            _ if sure => value = false,
            // "=>", "==", "=.=", "=]]".
            _ => return Place::Text,
        }
        (letters, digits, gap) = (0, 0, false);
    }
    match () {
        () if quote.is_some() || gap && value && depth == 0 => Place::Text,
        () if sure => Place::Inside,
        () => Place::Maybe,
    }
}

#[cfg(test)]
mod tests {
    use crate::{Engine, InputMethod, Options, convert};

    fn check(input_method: InputMethod, cases: &[(&str, &str)]) {
        let options = Options {
            input_method,
            ..Options::default()
        };
        for (typed, shown) in cases {
            assert_eq!(convert(typed, &options), *shown, "{typed}");
        }
    }

    #[test]
    fn cells_and_functions_keep_their_letters() {
        check(
            InputMethod::Telex,
            &[
                ("=as5", "=as5"),
                ("=aa1+oo2 ", "=aa1+oo2 "),
                ("=AF3*AX4", "=AF3*AX4"),
                ("=sum(as1:ax5)", "=sum(as1:ax5)"),
                ("=sum(as:ax) ", "=sum(as:ax) "),
                ("=if(as1>0, aw2, dd3)", "=if(as1>0, aw2, dd3)"),
                ("=$as$5", "=$as$5"),
                ("=-(as1+w2)", "=-(as1+w2)"),
                ("=1.5*as2", "=1.5*as2"),
                ("  =as5\nas ", "  =as5\ná "),
                ("tuwf\n=ax2 ", "từ\n=ax2 "),
            ],
        );
    }

    #[test]
    fn vni_cells_do_not_become_vowels() {
        check(
            InputMethod::Vni,
            &[
                ("=a1+b2", "=a1+b2"),
                ("=sum(a1:a5)", "=sum(a1:a5)"),
                ("=ba12 ", "=ba12 "),
                (
                    "=if(a1>5,\"d9a5t\",\"tru7o7t5\")",
                    "=if(a1>5,\"đạt\",\"trượt\")",
                ),
                ("a1 ", "á "),
                ("5=a1 ", "5=á "),
            ],
        );
    }

    #[test]
    fn words_in_quotes_are_vietnamese() {
        check(
            InputMethod::Telex,
            &[
                (
                    "=if(as1>=5,\"DDaauj\",\"Truwowtj\")&ax2",
                    "=if(as1>=5,\"Đậu\",\"Trượt\")&ax2",
                ),
                ("='Baos caos'!as5 ", "='Báo cáo'!as5 "),
            ],
        );
    }

    #[test]
    fn smileys_and_prose_are_not_formulas() {
        check(
            InputMethod::Telex,
            &[
                ("=)) vui quas ", "=)) vui quá "),
                ("=> ddungs rooif ", "=> đúng rồi "),
                ("=ddungs rooif ", "=đúng rồi "),
                ("=D ddepj quas ", "=D đẹp quá "),
                ("=(( buoonf quas ", "=(( buồn quá "),
                ("== Muwcs ddaauf ==", "== Mức đầu =="),
                ("= tieenf luwowng ", "= tiền lương "),
                ("=.= cos ", "=.= có "),
                ("=A1 laf oo ddaauf tieen ", "=A1 là ô đầu tiên "),
                ("=sum(a1:a5) laf toongr ", "=sum(a1:a5) là tổng "),
                ("x=as5 ", "x=á5 "),
            ],
        );
    }

    /// Excel không cho đọc chữ đứng trước: engine tự nhớ, kể cả khi xoá lùi.
    #[test]
    fn deleting_the_formula_ends_it() {
        let mut engine = Engine::new(Options::default());
        let mut text = String::new();
        let mut type_in = |engine: &mut Engine, keys: &str| {
            for key in keys.chars() {
                if key != '⌫' {
                    engine.push_key(key).apply_to(&mut text);
                } else if let Some(edit) = engine.backspace() {
                    edit.apply_to(&mut text);
                } else {
                    text.pop();
                }
            }
            text.clone()
        };
        assert_eq!(type_in(&mut engine, "=as5+⌫*ax"), "=as5*ax");
        assert_eq!(type_in(&mut engine, "⌫⌫⌫⌫⌫⌫⌫as "), "á ");
    }
}
