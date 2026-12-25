//! Từ tiếng Anh thông dụng có chữ s, f, r viết đúp.
//!
//! Trong Telex gõ đúp phím thanh là huỷ dấu, nên "password" thành "pasword", "office" thành "ofice".
//! Gặp đúng các từ này thì giữ nguyên cả hai chữ. Chỉ nhận từ mà bản một chữ không có nghĩa: gõ
//! "carr" để được "car", "off" để được "of", "tesst" để được "test" vẫn như cũ.

/// Chỉ khi cả từ đúng bằng mục này: gõ thêm chữ khác ("passte" → paste) thì lại là huỷ dấu.
const WHOLE: &[&str] = &[
    "amass", "bass", "boss", "buff", "chess", "cuff", "gauss", "geoff", "guess", "hosts", "ieee",
    "kiss", "less", "mass", "mess", "miss", "moss", "muff", "pass", "posts", "puff", "riff",
    "sass", "swiss", "tests", "toss", "truss", "uses", "wwdc", "wwe", "wwf", "wwi", "wwii",
];

/// Phần đầu đủ riêng để nhận ra từ, kể cả các dạng thêm đuôi (errors, officer, sessions).
const STARTS: &[&str] = &[
    "affab", "affair", "affect", "affid", "affili", "affin", "affir", "affix", "affleck", "afflic",
    "afflu", "afford", "affron", "arrakis", "arrang", "array", "arrear", "arrest", "arriv",
    "arrog", "arrow", "assad", "assam", "assang", "assass", "assaul", "assembl", "assert",
    "assess", "asset", "assign", "assisi", "assist", "associ", "assort", "assum", "assur", "assyr",
    "baffin", "baffl", "barrac", "barrag", "barred", "barrel", "barren", "barret", "barric",
    "barrier", "barring", "barrist", "barros", "barrow", "barry", "bassam", "berri", "berry",
    "bessel", "bessie", "bissau", "borrow", "bosses", "bossy", "buffal", "buffer", "buffet",
    "buffon", "buffoo", "burrit", "burrow", "canaan", "carrey", "carriage", "carrie", "carroll",
    "carrot", "carry", "cassan", "cassav", "casset", "cassi", "cessat", "chauff", "cherr",
    "chessb", "chiff", "cirrus", "coeffic", "coffee", "coffin", "correa", "correct", "correl",
    "corresp", "corrid", "corrob", "corrod", "corros", "corrupt", "cossack", "currenc", "current",
    "curricul", "currie", "curry", "daffo", "darren", "darrow", "dassault", "derrick", "derrie",
    "desser", "diff", "discuss", "dissec", "dissen", "disser", "dissid", "dissim", "dissip",
    "dissoc", "dissol", "disson", "dissua", "dossier", "duffel", "duffy", "effect", "effici",
    "effig", "efflu", "effort", "effus", "errand", "errat", "errmsg", "errno", "errone", "error",
    "essay", "essen", "essex", "garrett", "garris", "garry", "geoffr", "gerrard", "gerrit",
    "giraff", "goffin", "gossip", "guerr", "guessed", "guesses", "guessing", "harri", "harrow",
    "harry", "hassan", "hassle", "haussm", "herrer", "herring", "herrman", "hesse", "hessian",
    "hissing", "hoffm", "horrend", "horrib", "horrid", "horrif", "horror", "hurri", "hurry",
    "hussa", "husse", "interrup", "irradi", "irrati", "irregul", "irrelev", "irrepl", "irresi",
    "irresp", "irrever", "irrevoc", "irrig", "irrita", "issu", "kassel", "kerrig", "kerry",
    "kissed", "kisses", "kissing", "larry", "lassie", "lasso", "lessen", "lesser", "lessing",
    "lesson", "lessor", "loffl", "lorrai", "lorry", "losses", "lossi", "lossle", "lossy", "luffy",
    "lussac", "marrak", "marria", "marrie", "marriott", "marrow", "marry", "massac", "massag",
    "masses", "massiv", "merrel", "merriam", "merrick", "merrill", "merry", "messag", "messed",
    "messeng", "messers", "messes", "messi", "messy", "mirror", "missal", "missed", "misses",
    "missile", "missing", "mission", "missis", "missiv", "missouri", "misspel", "missus", "missy",
    "morris", "morrow", "mossy", "muffin", "muffl", "murray", "mussel", "mussol", "narrat",
    "narrow", "nassau", "nasser", "nassr", "necess", "nissan", "norris", "offb", "offend",
    "offens", "offer", "offh", "offic", "offl", "offs", "parrish", "parrot", "parry", "passag",
    "passed", "passeng", "passer", "passes", "passing", "passion", "passiv", "passphr", "passport",
    "passth", "passwd", "password", "perrault", "perrier", "perry", "pessar", "pessim", "pierre",
    "pissar", "poisson", "porridg", "possess", "possib", "puffer", "puffi", "puffy", "quarr",
    "raffl", "rossi", "rosso", "ruffl", "russe", "russi", "russo", "saffro", "sassan", "sassy",
    "serran", "serrat", "session", "sierra", "sorrel", "sorren", "sorrow", "sorry", "suffer",
    "suffic", "suffix", "suffoc", "suffolk", "suffra", "suffus", "surreal", "surrend", "surrept",
    "surrey", "surrog", "surround", "sussex", "tariff", "tarrag", "tarrant", "tassel", "terra",
    "terrel", "terrest", "terrib", "terrier", "terrif", "territor", "terror", "terry", "tessa",
    "tessel", "tesser", "thierry", "tiffany", "tissue", "toffee", "tomorrow", "torre", "torrid",
    "tossed", "tossing", "traffic", "traffor", "triass", "truffl", "turret", "tussl", "tyrrel",
    "uffizi", "vassal", "vessel", "warran", "worri", "worry", "www", "zorro",
];

