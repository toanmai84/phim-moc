//! Từ tiếng Anh thông dụng có chữ s, f, r viết đúp.
//!
//! Trong Telex gõ đúp phím thanh là huỷ dấu, nên "password" thành "pasword", "office" thành "ofice".
//! Gặp đúng các từ này thì giữ nguyên cả hai chữ. Chỉ nhận từ mà bản một chữ không có nghĩa: gõ
//! "carr" để được "car", "off" để được "of", "tesst" để được "test" vẫn như cũ.

use std::cmp::Ordering;

/// Chỉ khi cả từ đúng bằng mục này: gõ thêm chữ khác ("passte" → paste) thì lại là huỷ dấu.
const WHOLE: &[&str] = &[
    "amass", "arr", "bass", "boss", "buff", "chess", "cuff", "duff", "gauss", "geoff", "guess",
    "guru", "hajj", "hess", "hosts", "huff", "ieee", "kerr", "kiss", "less", "mass", "mess",
    "miss", "moss", "muff", "pass", "posts", "puff", "riff", "ross", "russ", "sass", "siri",
    "swiss", "tess", "tests", "toss", "truss", "uses", "voss", "wwdc", "wwe", "wwf", "wwi", "wwii",
];

/// Phần đầu đủ riêng để nhận ra từ, kể cả các dạng thêm đuôi (errors, officer, sessions).
const STARTS: &[&str] = &[
    "affab",
    "affair",
    "affect",
    "affid",
    "affili",
    "affin",
    "affir",
    "affix",
    "affleck",
    "afflic",
    "afflu",
    "afford",
    "affores",
    "affric",
    "affron",
    "arrakis",
    "arrang",
    "array",
    "arrear",
    "arrest",
    "arrhyth",
    "arriv",
    "arrog",
    "arrond",
    "arrow",
    "assad",
    "assail",
    "assam",
    "assang",
    "assass",
    "assaul",
    "assay",
    "assembl",
    "assent",
    "assert",
    "assess",
    "asset",
    "assign",
    "assimil",
    "assisi",
    "assist",
    "associ",
    "assort",
    "assum",
    "assur",
    "assyr",
    "aussie",
    "baffin",
    "baffl",
    "barrac",
    "barrag",
    "barred",
    "barrel",
    "barren",
    "barret",
    "barric",
    "barrier",
    "barring",
    "barrio",
    "barrist",
    "barron",
    "barros",
    "barrow",
    "barry",
    "bassam",
    "basset",
    "bassis",
    "bassli",
    "bassoon",
    "berri",
    "berry",
    "bessarab",
    "bessel",
    "bessie",
    "bissau",
    "borrow",
    "bossa",
    "bosses",
    "bossy",
    "buffal",
    "buffer",
    "buffet",
    "buffon",
    "buffoo",
    "buffs",
    "burrell",
    "burrit",
    "burrow",
    "caffein",
    "canaan",
    "carrey",
    "carriage",
    "carrie",
    "carrion",
    "carroll",
    "carrot",
    "carry",
    "cassan",
    "cassav",
    "cassero",
    "casset",
    "cassi",
    "cassock",
    "cassowar",
    "cerrad",
    "cerro",
    "cessat",
    "cessna",
    "charred",
    "chassis",
    "chauff",
    "cherr",
    "chessb",
    "chiff",
    "cirrho",
    "cirrus",
    "cocoon",
    "coeffic",
    "coffee",
    "coffin",
    "correa",
    "correct",
    "corregid",
    "correl",
    "corresp",
    "corrid",
    "corrob",
    "corrod",
    "corros",
    "corrug",
    "corrupt",
    "cossack",
    "curran",
    "currenc",
    "current",
    "curricul",
    "currie",
    "curry",
    "daddi",
    "daddy",
    "daffo",
    "darrel",
    "darren",
    "darrow",
    "darryl",
    "dassault",
    "dassler",
    "derrick",
    "derrie",
    "derry",
    "dessau",
    "desser",
    "diarr",
    "diff",
    "discuss",
    "dissat",
    "dissec",
    "dissemin",
    "dissen",
    "disser",
    "dissid",
    "dissim",
    "dissip",
    "dissoc",
    "dissol",
    "disson",
    "dissua",
    "dossier",
    "duffel",
    "duffy",
    "effect",
    "effem",
    "effica",
    "effici",
    "effig",
    "efflu",
    "effort",
    "effus",
    "errand",
    "errat",
    "errmsg",
    "errno",
    "errone",
    "error",
    "essay",
    "essen",
    "essex",
    "exxon",
    "garrett",
    "garrick",
    "garris",
    "garry",
    "gassed",
    "gassing",
    "geoffr",
    "gerrard",
    "gerrit",
    "gerry",
    "giraff",
    "goffin",
    "gossam",
    "gossip",
    "guerr",
    "guessed",
    "guesses",
    "guessing",
    "harass",
    "harri",
    "harrow",
    "harry",
    "hassan",
    "hassle",
    "haussm",
    "herrer",
    "herring",
    "herrman",
    "hesse",
    "hessian",
    "hissing",
    "hoffm",
    "horrend",
    "horrib",
    "horrid",
    "horrif",
    "horror",
    "hurri",
    "hurry",
    "hussa",
    "husse",
    "interrup",
    "irradi",
    "irrati",
    "irrawad",
    "irreco",
    "irredu",
    "irregul",
    "irrelev",
    "irrelig",
    "irremov",
    "irrepar",
    "irrepl",
    "irresi",
    "irresol",
    "irresp",
    "irrever",
    "irrevoc",
    "irrig",
    "irrita",
    "issu",
    "kassel",
    "kasserin",
    "kerrig",
    "kerry",
    "kessel",
    "kissed",
    "kisser",
    "kisses",
    "kissing",
    "larry",
    "lassie",
    "lasso",
    "lessen",
    "lesser",
    "lessing",
    "lesson",
    "lessor",
    "loffl",
    "lorrai",
    "lorri",
    "lorry",
    "losses",
    "lossi",
    "lossle",
    "lossy",
    "luffy",
    "lussac",
    "marrak",
    "marred",
    "marria",
    "marrie",
    "marriott",
    "marrow",
    "marry",
    "massac",
    "massag",
    "masses",
    "massey",
    "massif",
    "massiv",
    "merrel",
    "merriam",
    "merrick",
    "merrill",
    "merry",
    "messag",
    "messed",
    "messeng",
    "messers",
    "messes",
    "messi",
    "messy",
    "mirror",
    "missal",
    "missed",
    "misses",
    "missile",
    "missing",
    "mission",
    "missis",
    "missiv",
    "missouri",
    "misspel",
    "missus",
    "missy",
    "moffat",
    "mongoose",
    "morris",
    "morrow",
    "mossad",
    "mossy",
    "muffin",
    "muffl",
    "murray",
    "mussel",
    "mussol",
    "narrat",
    "narrow",
    "nassau",
    "nasser",
    "nassr",
    "necess",
    "nissan",
    "nissin",
    "norris",
    "nussbaum",
    "offal",
    "offb",
    "offence",
    "offend",
    "offens",
    "offer",
    "offh",
    "offic",
    "offl",
    "offs",
    "orrer",
    "ossicl",
    "ossif",
    "parrish",
    "parrot",
    "parry",
    "passag",
    "passant",
    "passat",
    "passed",
    "passeng",
    "passer",
    "passes",
    "passiflor",
    "passing",
    "passion",
    "passiv",
    "passphr",
    "passport",
    "passth",
    "passwd",
    "password",
    "perrault",
    "perrier",
    "perrin",
    "perrot",
    "perry",
    "pessar",
    "pessim",
    "pierre",
    "pissar",
    "poisson",
    "porridg",
    "possess",
    "possib",
    "possum",
    "puffb",
    "puffer",
    "puffi",
    "puffs",
    "puffy",
    "pussy",
    "quarr",
    "raffl",
    "referee",
    "rossi",
    "rossman",
    "rosso",
    "ruffl",
    "russe",
    "russi",
    "russo",
    "safflow",
    "saffro",
    "sassaf",
    "sassan",
    "sassuol",
    "sassy",
    "saussur",
    "serra",
    "session",
    "sierra",
    "sissy",
    "soisson",
    "sorrel",
    "sorren",
    "sorrow",
    "sorry",
    "suffer",
    "suffic",
    "suffix",
    "suffoc",
    "suffolk",
    "suffra",
    "suffus",
    "surreal",
    "surrend",
    "surrept",
    "surrey",
    "surrog",
    "surround",
    "sussex",
    "tariff",
    "tarrag",
    "tarrant",
    "tarred",
    "tassel",
    "tassign",
    "terra",
    "terrel",
    "terrest",
    "terrib",
    "terrier",
    "terrif",
    "territor",
    "terror",
    "terry",
    "tessa",
    "tessel",
    "tesser",
    "thessal",
    "thierry",
    "tiffany",
    "tissot",
    "tissue",
    "toffee",
    "tomorrow",
    "torre",
    "torrid",
    "tossed",
    "tossing",
    "traffic",
    "traffor",
    "triass",
    "truffl",
    "trusses",
    "turret",
    "tussl",
    "tussock",
    "tyrrel",
    "uffizi",
    "ussuri",
    "vassal",
    "vessel",
    "warran",
    "worri",
    "worry",
    "www",
    "zorro",
];

