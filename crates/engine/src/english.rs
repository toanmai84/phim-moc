//! Từ tiếng Anh thông dụng có chữ s, f, r viết đúp.
//!
//! Trong Telex gõ đúp phím thanh là huỷ dấu, nên "password" thành "pasword", "office" thành "ofice".
//! Gặp đúng các từ này thì giữ nguyên cả hai chữ. Chỉ nhận từ mà bản một chữ không có nghĩa: gõ
//! "carr" để được "car", "off" để được "of", "tesst" để được "test" vẫn như cũ.

/// Chỉ khi cả từ đúng bằng mục này: gõ thêm chữ khác ("passte" → paste) thì lại là huỷ dấu.
const WHOLE: &[&str] = &[
    "bass", "boss", "buff", "chess", "diff", "guess", "hosts", "kiss", "less", "mass", "mess",
    "miss", "pass", "posts", "sass", "tests", "toss", "uses",
];

/// Phần đầu đủ riêng để nhận ra từ, kể cả các dạng thêm đuôi (errors, officer, sessions).
const STARTS: &[&str] = &[
    "affair", "affect", "affili", "afford", "arrang", "array", "arrest", "arriv", "arrow",
    "assembl", "assert", "assess", "asset", "assign", "assist", "associ", "assum", "assur",
    "barrel", "barrier", "borrow", "bosses", "buffal", "buffer", "buffet", "carriage", "carrie",
    "carrot", "carry", "coffee", "correct", "correl", "corresp", "corrupt", "currenc", "current",
    "curricul", "curry", "differ", "difficul", "diffus", "discuss", "dissol", "effect", "effici",
    "effort", "error", "essay", "essen", "guessed", "guesses", "guessing", "harry", "hurry",
    "interrup", "irregul", "irrita", "issu", "kissed", "kisses", "kissing", "lesson", "marria",
    "marrie", "marry", "massag", "massiv", "merry", "messag", "messeng", "messy", "mirror",
    "missed", "misses", "missile", "missing", "mission", "missouri", "narrat", "narrow", "necess",
    "offens", "offer", "offic", "offlin", "offset", "offshor", "passag", "passed", "passeng",
    "passes", "passing", "passion", "passiv", "passport", "password", "perrier", "possess",
    "possib", "puffer", "session", "sorry", "suffer", "suffic", "suffix", "surrend", "surround",
    "terrac", "terrib", "terrif", "territor", "terror", "tissue", "toffee", "tomorrow", "traffic",
    "tossed", "warran", "worri", "worry",
];

/// Từ rất thông dụng mà bản tiếng Việt đúng vần nhưng không có nghĩa ("moẻ", "thoé", "ây").
///
/// Trước khi thêm: gõ đúng các phím đó theo cách thông thường (dấu ở cuối) không được là chữ có
/// nghĩa. "beef" là cách gõ "bề", "seen" là "sên". Xem `the_restored_words_mean_nothing`.
const NOT_VIETNAMESE: &[&str] = &[
    "ajax", "asus", "away", "axis", "boxes", "busy", "cheese", "core", "does", "door", "down",
    "geese", "goes", "more", "nerf", "nose", "pasta", "per", "piece", "poor", "post", "queue",
    "raw", "rose", "sees", "soon", "taxi", "term", "thirst", "those", "town", "trees", "virus",
    "war", "wax", "wow", "wrong",
];

/// Từ vừa gõ xong chắc chắn là tiếng Anh dù ghép được thành âm tiết tiếng Việt.
pub(crate) fn is_common_word(keys: &[char]) -> bool {
    NOT_VIETNAMESE.iter().any(|w| {
        w.len() == keys.len() && w.chars().zip(keys).all(|(w, k)| k.eq_ignore_ascii_case(&w))
    })
}

/// Các phím đã gõ là một trong những từ trên có chữ đúp (không kể hoa thường).
pub(crate) fn has_double_letters(keys: &[char]) -> bool {
    let starts = |word: &str| {
        keys.len() >= word.len()
            && word
                .chars()
                .zip(keys)
                .all(|(w, k)| k.eq_ignore_ascii_case(&w))
    };
    WHOLE.iter().any(|w| keys.len() == w.len() && starts(w)) || STARTS.iter().any(|w| starts(w))
}

#[cfg(test)]
mod tests {
    use super::NOT_VIETNAMESE;
    use crate::{Options, convert};

    /// Mọi chữ Việt mà các từ trong bảng ghép thành, để người thêm từ mới phải nhìn thấy nó.
    #[test]
    fn the_restored_words_mean_nothing() {
        let shown: Vec<String> = NOT_VIETNAMESE
            .iter()
            .map(|word| convert(word, &Options::default()))
            .collect();
        // "ái", "nè", "víu", "thít", "tãi" có nghĩa, nhưng không ai gõ chúng bằng axis, nerf, virus,
        // thirst, taxi.
        assert_eq!(
            shown.join(" "),
            "ẫ aus ây ái boé buý chée coẻ doé dổ dơn gée goé moẻ nè noé pất pẻ piêc pổ pót quêu ră \
             roé sế sôn tãi tẻm thít thoé tơn trế víu ửa ữa ươ ưởng"
        );
    }
}