/// Từ rất thông dụng mà bản tiếng Việt đúng vần nhưng không có nghĩa ("moẻ", "thoé", "ây").
///
/// Trước khi thêm: gõ đúng các phím đó theo cách thông thường (dấu ở cuối) không được là chữ có
/// nghĩa. "beef" là cách gõ "bề", "seen" là "sên". Xem `the_restored_words_mean_nothing`.
const NOT_VIETNAMESE: &[&str] = &[
    "ajax", "asus", "aux", "away", "aws", "axis", "boast", "boats", "boom", "booms", "boxes",
    "busy", "buys", "cheer", "cheese", "chosen", "coast", "coats", "core", "cores", "deem",
    "defend", "defer", "defers", "dense", "deref", "derefs", "des", "didn", "dir", "dirs", "disc",
    "discs", "dist", "does", "doesn", "doom", "door", "down", "ex", "exe", "geese", "gems",
    "ghost", "gist", "goats", "goes", "guns", "guys", "gw", "harm", "hex", "hoax", "horse", "imf",
    "ips", "isn", "isp", "kings", "kw", "lorem", "major", "manga", "maps", "marx", "mere", "more",
    "mw", "nerf", "noir", "norm", "nose", "pair", "pairs", "para", "param", "params", "paris",
    "past", "pasta", "pax", "pays", "peer", "peers", "per", "perf", "perm", "perms", "pest",
    "pets", "piece", "pieces", "poems", "poets", "poor", "pops", "pos", "pose", "posix", "post",
    "pots", "puts", "queer", "queue", "queues", "raw", "refer", "refers", "refuse", "reset",
    "resets", "reuse", "reuses", "rings", "risc", "roar", "roast", "rose", "seems", "sees",
    "sense", "sims", "sofa", "soon", "swot", "sys", "taxi", "term", "terms", "things", "thirst",
    "those", "town", "trees", "turns", "ux", "virus", "war", "wax", "wi", "worst", "wow", "wrong",
    "xerxes", "zara", "zens", "zero", "zeros", "zips", "zoo", "zoom", "zooms", "zoos",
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
/// hoa cả: "usa" là cách gõ "úa". "ARN", "mARN" (sách sinh học) cũng vậy: "marn" là "mản".
pub(crate) fn is_common_word(keys: &[char]) -> bool {
    is_one_of(NOT_VIETNAMESE, keys)
        || keys == ['U', 'S', 'A']
        || matches!(keys, ['A', 'R', 'N'] | ['m' | 'r' | 't', 'A', 'R', 'N'])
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
        // "mã", "xế" cũng thế: chỉ ai bỏ nhầm dấu hai lần mới ra marx, xerxes.
        // "hẻo" ("hẻo lánh") thì có người gõ bằng hero, nên hero không nằm trong bảng.
        assert_eq!(
            shown.join(" "),
            "ẫ asus ãu ây ắ ái boát boát bôm bốm boé buý buý chể cheese choén coát coát coẻ coé dêm \
             đền dể dế dến dề dế dé đin dỉ dí díc discs dít doé doén dôm dổ dơn ẽ ễ geese gém ghót \
             gít goát goé gún guý gư hảm hẽ hoã hoé ìm íp ín íp kíng kư loẻm mảo mâng máp mã mể moẻ mư \
             nè nỏi nỏm noé pải pái pẩ pẩm pấm pái pát pất pã páy pể pế pẻ pè pẻm pém pét pét piêc \
             piếc poém poét pổ póp pó poé põi pót pót pút quể quêu quếu ră rể rế rếu rết resets rếu \
             reuses ríng ríc roả roát roé sếm sế sến sím soà sôn sươt sý tãi tẻm tém thíng thít thoé \
             tơn trế tún ũ víu ửa ữa ưi ướt ươ ưởng xế zẩ zén zẻo zéo zíp zô zôm zốm zố"
        );
    }
}