/// Từ rất thông dụng mà bản tiếng Việt đúng vần nhưng không có nghĩa ("moẻ", "thoé", "ây").
///
/// Trước khi thêm: gõ đúng các phím đó theo cách thông thường (dấu ở cuối) không được là chữ có
/// nghĩa. "beef" là cách gõ "bề", "seen" là "sên". Xem `the_restored_words_mean_nothing`.
const NOT_VIETNAMESE: &[&str] = &[
    "ajax", "asus", "aux", "away", "aws", "axis", "boar", "boast", "boats", "boom", "booms",
    "boris", "born", "bosch", "boxes", "busy", "buys", "cheer", "cheese", "chosen", "coast",
    "coats", "core", "cores", "darfur", "deem", "defend", "defer", "defers", "dense", "deref",
    "derefs", "des", "didn", "diets", "dir", "dirs", "disc", "discs", "dist", "does", "doesn",
    "doom", "door", "doris", "down", "drawn", "ex", "exe", "gangs", "geese", "gems", "germ",
    "ghost", "gist", "goats", "goes", "gums", "guns", "guys", "gw", "hangars", "harm", "hex",
    "hoax", "horse", "imf", "ips", "isn", "isp", "kings", "kw", "kwon", "liar", "lorem", "macaw",
    "major", "manga", "maps", "marx", "mere", "moons", "more", "mw", "nerf", "nginx", "niece",
    "noir", "norm", "nose", "nuns", "oar", "pair", "pairs", "para", "param", "params", "paris",
    "past", "pasta", "pawn", "pawns", "pax", "pays", "peer", "peers", "pens", "per", "perf",
    "perm", "perms", "pest", "pets", "piece", "pieces", "poems", "poets", "poor", "pops", "porn",
    "pos", "pose", "posix", "post", "pots", "puns", "pups", "puts", "queer", "queue", "queues",
    "raw", "refer", "refers", "refuse", "reset", "resets", "reuse", "reuses", "rings", "risc",
    "roar", "roast", "roofs", "rose", "seems", "sees", "sense", "sims", "sings", "soaps", "sofa",
    "soon", "sworn", "swot", "sys", "taxi", "teens", "term", "terms", "things", "thirst", "those",
    "tongs", "tons", "torn", "town", "trees", "trips", "troops", "turns", "use", "usr", "ux",
    "virus", "war", "wax", "wi", "worm", "worn", "worst", "wow", "wrong", "xerxes", "zara", "zens",
    "zero", "zeros", "zips", "zoo", "zoom", "zooms", "zoos",
];

