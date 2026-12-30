//! Chữ trong ô của ứng dụng nằm dưới bảng mã nào. Thường là Unicode; ở ứng dụng dùng font cũ mà người dùng đã chọn
//! thì là TCVN3 (.VnTime) hay VNI Windows (VNI-Times). Cả bộ gõ chỉ biết Unicode: chữ ghi vào ô và chữ đọc từ ô đều
//! đi qua đây.

use std::borrow::Cow;
use std::cell::Cell;

use phimmoc_engine::{Charset, convert_charset, read_charset};

thread_local! {
    static CHARSET: Cell<Charset> = const { Cell::new(Charset::Unicode) };
}

/// Bảng mã của ứng dụng này.
pub(crate) fn current() -> Charset {
    CHARSET.get()
}

/// Dùng bảng mã này ở luồng này.
pub(crate) fn choose(charset: Charset) {
    CHARSET.set(charset);
}

pub(crate) fn is_unicode() -> bool {
    current() == Charset::Unicode
}

/// `text` như nó phải nằm trong ô.
pub(crate) fn encode(text: &str) -> Cow<'_, str> {
    match current() {
        Charset::Unicode => Cow::Borrowed(text),
        old => Cow::Owned(convert_charset(text, Charset::Unicode, old)),
    }
}

/// Như [`encode`], dạng UTF-16.
pub(crate) fn wide(text: &str) -> Vec<u16> {
    encode(text).encode_utf16().collect()
}

/// `text` chiếm bao nhiêu đơn vị UTF-16 trong ô.
pub(crate) fn units(text: &str) -> usize {
    encode(text).encode_utf16().count()
}

/// Chữ đọc từ ô. Không chắc nó đúng bảng mã đã chọn thì rỗng, như ở ô không cho đọc: bộ gõ không sửa gì ở đó.
pub(crate) fn decode(text: String) -> String {
    match current() {
        Charset::Unicode => text,
        old => read_charset(&text, old).unwrap_or_default(),
    }
}

/// Như [`decode`], từ UTF-16. Nửa cặp surrogate (emoji bị cắt) thành dấu cách, để độ dài không đổi.
pub(crate) fn read(units: &[u16]) -> String {
    let chars = char::decode_utf16(units.iter().copied());
    decode(chars.map(|c| c.unwrap_or(' ')).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_are_those_of_the_box() {
        let half = [0xD83D, u16::from(b'a')];
        assert_eq!((units("việt"), read(&half).as_str()), (4, " a"));
        choose(Charset::Vni);
        assert_eq!(encode("Việt đường"), "Vieät ñöôøng");
        assert_eq!(units("việt"), 5);
        assert_eq!(read(&wide("Tiếng Việt")), "Tiếng Việt");
        choose(Charset::Tcvn3);
        assert_eq!((encode("Việt").as_ref(), units("Việt")), ("ViÖt", 4));
        // Chữ Unicode có sẵn trong ô: không đoán.
        assert_eq!(decode("Tiếng Việt".into()), "");
        assert_eq!(decode("plain ".into()), "plain ");
        choose(Charset::Unicode);
        assert_eq!(decode("ViÖt".into()), "ViÖt");
    }
}
