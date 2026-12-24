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
    "affair", "affect", "affili", "afford", "arrang", "array", "arrear", "arrest", "arriv",
    "arrow", "assembl", "assert", "assess", "asset", "assign", "assist", "associ", "assum",
    "assur", "barrel", "barrier", "borrow", "bosses", "buffal", "buffer", "buffet", "carriage",
    "carrie", "carrot", "carry", "coffee", "correct", "correl", "corresp", "corrupt", "currenc",
    "current", "curricul", "curry", "differ", "difficul", "diffus", "discuss", "dissol", "effect",
    "effici", "effort", "errno", "errone", "error", "essay", "essen", "guessed", "guesses",
    "guessing", "harry", "hurry", "interrup", "irregul", "irrelev", "irrita", "issu", "kissed",
    "kisses", "kissing", "lesson", "lossi", "lossle", "lossy", "marria", "marrie", "marry",
    "massag", "massiv", "merry", "messag", "messed", "messeng", "messy", "mirror", "missed",
    "misses", "missile", "missing", "mission", "missouri", "narrat", "narrow", "necess", "offend",
    "offens", "offer", "offic", "offlin", "offset", "offshor", "passag", "passed", "passeng",
    "passes", "passing", "passth", "passion", "passiv", "passport", "password", "perrier",
    "possess", "possib", "puffer", "session", "sorry", "suffer", "suffic", "suffix", "surrend",
    "surrog", "surround", "terrac", "terrib", "terrif", "territor", "terror", "tissue", "toffee",
    "tomorrow", "traffic", "tossed", "warran", "worri", "worry",
];

/// Từ rất thông dụng mà bản tiếng Việt đúng vần nhưng không có nghĩa ("moẻ", "thoé", "ây").
///
/// Trước khi thêm: gõ đúng các phím đó theo cách thông thường (dấu ở cuối) không được là chữ có
/// nghĩa. "beef" là cách gõ "bề", "seen" là "sên". Xem `the_restored_words_mean_nothing`.
const NOT_VIETNAMESE: &[&str] = &[
    "ajax", "asus", "away", "axis", "boxes", "busy", "cheese", "chosen", "core", "cores", "deem",
    "defer", "defers", "dense", "deref", "derefs", "didn", "does", "doesn", "door", "down", "exe",
    "geese", "goes", "isn", "mere", "more", "nerf", "nose", "pair", "pairs", "param", "params",
    "past", "pasta", "peer", "peers", "per", "perf", "pest", "piece", "pieces", "poor", "pops",
    "pos", "posix", "post", "puts", "queue", "queues", "raw", "refer", "refers", "reset", "resets",
    "reuse", "reuses", "rose", "seems", "sees", "soon", "taxi", "term", "things", "thirst",
    "those", "town", "trees", "virus", "war", "wax", "wi", "worst", "wow", "wrong", "zara", "zens",
    "zero", "zeros", "zips", "zoo", "zoom", "zooms", "zoos",
];

/// Tên hay đánh số ("test1", "list2", "ver3"): chữ số dính liền thì là tên, không phải "tét", "lít",
/// "vẻ". Từ Việt hay đi kèm số ("lớp12", "có2") không nằm ở đây.
const NUMBERED: &[&str] = &[
    "box", "bus", "host", "list", "post", "row", "test", "tests", "var", "ver",
];

/// Các phím là một tên trong [`NUMBERED`], để hỏi khi phím kế tiếp là chữ số.
pub(crate) fn is_numbered_name(keys: &[char]) -> bool {
    is_one_of(NUMBERED, keys)
}

fn is_one_of(words: &[&str], keys: &[char]) -> bool {
    words.iter().any(|w| {
        w.len() == keys.len() && w.chars().zip(keys).all(|(w, k)| k.eq_ignore_ascii_case(&w))
    })
}

/// Từ vừa gõ xong chắc chắn là tiếng Anh dù ghép được thành âm tiết tiếng Việt.
pub(crate) fn is_common_word(keys: &[char]) -> bool {
    is_one_of(NOT_VIETNAMESE, keys)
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
        // "ái", "nè", "víu", "thít", "tãi", "rể", "dế", "ướt" có nghĩa, nhưng không ai gõ chúng bằng axis,
        // nerf, virus, thirst, taxi, refer, defers, worst.
        assert_eq!(
            shown.join(" "),
            "ẫ asus ây ái boé buý cheese choén coẻ coé dêm dể dế dến dề dế đin doé doén dổ dơn ễ geese goé ín \
             mể moẻ nè noé pải pái pẩm pấm pát pất pể pế pẻ pè pét piêc piếc pổ póp pó põi pót pút quêu \
             quếu ră rể rế rết resets rếu reuses roé sếm sế sôn tãi tẻm thíng thít thoé tơn trế víu ửa \
             ữa ưi ướt ươ ưởng zẩ zén zẻo zéo zíp zô zôm zốm zố"
        );
    }
}