/// Tên hay đánh số ("test1", "list2", "ver3"), hay ghép ("test_case", "test@…"): dính liền chữ số,
/// gạch dưới hay "@" thì là tên, không phải "tét", "lít", "vẻ". Từ Việt hay đi kèm số ("lớp12",
/// "có2") không nằm ở đây.
const NUMBERED: &[&str] = &[
    "box", "bus", "host", "list", "post", "row", "test", "tests", "var", "ver",
];

/// Đuôi tên file hay gặp mà chữ Việt cùng phím ("gì", "rả", "tả", "lít") không thể viết dính sau dấu chấm.
pub(crate) const EXTENSIONS: &[&str] = &[
    "ass", "cer", "gif", "ics", "jar", "list", "rar", "tar", "tex", "war",
];

/// Mở đầu tên trong mã nguồn: "is_valid", "max_size". "Mã_số" cũng hay được viết liền như vậy, nhưng khi ấy
/// không ai gõ dấu.
const BEFORE_UNDERSCORE: &[&str] = &["as", "has", "is", "last", "max", "os", "us"];

/// Trước dấu nháy: "won't", "there's". Chữ Việt cùng phím ("ươn", "thể") gõ theo thứ tự khác.
const BEFORE_APOSTROPHE: &[&str] = &["hasn", "here", "how", "there", "won"];

/// Ký tự kế tiếp cho thấy các phím đúng là một từ tiếng Anh.
pub(crate) fn is_name_before(keys: &[char], next: char) -> bool {
    match next {
        '_' => is_one_of(NUMBERED, keys) || is_one_of(BEFORE_UNDERSCORE, keys),
        '@' | '0'..='9' => is_one_of(NUMBERED, keys),
        '\'' | '’' => is_one_of(BEFORE_APOSTROPHE, keys),
        _ => false,
    }
}

pub(crate) fn is_one_of(words: &[&str], keys: &[char]) -> bool {
    words.iter().any(|w| {
        w.len() == keys.len() && w.chars().zip(keys).all(|(w, k)| k.eq_ignore_ascii_case(&w))
    })
}

