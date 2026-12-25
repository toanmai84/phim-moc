//! Từ tiếng Anh thông dụng có chữ s, f, r viết đúp.
//!
//! Trong Telex gõ đúp phím thanh là huỷ dấu, nên "password" thành "pasword", "office" thành "ofice".
//! Gặp đúng các từ này thì giữ nguyên cả hai chữ. Chỉ nhận từ mà bản một chữ không có nghĩa: gõ
//! "carr" để được "car", "off" để được "of", "tesst" để được "test" vẫn như cũ.

/// Chỉ khi cả từ đúng bằng mục này: gõ thêm chữ khác ("passte" → paste) thì lại là huỷ dấu.
const WHOLE: &[&str] = &[
    "amass", "bass", "boss", "buff", "chess", "cuff", "guess", "hosts", "kiss", "less", "mass",
    "mess", "miss", "moss", "muff", "pass", "posts", "puff", "riff", "sass", "swiss", "tests",
    "toss", "truss", "uses",
];

/// Phần đầu đủ riêng để nhận ra từ, kể cả các dạng thêm đuôi (errors, officer, sessions).
const STARTS: &[&str] = &[
    "affab", "affair", "affect", "affid", "affili", "affin", "affir", "affix", "afflic", "afflu",
    "afford", "affron", "arrang", "array", "arrear", "arrest", "arriv", "arrog", "arrow", "assass",
    "assaul", "assembl", "assert", "assess", "asset", "assign", "assist", "associ", "assort",
    "assum", "assur", "baffl", "barrac", "barrag", "barred", "barrel", "barren", "barric",
    "barrier", "barring", "barrist", "berri", "berry", "bessel", "borrow", "bosses", "bossy",
    "buffal", "buffer", "buffet", "buffoo", "burrit", "burrow", "carriage", "carrie", "carrot",
    "carry", "cassan", "cassav", "casset", "cessat", "chauff", "cherr", "chessb", "chiff",
    "cirrus", "coeffic", "coffee", "coffin", "correct", "correl", "corresp", "corrid", "corrob",
    "corrod", "corros", "corrupt", "currenc", "current", "curricul", "currie", "curry", "daffo",
    "darren", "derrie", "desser", "diff", "discuss", "dissec", "dissen", "disser", "dissid",
    "dissim", "dissip", "dissoc", "dissol", "disson", "dissua", "dossier", "duffel", "effect",
    "effici", "effig", "efflu", "effort", "effus", "errand", "errat", "errmsg", "errno", "errone",
    "error", "essay", "essen", "garris", "garry", "geoffr", "gerrit", "giraff", "gossip", "guerr",
    "guessed", "guesses", "guessing", "harris", "harrow", "harry", "hassle", "herring", "herrman",
    "hessian", "hissing", "horrend", "horrib", "horrid", "horrif", "horror", "hurri", "hurry",
    "interrup", "irradi", "irrati", "irregul", "irrelev", "irrepl", "irresi", "irresp", "irrever",
    "irrevoc", "irrig", "irrita", "issu", "kerry", "kissed", "kisses", "kissing", "larry", "lasso",
    "lessen", "lesser", "lesson", "lessor", "loffl", "lorry", "losses", "lossi", "lossle", "lossy",
    "marria", "marrie", "marriott", "marrow", "marry", "massac", "massag", "masses", "massiv",
    "merriam", "merrill", "merry", "messag", "messed", "messeng", "messes", "messi", "messy",
    "mirror", "missal", "missed", "misses", "missile", "missing", "mission", "missiv", "missouri",
    "misspel", "missus", "missy", "morris", "morrow", "mossy", "muffin", "muffl", "mussel",
    "narrat", "narrow", "nassr", "necess", "nissan", "norris", "offb", "offend", "offens", "offer",
    "offh", "offic", "offl", "offs", "parrish", "parrot", "passag", "passed", "passeng", "passer",
    "passes", "passing", "passion", "passiv", "passphr", "passport", "passth", "passwd",
    "password", "perrault", "perrier", "perry", "pessar", "pessim", "pierre", "porridg", "possess",
    "possib", "puffer", "puffi", "puffy", "quarr", "raffl", "ruffl", "russe", "russi", "saffro",
    "sassy", "serrat", "session", "sierra", "sorrel", "sorrow", "sorry", "suffer", "suffic",
    "suffix", "suffoc", "suffra", "suffus", "surreal", "surrend", "surrept", "surrey", "surrog",
    "surround", "sussex", "tariff", "tarrag", "tassel", "terrac", "terrai", "terrar", "terrest",
    "terrib", "terrier", "terrif", "territor", "terror", "terry", "tessel", "tesser", "tissue",
    "toffee", "tomorrow", "torren", "torrid", "tossed", "tossing", "traffic", "truffl", "turret",
    "tussl", "vassal", "vessel", "warran", "worri", "worry", "www",
];