/// Từ vừa gõ xong chắc chắn là tiếng Anh dù ghép được thành âm tiết tiếng Việt. "USA" chỉ khi viết
/// hoa cả: "usa" là cách gõ "úa", "ddr" là "đr". "ARN", "mARN" (sách sinh học) cũng vậy: "marn" là "mản".
pub(crate) fn is_common_word(keys: &[char]) -> bool {
    is_in_order(NOT_VIETNAMESE, keys)
        || matches!(keys, ['U', 'S', 'A'] | ['D', 'D', 'R'])
        || matches!(keys, ['A', 'R', 'N'] | ['m' | 'r' | 't', 'A', 'R', 'N'])
}

/// Các phím đã gõ là một trong những từ trên có chữ đúp (không kể hoa thường).
pub(crate) fn has_double_letters(keys: &[char]) -> bool {
    // "Loss" viết hoa chữ đầu là đang gõ "Los" (Los Angeles).
    keys == ['l', 'o', 's', 's'] || is_in_order(WHOLE, keys) || has_start(keys)
}

/// Các phím bắt đầu bằng một mục của [`STARTS`]. Hàm này chạy ở mọi phím: bảng xếp theo thứ tự và không mục
/// nào là phần đầu của mục khác, nên chỉ cần xem mục đứng ngay trước.
fn has_start(keys: &[char]) -> bool {
    let after = STARTS.partition_point(|word| compare(word, keys) != Ordering::Greater);
    let start = after.checked_sub(1).and_then(|at| STARTS.get(at));
    start.is_some_and(|word| {
        let same = |(w, k): (char, &char)| k.eq_ignore_ascii_case(&w);
        word.len() <= keys.len() && word.chars().zip(keys).all(same)
    })
}

/// Như [`is_one_of`], cho bảng đã xếp theo thứ tự.
fn is_in_order(words: &[&str], keys: &[char]) -> bool {
    words.binary_search_by(|word| compare(word, keys)).is_ok()
}

fn compare(word: &str, keys: &[char]) -> Ordering {
    word.chars().cmp(keys.iter().map(char::to_ascii_lowercase))
}

#[cfg(test)]
mod tests {
    use super::{NOT_VIETNAMESE, STARTS, WHOLE, has_double_letters, is_common_word};
    use crate::{Options, convert};

    #[test]
    fn the_tables_can_be_searched_by_halves() {
        for table in [WHOLE, STARTS, NOT_VIETNAMESE] {
            assert!(table.is_sorted_by(|a, b| a < b), "{table:?}");
        }
        for pair in STARTS.windows(2) {
            assert!(!pair[1].starts_with(pair[0]), "{pair:?}");
        }
        let keys = |word: &str| word.chars().collect::<Vec<_>>();
        for word in STARTS {
            assert!(has_double_letters(&keys(word)));
            assert!(has_double_letters(&keys(&(word.to_uppercase() + "zz"))));
        }
        for word in WHOLE {
            assert!(has_double_letters(&keys(word)));
        }
        for word in NOT_VIETNAMESE {
            assert!(is_common_word(&keys(word)));
        }
        for word in ["", "a", "aff", "zzz", "đi", "vieets"] {
            assert!(!has_double_letters(&keys(word)), "{word}");
        }
    }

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
            "ẫ asus ãu ây ắ ái boả boát boát bôm bốm bói bỏn bóch boé buý buý chể cheese choén coát \
         coát coẻ coé dảu dêm đền dể dế dến dề dế dé đin diét dỉ dí díc discs dít doé doén dôm dổ \
         dói dơn drăn ẽ ễ gáng geese gém gẻm ghót gít goát goé gúm gún guý gư hấng hảm hẽ hoã hoé \
         ìm íp ín íp kíng kư kươn lỉa loẻm măc mảo mâng máp mã mể mốn moẻ mư nè ngĩn niêc nỏi nỏm \
         noé nún oả pải pái pẩ pẩm pấm pái pát pất păn pắn pã páy pể pế pén pẻ pè pẻm pém pét pét \
         piêc piếc poém poét pổ póp pỏn pó poé põi pót pót pún púp pút quể quêu quếu ră rể rế rếu \
         rết resets rếu reuses ríng ríc roả roát rố roé sếm sế sến sím síng soáp soà sôn sưởn \
         sươt sý tãi tến tẻm tém thíng thít thoé tóng tón tỏn tơn trế tríp trốp tún úe ủ ũ víu ửa \
         ữa ưi ưởm ưởn ướt ươ ưởng xế zẩ zén zẻo zéo zíp zô zôm zốm zố"
        );
    }
}