/// Từ rất thông dụng mà bản tiếng Việt đúng vần nhưng không có nghĩa ("moẻ", "thoé", "ây").
///
/// Trước khi thêm: gõ đúng các phím đó theo cách thông thường (dấu ở cuối) không được là chữ có
/// nghĩa. "beef" là cách gõ "bề", "seen" là "sên". Xem `the_restored_words_mean_nothing`.
const NOT_VIETNAMESE: &[&str] = &[
    "ajax", "asus", "away", "aws", "axis", "boxes", "busy", "cheese", "chosen", "core", "cores",
    "deem", "defend", "defer", "defers", "dense", "deref", "derefs", "didn", "dir", "dirs", "dist",
    "does", "doesn", "door", "down", "exe", "geese", "ghost", "goes", "harm", "hex", "horse",
    "isn", "lorem", "major", "manga", "maps", "mere", "more", "nerf", "norm", "nose", "pair",
    "pairs", "para", "param", "params", "paris", "past", "pasta", "peer", "peers", "per", "perf",
    "perm", "perms", "pest", "piece", "pieces", "poor", "pops", "pos", "pose", "posix", "post",
    "puts", "queue", "queues", "raw", "refer", "refers", "refuse", "reset", "resets", "reuse",
    "reuses", "risc", "rose", "seems", "sees", "sense", "sofa", "soon", "sys", "taxi", "term",
    "terms", "things", "thirst", "those", "town", "trees", "turns", "virus", "war", "wax", "wi",
    "worst", "wow", "wrong", "zara", "zens", "zero", "zeros", "zips", "zoo", "zoom", "zooms",
    "zoos",
];

/// Tên hay đánh số ("test1", "list2", "ver3"), hay ghép ("test_case", "test@…"): dính liền chữ số,
/// gạch dưới hay "@" thì là tên, không phải "tét", "lít", "vẻ". Từ Việt hay đi kèm số ("lớp12",
/// "có2") không nằm ở đây.
const NUMBERED: &[&str] = &[
    "box", "bus", "host", "list", "post", "row", "test", "tests", "var", "ver",
];

/// Các phím là một tên trong [`NUMBERED`] và ký tự kế tiếp cho thấy nó đúng là tên.
pub(crate) fn is_name_before(keys: &[char], next: char) -> bool {
    (next.is_ascii_digit() || matches!(next, '_' | '@')) && is_one_of(NUMBERED, keys)
}

fn is_one_of(words: &[&str], keys: &[char]) -> bool {
    words.iter().any(|w| {
        w.len() == keys.len() && w.chars().zip(keys).all(|(w, k)| k.eq_ignore_ascii_case(&w))
    })
}

/// Từ vừa gõ xong chắc chắn là tiếng Anh dù ghép được thành âm tiết tiếng Việt. "USA" chỉ khi viết
/// hoa cả: "usa" là cách gõ "úa".
pub(crate) fn is_common_word(keys: &[char]) -> bool {
    is_one_of(NOT_VIETNAMESE, keys) || keys == ['U', 'S', 'A']
}

/// Các phím đã gõ là một trong những từ trên có chữ đúp (không kể hoa thường).
pub(crate) fn has_double_letters(keys: &[char]) -> bool {
    // "Loss" viết hoa chữ đầu là đang gõ "Los" (Los Angeles).
    keys == ['l', 'o', 's', 's']
        || is_one_of(WHOLE, keys)
        || STARTS
            .iter()
            .any(|w| keys.get(..w.len()).is_some_and(|k| is_one_of(&[w], k)))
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
        // "ái", "nè", "víu", "thít", "tãi", "rể", "dế", "ướt", "tém", "đền", "dí", "sến" có nghĩa, nhưng không
        // ai gõ chúng bằng axis, nerf, virus, thirst, taxi, refer, defers, worst, terms, defend, dirs, sense.
        assert_eq!(
            shown.join(" "),
            "ẫ asus ây ắ ái boé buý cheese choén coẻ coé dêm đền dể dế dến dề dế đin dỉ dí dít \
             doé doén dổ dơn ễ geese ghót goé hảm hẽ hoé ín loẻm mảo mâng máp mể moẻ nè nỏm noé \
             pải pái pẩ pẩm pấm pái pát pất pể pế pẻ pè pẻm pém pét piêc piếc pổ póp pó poé põi \
             pót pút quêu quếu ră rể rế rếu rết resets rếu reuses ríc roé sếm sế sến soà sôn sý \
             tãi tẻm tém thíng thít thoé tơn trế tún víu ửa ữa ưi ướt ươ ưởng zẩ zén zẻo zéo zíp \
             zô zôm zốm zố"
        );
    }
}
