//! Nhận ra người dùng đang gõ cả một câu tiếng Anh mà quên đổi sang E.
//!
//! "is", "of", "this", "now" cũng là cách gõ "í", "ò", "thí", "nơ": riêng từng từ thì không đoán được.
//! Nhưng "the", "with", "from" thì chắc chắn là tiếng Anh, và người Việt chen từ Anh vào câu thường chỉ
//! chen danh từ ("cái app í", "team bên em"), không chen các từ nối đó. Vì vậy:
//!
//! - Chỉ từ nối tiếng Anh mới bắt đầu một câu Anh. Một từ tiếng Việt bất kỳ là hết.
//! - Từ hiếm trong tiếng Việt ("í", "ò") giữ nguyên phím khi đang trong câu Anh; từ hay dùng ("bên",
//!   "lát", "ít") còn phải đứng ngay sau một từ nối, hoặc câu Anh đã dài.
//! - Hết một vế câu thì phải chắc lại từ đầu: "Thank you for your email, bên em…".
//! - Người dùng xoá từ vừa bị trả nguyên phím rồi gõ lại đúng từ đó: lần này là tiếng Việt.
//! - Câu chưa có chữ Việt nào mà có từ Anh không ai chen vào câu Việt ("believed", "unusual"; xem
//!   [`words::is_borrowed`]) thì cũng là bằng chứng, nhưng yếu: đoán hớ thì quay lại trả chữ Việt.
//! - Từ đầu câu chưa có gì để đoán nên cứ hiện chữ Việt; từ ngay sau nó chắc chắn là tiếng Anh thì quay
//!   lại sửa nó ("Thí option" → "This option"), xem [`Earlier`].
//! - Không chắc thì để như tiếng Việt: thà sót từ Anh còn hơn hỏng chữ Việt.
//!
//! Câu tiếng Việt cũng có các cụm quen ("Pro Max", "xe bus", "best seller"): biết từ đứng cạnh là biết từ
//! nào không phải tiếng Việt, xem [`AFTER`], [`BEFORE`], [`CAPITALS`].

use crate::Options;
use crate::{compose, english, mend, syllable, words};

/// Từ nối, đại từ, trợ động từ tiếng Anh. Không có từ mà người Việt hay chen một mình (like, all, new,
/// next, only, need, via).
const LINKS: &[&str] = &[
    "about",
    "after",
    "against",
    "ago",
    "also",
    "although",
    "among",
    "and",
    "another",
    "any",
    "are",
    "aren",
    "at",
    "became",
    "because",
    "been",
    "before",
    "being",
    "between",
    "both",
    "but",
    "by",
    "could",
    "couldn",
    "despite",
    "didn",
    "does",
    "doesn",
    "during",
    "each",
    "either",
    "every",
    "for",
    "from",
    "had",
    "has",
    "hasn",
    "have",
    "haven",
    "here",
    "herself",
    "himself",
    "how",
    "however",
    "if",
    "into",
    "is",
    "isn",
    "it",
    "its",
    "itself",
    "just",
    "might",
    "must",
    "neither",
    "not",
    "of",
    "onto",
    "or",
    "other",
    "our",
    "she",
    "should",
    "shouldn",
    "since",
    "some",
    "such",
    "that",
    "the",
    "their",
    "them",
    "themselves",
    "then",
    "there",
    "these",
    "they",
    "this",
    "those",
    "through",
    "until",
    "upon",
    "was",
    "wasn",
    "we",
    "were",
    "weren",
    "what",
    "when",
    "where",
    "whether",
    "which",
    "while",
    "who",
    "whom",
    "whose",
    "why",
    "will",
    "with",
    "within",
    "without",
    "would",
    "wouldn",
    "you",
    "your",
];

/// Từ Anh trùng mặt chữ với âm tiết Việt không dấu: không nói lên điều gì.
const NEUTRAL: &[&str] = &[
    "a", "am", "an", "be", "bin", "buy", "can", "com", "cue", "day", "do", "due", "gem", "go",
    "gun", "guy", "he", "hi", "him", "i", "in", "lay", "long", "man", "may", "me", "men", "my",
    "no", "on", "pan", "pay", "pen", "ran", "re", "roe", "rue", "run", "say", "so", "song", "sue",
    "sun", "ten", "than", "thin", "tin", "to", "true", "try", "via",
];

/// Đứng giữa một cái tên nước ngoài ("Rio de Janeiro") thì không phải chữ Việt.
const PARTICLES: &[&str] = &["da", "de", "di", "du", "la", "le", "van", "von"];

/// Từ nhỏ đứng giữa chữ đang ngờ và từ cho biết đó là tiếng Anh: "Á a professional" → As a professional.
const BRIDGES: &[&str] = &["a", "an", "in", "my", "no", "on", "so", "to"];

/// Trùng phím với chữ Việt rất hay đi với từ Anh ("đi trekking", "ít topping"): từ sau phải thật chắc.
const WEAK: &[&str] = &["did", "its"];

/// Từ nhỏ hay mở đầu một câu Anh, gõ vào thì ra chữ Việt hiếm gặp ("í", "ò", "ì", "nơ", "thí"): câu
/// ngay trước là tiếng Anh thì từ này mở đầu câu cũng là tiếng Anh.
const SMALL: &[&str] = &[
    "has", "here", "how", "if", "is", "most", "must", "nor", "now", "of", "off", "or", "see",
    "there", "these", "this", "us", "was",
];

/// Ra chữ Việt ít gặp ("ứa", "tét", "hót"): đang trong câu Anh là đủ.
const RARE: &[&str] = &[
    "arm", "arms", "bar", "bars", "bits", "boots", "box", "burn", "burns", "bus", "cars", "chair",
    "charm", "chars", "chest", "chips", "choir", "chose", "corn", "cost", "days", "deer", "docs",
    "dust", "far", "gaps", "gas", "gets", "hairs", "hangs", "her", "hero", "his", "honor", "horn",
    "host", "keeps", "lens", "lets", "lose", "loses", "lungs", "meets", "noon", "os", "owns",
    "photos", "pins", "rats", "ref", "refs", "roof", "room", "rooms", "row", "rows", "runs",
    "says", "seem", "seen", "sits", "sons", "tens", "terse", "test", "tips", "tops", "towns",
    "tree", "trees", "trust", "turn", "turns", "vast", "verse", "wars", "won", "worms",
];

/// Ra chữ Việt hay dùng ("bên", "lát", "ít", "môn"): phải chắc hơn.
const COMMON: &[&str] = &[
    "air", "airs", "as", "bats", "bays", "beef", "been", "beer", "bees", "best", "bias", "burst",
    "caps", "car", "cast", "cats", "cuts", "did", "hair", "hits", "its", "last", "list", "lost",
    "lots", "low", "max", "mix", "moon", "nest", "own", "queen", "rays", "rest", "roots", "rust",
    "sets", "sex", "six", "songs", "tar", "tax", "teen", "theme", "thus", "too", "trans", "turf",
    "vary",
];

/// Hiện chữ Việt ít gặp mà từ ngay sau là một trong [`CLEAR`] thì quay lại sửa từ này: "ứa the" → was the.
const BEFORE_CLEAR: &[&str] = &[
    "as", "born", "did", "has", "her", "his", "if", "is", "its", "of", "or", "this", "was", "won",
];

/// Từ nối tiếng Anh mà không câu Việt nào chen vào, kể cả câu chat ("but", "and" thì có người chen).
const CLEAR: &[&str] = &[
    "after", "also", "because", "before", "being", "between", "by", "for", "from", "had", "into",
    "not", "our", "since", "such", "that", "the", "their", "them", "then", "they", "those",
    "through", "until", "were", "what", "when", "where", "which", "while", "who", "with", "would",
    "your",
];

/// Như trên, và từ ngay sau là bất kỳ từ nào chắc chắn không phải tiếng Việt cũng đủ: "hí career" → his
/// career. "Í", "ò", "á" thì không: "cái app í update rồi".
const BEFORE_FOREIGN: &[&str] = &["has", "her", "his", "or", "this", "was", "won"];

/// Hai từ đi liền nhau mà ở đâu cũng là tiếng Anh: chữ Việt cùng phím không ghép được với nhau ("há bên",
/// "lít ò", "hí ơn"). Từ sau tự ra chữ Việt cũng không sao.
const COUPLES: &[(&str, &[&str])] = &[
    ("as", &["its", "seen"]),
    ("bars", &["of"]),
    ("best", &["of"]),
    ("days", &["of"]),
    ("has", &["been", "its", "lost", "won"]),
    ("her", &["best", "honor", "last", "most", "own", "songs"]),
    ("his", &["best", "last", "most", "own", "songs"]),
    ("how", &["is", "this"]),
    ("if", &["there", "these", "this"]),
    ("is", &["best", "how", "its", "most", "now", "of", "seen"]),
    ("its", &["best", "most", "own"]),
    ("list", &["of"]),
    ("lots", &["of"]),
    ("most", &["of"]),
    ("must", &["also", "be", "have", "not"]),
    ("queen", &["of"]),
    ("seen", &["as"]),
    ("sets", &["of"]),
    ("songs", &["of"]),
    ("sons", &["of"]),
    ("tens", &["of"]),
    (
        "there",
        &["are", "has", "have", "is", "was", "were", "will"],
    ),
    ("these", &["are", "have", "songs", "towns", "were"]),
    ("this", &["is", "list", "was"]),
    ("towns", &["of"]),
    (
        "was",
        &["born", "here", "its", "lost", "now", "seen", "there"],
    ),
];

/// Có một trong các từ này là đang viết cả câu Anh, không phải chỉ mượn một cụm như "work from home".
const WHOLE: &[&str] = &[
    "he", "her", "his", "how", "if", "it", "its", "our", "she", "that", "the", "their", "there",
    "these", "they", "this", "those", "we", "what", "when", "where", "which", "who", "why", "you",
    "your",
];

/// Mở đầu câu bằng các từ này sau một câu tiếng Anh thì vẫn chưa biết gì thêm: "He was", "In his".
const OPENERS: &[&str] = &["a", "he", "in", "my", "on"];

/// Hai từ mở đầu câu chỉ có thể là tiếng Anh, dù từ đầu đã lỡ hiện chữ Việt ("Thí í" là "This is").
const PAIRS: &[(&str, &[&str])] = &[
    ("as", &["if", "is", "of"]),
    ("has", &["been", "its"]),
    ("here", &["is", "was"]),
    ("how", &["has", "is", "was"]),
    ("if", &["there", "these", "this"]),
    ("is", &["there", "these", "this"]),
    ("now", &["is"]),
    ("see", &["how", "if", "this"]),
    ("there", &["has", "is", "must", "was"]),
    ("this", &["has", "is", "must", "was"]),
    ("was", &["there", "this"]),
];

/// Đứng ngay sau một trong các từ kia thì là tiếng Anh. Từ đứng trước mà đi được với chữ Việt cùng phím
/// thì không ghi: "xin vía", "phim sẽ", "áo vét", "file gì" đều là tiếng Việt.
const AFTER: &[(&str, &[&str])] = &[
    (
        "air",
        &[
            "bamboo", "galaxy", "ipad", "iphone", "korean", "macbook", "vietnam",
        ],
    ),
    (
        "as",
        &["far", "known", "same", "soon", "such", "used", "well"],
    ),
    (
        "bar",
        &[
            "menu", "mini", "nav", "pool", "progress", "quán", "quầy", "rooftop", "scroll",
            "search", "side", "sky", "snack", "status", "tab", "task", "title", "tool", "wine",
            "đi",
        ],
    ),
    (
        "box",
        &[
            "android", "black", "blind", "chat", "combo", "comment", "full", "gift", "hộp",
            "inbox", "input", "juke", "light", "lên", "lunch", "message", "music", "mystery", "mở",
            "new", "nguyên", "sand", "search", "text", "tool", "trong", "tv", "vào", "đập",
        ],
    ),
    (
        "bus",
        &[
            "airport", "bến", "data", "mini", "school", "system", "trạm", "tuyến", "vé", "xe",
        ],
    ),
    (
        "car",
        &["race", "racing", "smart", "sport", "sports", "super"],
    ),
    ("cast", &["broad", "chrome", "pod", "screen", "voice"]),
    ("cost", &["average", "low", "shipping", "total"]),
    ("docs", &["google"]),
    (
        "gas",
        &[
            "bình", "bơm", "bếp", "hơi", "hết", "khí", "lò", "lửa", "mùi", "nạp", "rò", "thay",
            "van", "xì", "xả", "đổ", "đổi", "ống",
        ],
    ),
    ("host", &["local", "server", "web"]),
    ("lens", &["contact", "google", "macro", "zoom"]),
    (
        "list",
        &[
            "black", "bucket", "check", "do", "friend", "hit", "mailing", "play", "price", "short",
            "task", "todo", "top", "track", "white", "wish",
        ],
    ),
    ("lofi", &["beat", "bản", "chill", "music", "nhạc", "remix"]),
    (
        "max",
        &[
            "d", "damage", "dame", "ds", "hp", "level", "lv", "ping", "pro", "speed", "ultra",
        ],
    ),
    ("mars", &["bruno", "sao"]),
    ("moon", &["blue", "full", "honey", "new", "sailor"]),
    ("most", &["in", "like", "than", "unlike"]),
    ("now", &["buy", "right", "shopee"]),
    (
        "off",
        &[
            "cut", "day", "drop", "face", "hands", "kick", "lay", "log", "one", "pay", "play",
            "sale", "set", "show", "shut", "sign", "spin", "switch", "take", "tee", "trade",
            "turn",
        ],
    ),
    (
        "queen",
        &["beauty", "dancing", "drag", "ice", "prom", "snow"],
    ),
    (
        "room",
        &[
            "bath", "bed", "chat", "check", "class", "escape", "group", "living", "meeting", "mở",
            "phòng", "private", "rời", "show", "trong", "tạo", "vào", "waiting", "zoom",
        ],
    ),
    (
        "row",
        &["data", "delete", "each", "first", "insert", "next", "per"],
    ),
    (
        "of",
        &[
            "because", "ceo", "end", "gang", "instead", "kind", "king", "kings", "member", "one",
            "out", "part", "ring", "side", "son", "ton",
        ],
    ),
    ("rust", &["cargo", "learn", "learning", "ngữ", "using"]),
    ("tax", &["after", "before", "duty"]),
    ("teen", &["hot", "style", "xì"]),
    ("us", &["about", "contact", "follow", "join"]),
    ("was", &["he"]),
    ("var", &["check", "const", "let", "nghệ", "phòng", "tổ"]),
    (
        "visa",
        &[
            "apply", "card", "credit", "cấp", "debit", "hạn", "loại", "miễn", "rớt", "schengen",
            "sơ", "thẻ", "trượt", "vấn", "đậu", "đỗ",
        ],
    ),
    ("vans", &["giày"]),
    ("won", &["he"]),
];

/// Từ đứng ngay sau là một trong các từ kia thì quay lại sửa từ này ("bét seller" → best seller).
const BEFORE: &[(&str, &[&str])] = &[
    ("aff", &["championship", "cup"]),
    (
        "air",
        &[
            "asia",
            "blade",
            "canada",
            "conditioner",
            "force",
            "france",
            "fryer",
            "india",
            "pods",
        ],
    ),
    ("bar", &["chart", "stool"]),
    (
        "best",
        &[
            "answer",
            "buy",
            "choice",
            "deal",
            "friend",
            "friends",
            "of",
            "practice",
            "practices",
            "price",
            "regards",
            "seller",
            "sellers",
            "selling",
            "wishes",
        ],
    ),
    ("box", &["chat", "office"]),
    ("caps", &["lock"]),
    ("car", &["play", "seat", "wash"]),
    ("dow", &["jones"]),
    ("las", &["vegas"]),
    (
        "last",
        &[
            "chance", "minute", "month", "name", "night", "seen", "week", "year",
        ],
    ),
    ("list", &["view"]),
    ("los", &["angeles"]),
    (
        "low",
        &[
            "battery", "budget", "carb", "cost", "fat", "level", "poly", "tech",
        ],
    ),
    (
        "max",
        &[
            "height", "length", "level", "ping", "speed", "volume", "width",
        ],
    ),
    ("mix", &["match"]),
    ("rest", &["api"]),
    ("room", &["mate", "number", "service", "tour"]),
    (
        "rust",
        &[
            "analyzer",
            "belt",
            "compiler",
            "crate",
            "crates",
            "edition",
            "foundation",
            "lang",
            "language",
            "programmer",
            "programmers",
            "programming",
            "toolchain",
        ],
    ),
    ("sex", &["appeal", "education", "toy", "toys"]),
    ("six", &["pack", "sigma"]),
    ("tax", &["free", "refund"]),
    (
        "turn",
        &["around", "down", "into", "off", "on", "out", "over", "up"],
    ),
    ("visa", &["card", "credit", "debit", "mastercard"]),
];

/// "Test" hầu như luôn là tiếng Anh, trừ khi đứng sau các từ này: "bánh tét", "đòn bánh tét", "bị tét".
const TET: &[&str] = &[
    "bánh", "bị", "cặp", "cắt", "gói", "khoanh", "lát", "mua", "nấu", "roi", "rách", "toác", "vỡ",
    "đánh", "đòn", "ăn",
];

/// Chữ viết tắt mà bỏ dấu thì ra chữ Việt ("ÓT", "VẢ", "ÌM"). Chỉ nhận khi từ ngay trước không viết hoa
/// cả: giữa một câu viết hoa thì đó là chữ Việt. Không ghi chữ hay được viết hoa để nhấn mạnh ("CÓ",
/// "CẢ", "GÌ", "MÃ", "CÁ", "Á"), kể cả khi trùng với chữ viết tắt.
const CAPITALS: &[&str] = &[
    "ar", "arm", "asap", "asf", "box", "caf", "cis", "dos", "ems", "eof", "eos", "er", "esc",
    "est", "exo", "gas", "gis", "his", "hose", "ics", "if", "ir", "irs", "is", "mes", "mips",
    "mis", "misa", "nas", "nes", "nw", "nwa", "or", "os", "osi", "ost", "raf", "rar", "sars",
    "sas", "sos", "tiff", "ups", "uri", "us", "usaf", "ux", "var", "visa", "xor",
];

/// Trong các chữ viết tắt trên, những chữ ở đầu dòng cũng nhận ra được, khi từ ngay sau viết thường: "VAR từ chối
/// bàn thắng", "NAS là gì". Chữ Việt cùng phím ("VẢ", "NÁ") không ai viết hoa cả rồi viết tiếp chữ thường.
const OPENING_CAPITALS: &[&str] = &[
    "ar", "arm", "asap", "asf", "ems", "eof", "eos", "esc", "exo", "gas", "gis", "ics", "if",
    "irs", "mips", "nas", "or", "os", "osi", "ost", "rar", "sars", "sos", "tiff", "uri", "usaf",
    "var", "xor",
];

/// Tên riêng mà chữ Việt cùng phím ("Mảy", "Ló", "Rút") không ai viết hoa giữa câu. Chỉ nhận khi viết hoa
/// đúng chữ đầu và từ ngay trước viết thường cả: đầu câu, tiêu đề ("Phiếu Rút Tiền") thì là chữ Việt.
///
/// Trước khi thêm: đếm trong văn bản thật xem chữ Việt đó có từng viết hoa ở chỗ như vậy không ("Mã",
/// "Hán", "Môn", "Lá" thì có).
const NAMES: &[&str] = &[
    "bari", "bern", "best", "boer", "chaos", "cosmo", "cox", "dawn", "docs", "dow", "gary", "gus",
    "haas", "horn", "horst", "isar", "kern", "kira", "laos", "laura", "lens", "los", "luis", "lux",
    "maas", "meuse", "moor", "nero", "queen", "queens", "rama", "rust", "saar", "samar", "sufi",
    "thorn", "vest", "visa", "vos", "worms",
];

/// Tên riêng mà chữ Việt cùng phím ("Mảy", "Lía", "Mấn") không ai viết hoa, kể cả ở đầu câu. "Esc" là tên phím.
const SURE_NAMES: &[&str] = &["esc", "lisa", "mary", "masan", "photos"];

/// Chữ viết hoa cả mà chỉ đứng sau các từ này mới là viết tắt.
const CAPITALS_AFTER: &[(&str, &[&str])] = &[
    ("aa", &["cỡ", "pin", "size"]),
    ("aaa", &["cỡ", "game", "hạng", "pin", "size"]),
    ("aff", &["cúp", "giải"]),
    ("gif", &["dạng", "file", "hình", "tệp", "đuôi", "ảnh"]),
];

fn opens_as_code(keys: &[char]) -> bool {
    keys.iter().all(char::is_ascii_uppercase) && is_in(OPENING_CAPITALS, keys)
}

/// Từ mở đầu câu đã lỡ hiện chữ Việt thì từ ngay sau phải thế nào mới chắc đó là câu Anh.
struct First {
    /// Phím của từ đầu câu.
    keys: &'static str,
    /// Bất kỳ từ nối nào cũng đủ ("If you", "See the").
    links: bool,
    /// Bất kỳ từ nào chắc chắn không phải tiếng Việt cũng đủ ("This option").
    foreign: bool,
    /// Còn lại chỉ các từ này.
    words: &'static [&'static str],
}

const fn first(
    keys: &'static str,
    links: bool,
    foreign: bool,
    words: &'static [&'static str],
) -> First {
    First {
        keys,
        links,
        foreign,
        words,
    }
}

/// Chữ Việt càng hay mở đầu câu ("Á", "Ò", "Thế", "Đi") thì từ sau càng phải chọn kỹ.
const FIRSTS: &[First] = &[
    first(
        "as",
        false,
        false,
        &["an", "for", "if", "of", "soon", "such", "the", "with"],
    ),
    first(
        "did",
        false,
        false,
        &["he", "it", "she", "the", "they", "we", "you"],
    ),
    first("has", true, false, &[]),
    first(
        "here",
        false,
        false,
        &["are", "is", "it", "the", "was", "we", "you"],
    ),
    first(
        "how",
        false,
        false,
        &[
            "are", "can", "come", "could", "did", "do", "does", "has", "is", "long", "many",
            "much", "often", "should", "the", "to", "was", "will", "would",
        ],
    ),
    first("if", true, true, &["a", "he", "i", "no", "so"]),
    first("is", true, false, &[]),
    first(
        "its",
        false,
        false,
        &[
            "aim",
            "area",
            "capital",
            "current",
            "goal",
            "headquarters",
            "meaning",
            "name",
            "natural",
            "official",
            "origin",
            "original",
            "population",
            "purpose",
        ],
    ),
    first("list", true, false, &[]),
    first("most", true, true, &[]),
    // "Mút blender", "Nơ handmade": người bán hàng hay gõ, nên không nhận từ Anh bất kỳ.
    first("must", true, false, &["be", "have", "not"]),
    first(
        "now",
        true,
        false,
        &["all", "everything", "i", "just", "let"],
    ),
    first("of", false, false, &["course", "these", "those"]),
    first("or", true, false, &[]),
    first("see", true, true, &[]),
    first("test", true, false, &[]),
    first(
        "there",
        false,
        false,
        &[
            "are", "aren", "can", "could", "has", "have", "is", "isn", "may", "might", "must",
            "should", "was", "were", "will", "would",
        ],
    ),
    first(
        "these",
        false,
        false,
        &[
            "are", "can", "could", "do", "have", "may", "might", "must", "should", "three", "two",
            "were", "will", "would",
        ],
    ),
    first(
        "this",
        true,
        true,
        &[
            "a", "an", "can", "day", "in", "man", "may", "no", "on", "run", "say", "to",
        ],
    ),
    first("thus", false, false, &["it", "the", "they", "we", "you"]),
    first("too", false, false, &["many", "much"]),
    first("turn", true, false, &["on"]),
];

impl First {
    fn is_before(&self, keys: &[char], link: bool, foreign: bool) -> bool {
        // Tên riêng ("Facebook", "The Coffee House") không nói lên ngôn ngữ của câu.
        let lower = keys == ['I'] || !keys.iter().any(char::is_ascii_uppercase);
        // "Thế options": thêm "s" số nhiều thì mới chắc.
        let plural = self.keys == "these" && foreign && keys.len() > 4 && keys.ends_with(&['s']);
        lower
            && (self.links && link || self.foreign && foreign || plural || is_in(self.words, keys))
    }
}

/// Từ ngay trước từ vừa gõ xong hoá ra là tiếng Anh: chữ đang hiện, và phím gốc để thay vào. Có khi là hai,
/// ba từ liền nhau ("hí bét", rồi "known" → his best known).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Earlier {
    pub shown: String,
    pub keys: String,
    /// Ký tự duy nhất giữa hai từ: dấu cách hoặc dấu nháy ("There's").
    pub gap: char,
}

impl Earlier {
    /// Chữ thay cho đoạn cuối của `before` (chữ đứng trước từ vừa xong), kể cả ký tự ngăn giữa hai từ.
    /// Ứng dụng có thể đã viết hoa chữ đầu, đổi dấu cách hay dấu nháy. `None`: từ ở đó không phải từ này.
    pub fn replaces(&self, before: &str) -> Option<String> {
        let gap = before.chars().next_back()?;
        let same_gap = match self.gap {
            ' ' => matches!(gap, ' ' | NO_BREAK_SPACE),
            _ => matches!(gap, '\'' | '’'),
        };
        let rest = &before[..before.len() - gap.len_utf8()];
        let at = rest
            .char_indices()
            .rev()
            .nth(self.shown.chars().count() - 1)?
            .0;
        let word = &rest[at..];
        let whole = !rest[..at].ends_with(char::is_alphanumeric);
        let same = word.replace(NO_BREAK_SPACE, " ").to_lowercase() == self.shown.to_lowercase();
        if !same_gap || !whole || !same {
            return None;
        }
        let mut keys: String = self.keys.clone();
        if word.starts_with(char::is_uppercase) {
            let mut letters = keys.chars();
            keys = letters
                .next()
                .map(|c| c.to_uppercase().chain(letters).collect())
                .unwrap_or_default();
        }
        keys.push(gap);
        Some(keys)
    }
}

/// Từ hiện chữ Việt mà có thể là tiếng Anh, chờ từ tiếp theo.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Doubt {
    keys: Vec<char>,
    shown: String,
    gap: Option<char>,
    /// Từ trong [`BRIDGES`] đứng ngay sau, chưa nói lên điều gì.
    bridge: Option<String>,
    /// Những gì đã biết lúc chưa có từ này.
    known: Box<Sentence>,
    /// Từ này đang để nguyên phím mà chưa chắc: chữ Việt của nó, để trả lại khi từ sau là tiếng Việt.
    vietnamese: Option<String>,
}

impl Doubt {
    /// Từ đứng sau từ đang ngờ, gõ bằng các phím này, nên hiểu là tiếng Anh.
    fn goes_with(&self, keys: &[char]) -> bool {
        // "Cụ thể í", "thế í": "í" là tiếng đệm quen miệng.
        let filler = is_in(&["is"], keys) && self.known.vietnamese;
        !filler && self.is_couple(keys)
    }

    /// Từ đang ngờ và từ gõ bằng các phím này là một cặp trong [`COUPLES`].
    fn is_couple(&self, keys: &[char]) -> bool {
        self.gap == Some(' ')
            && COUPLES
                .iter()
                .any(|(word, next)| is_in(&[word], &self.keys) && is_in(next, keys))
    }

    /// Số từ đang ngờ liền nhau, kể cả từ này.
    fn depth(&self) -> usize {
        1 + self.known.doubt.as_ref().map_or(0, Self::depth)
    }

    /// Từ đang ngờ là tiếng Anh vì đứng ngay trước từ này.
    fn is_english_before(&self, keys: &[char], options: &Options) -> bool {
        let known = &*self.known;
        let capital = keys.iter().any(char::is_ascii_uppercase);
        if !known.vietnamese {
            // "Wakulla County is unusual", "Its capital", "Three songs written".
            let strong = is_strongly_english(keys, options) || !capital && is_in(CLEAR, keys);
            let clear = is_in(BEFORE_CLEAR, &self.keys);
            let enough = !is_in(WEAK, &self.keys) || known.plain > 0;
            if words::looks_vietnamese(&self.keys) && strong
                || clear && enough && is_plainly_english(keys, options)
            {
                return true;
            }
            if self.bridge.is_some() {
                return false;
            }
            if clear && enough && known.foreign > 0 && is_in(&["at", "on", "one"], keys)
                || is_in(BEFORE_FOREIGN, &self.keys)
                    && known.foreign > 0
                    && is_foreign(keys, options)
            {
                return true;
            }
        } else if self.bridge.is_some() {
            return false;
        }
        let foreign = is_foreign(keys, options);
        if is_in(BEFORE_CLEAR, &self.keys)
            && known.sounds_english()
            && (foreign && (!capital || known.score >= STARTED)
                || !capital && (is_in(LINKS, keys) || is_in(&["a", "an"], keys)))
        {
            return true;
        }
        // "The Coffee House" là tên riêng, không nói lên ngôn ngữ của câu.
        if capital {
            return false;
        }
        // "Soho is a", "Soho (London) is a": trước đó chỉ toàn chữ nước ngoài, vì "cái app í a" thì người
        // Việt có gõ.
        let abroad = known.foreign > 0 && !known.vietnamese;
        let article = is_in(&["a", "an"], keys) && (is_in(&["has", "was"], &self.keys) || abroad);
        is_in(BEFORE_CLEAR, &self.keys) && (is_in(CLEAR, keys) || article)
            || is_in(BEFORE_FOREIGN, &self.keys) && foreign
    }
}

/// Từ Anh hay đứng một mình trong câu chat tiếng Việt: "ò", "ì" theo sau vẫn là tiếng Việt.
const CHAT: &[&str] = &[
    "bye", "cute", "haha", "hehe", "hello", "hihi", "huhu", "oke", "okay", "okie", "wow", "yeah",
    "yep", "yes",
];

/// Đuôi sau dấu nháy: don't, we're, I've, they'll, I'm, he'd.
const CONTRACTIONS: &[&str] = &["d", "ll", "m", "re", "t", "ve"];

const NO_BREAK_SPACE: char = '\u{a0}';

/// Vế câu ngay trước là tiếng Anh, vế này thì chưa biết.
const HINT: u8 = 1;
/// Đang trong câu Anh: vế này đã có ít nhất một từ nối.
const STARTED: u8 = 2;
/// Câu Anh đã đủ dài để tin cả với chữ Việt hay dùng.
const SURE: u8 = 6;

/// Nhiều nhất bấy nhiêu từ đang ngờ liền nhau.
const MAX_DOUBTS: usize = 3;

/// Từ vừa gõ xong, để hiểu từ tiếp theo.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
enum Last {
    #[default]
    Other,
    /// Từ nối tiếng Anh, liền ngay trước.
    Link,
    /// Từ khác chắc chắn không phải tiếng Việt ("issue", "number").
    Foreign,
    /// Mở đầu câu, hiện chữ Việt, nhưng phím gõ cũng là từ này trong [`PAIRS`].
    Maybe(&'static str),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Sentence {
    /// Mức chắc chắn là câu tiếng Anh; 0 là chưa biết hoặc tiếng Việt.
    score: u8,
    last: Last,
    /// Chưa có từ nào từ đầu câu.
    start: bool,
    /// Chưa có từ nào từ đầu vế câu.
    clause: bool,
    /// Từ đầu câu đã có chữ Việt, có dấu hay không.
    vietnamese: bool,
    /// Số từ chắc chắn không phải tiếng Việt, từ đầu câu.
    foreign: u8,
    /// Trong đó có bao nhiêu từ mà người Việt không chen vào câu Việt.
    plain: u8,
    /// Từ ngay trước là một từ như vậy.
    after_plain: bool,
    /// Vế câu này đã có từ nối tiếng Anh.
    linked: bool,
    /// Vế câu này đã có một từ trong [`WHOLE`].
    whole: bool,
    /// Trước đây là một câu, một vế tiếng Anh dài: câu này nhiều khả năng cũng vậy.
    carried: bool,
    /// Ngay trước là chữ số: "1960s", "5km", "3rd" không nói lên điều gì.
    after_digit: bool,
    /// Ngay trước từ đang gõ là dấu nháy dính liền một từ ("don't").
    quote: bool,
    /// Vừa hết một từ, chưa có ký tự nào khác.
    after_word: bool,
    /// Từ ngay trước, viết thường; rỗng nếu giữa hai từ có gì khác dấu cách và gạch nối.
    before: String,
    /// Từ ngay trước trên cùng dòng (không kể chữ viết tắt) có chữ thường: không phải cả câu viết hoa.
    lowercase: bool,
    /// Từ ngay trước viết thường cả.
    small: bool,
    /// Chữ cái viết tắt đứng một mình trước dấu chấm dính liền từ đang gõ: "N." trong "N.W.A".
    initial: Option<char>,
    /// Phím của từ vừa bị người dùng xoá đi.
    deleted: Vec<char>,
    doubt: Option<Doubt>,
}

impl Default for Sentence {
    fn default() -> Self {
        Self {
            score: 0,
            last: Last::Other,
            start: true,
            clause: true,
            vietnamese: false,
            foreign: 0,
            plain: 0,
            after_plain: false,
            linked: false,
            whole: false,
            carried: false,
            after_digit: false,
            quote: false,
            after_word: false,
            before: String::new(),
            lowercase: false,
            small: false,
            initial: None,
            deleted: Vec::new(),
            doubt: None,
        }
    }
}

impl Sentence {
    /// Từ gõ bằng các phím này ra chữ `shown`, nhưng trong câu đang gõ thì là tiếng Anh.
    /// `next`: ký tự của phím kết thúc từ, nếu có. `is_final`: đoán hớ thì không quay lại sửa được.
    pub(crate) fn wants_raw(
        &self,
        keys: &[char],
        shown: &str,
        next: Option<char>,
        is_final: bool,
    ) -> bool {
        if self.quote || self.is_typed_again(keys) {
            return false;
        }
        let bold = !is_final || self.whole;
        if bold && self.is_surely_english() {
            // "Garroway", "Liffey" mất một chữ vì gõ đúp là huỷ dấu; còn "carr" thì đúng là để được "car".
            let undone: Vec<char> = shown.chars().collect();
            if words::looks_vietnamese(keys)
                || shown.is_ascii() && undone.len() > 2 && !can_be_undone_to(&undone)
            {
                return true;
            }
        }
        // "File not found á, sao giờ": câu Anh thì sau "as", "is" ít khi có dấu câu.
        let pause = next.is_some_and(|c| c.is_control() || matches!(c, ',' | '.' | '!' | '?'));
        if bold && self.after_plain && !self.vietnamese && !pause && is_in(BEFORE_CLEAR, keys) {
            return true;
        }
        if self.is_known(keys) {
            return true;
        }
        // "Work from home í, chán lắm"; còn "where the file is." là câu Anh.
        if pause && self.last == Last::Foreign && !self.whole && is_in(&["as", "is"], keys) {
            return false;
        }
        match self.last {
            Last::Maybe(first) => PAIRS
                .iter()
                .any(|(w, next)| *w == first && is_in(next, keys)),
            Last::Foreign if is_in(&["of"], keys) => true,
            _ if is_in(SMALL, keys) => self.score >= STARTED || self.score == HINT && self.clause,
            _ if is_in(RARE, keys) => self.score >= STARTED,
            _ => {
                let started = self.score >= STARTED;
                let link = started && self.last == Last::Link;
                let sure = self.score >= SURE || started && !self.vietnamese && self.foreign > 2;
                is_in(COMMON, keys) && (link || sure)
            }
        }
    }

    /// Câu tới đây giống tiếng Anh, đủ để tin từ đứng sau một chữ đang ngờ. Một, hai từ nước ngoài thì
    /// chưa: "Shop í sale kìa", "Google Drive í full rồi".
    fn sounds_english(&self) -> bool {
        self.score >= STARTED
            || !self.vietnamese && (self.foreign > 2 || self.score == HINT && self.foreign > 0)
    }

    /// Cả câu tới đây là tiếng Anh, không có chữ Việt nào.
    fn is_surely_english(&self) -> bool {
        !self.vietnamese
            && (self.carried || self.score >= SURE || self.score >= STARTED && self.foreign > 2)
    }

    /// Từ ngay trước đủ để biết từ này là tiếng Anh.
    fn is_known(&self, keys: &[char]) -> bool {
        self.is_expected(keys) || self.doubt.as_ref().is_some_and(|d| d.goes_with(keys))
    }

    /// Nếu để nguyên phím từ này thì chỉ là đoán theo cả câu, đoán hớ thì phải quay lại trả chữ Việt.
    fn is_guess(&self, keys: &[char]) -> bool {
        !self.linked
            && words::looks_vietnamese(keys)
            // "Shop of tớ": "of" là cách viết đùa của chữ "của".
            && !is_in(&["of"], keys)
            && !self.is_known(keys)
            && !self.is_initial(keys, None)
    }

    /// Từ đứng ngay trước, viết thường; trống nếu giữa hai từ có dấu câu.
    pub(crate) fn word_before(&self) -> &str {
        &self.before
    }

    /// Người dùng vừa xoá đúng từ này đi: gõ lại nghĩa là muốn chữ Việt.
    pub(crate) fn is_typed_again(&self, keys: &[char]) -> bool {
        self.deleted == keys
    }

    /// Chữ W viết tắt trong tên người, đơn vị: "George W. Bush", "W.T.Wang", "C.Y.Wu", "P (W)". Còn "T.Ư" là
    /// Trung ương, "chữ Ư." là đang nói về chữ cái.
    pub(crate) fn is_initial(&self, keys: &[char], next: Option<char>) -> bool {
        let ['W', rest @ ..] = keys else { return false };
        if self.is_typed_again(keys) || self.initial == Some('t') {
            return false;
        }
        let letter = matches!(self.before.as_str(), "chữ" | "vần" | "âm" | "tự");
        let named = self.last == Last::Foreign && !self.before.is_empty();
        self.initial.is_some()
            || rest.is_empty()
                && !letter
                && (named || matches!(next, Some('.' | ')' | '/' | '&' | '-' | '0'..='9')))
    }

    /// Từ đứng trước cho biết đây là tiếng Anh, dù cả câu là tiếng Việt.
    fn is_expected(&self, keys: &[char]) -> bool {
        let before = self.before.as_str();
        let follows = |list: &[(&str, &[&str])]| {
            list.iter()
                .any(|(word, first)| is_in(&[word], keys) && first.contains(&before))
        };
        let capitals = keys.len() > 1 && keys.iter().all(char::is_ascii_uppercase);
        let name = keys.split_first().is_some_and(|(first, rest)| {
            first.is_ascii_uppercase() && rest.iter().all(char::is_ascii_lowercase)
        });
        follows(AFTER)
            || name && is_in(SURE_NAMES, keys)
            || name && self.small && !before.is_empty() && is_in(NAMES, keys)
            || is_in(&["test"], keys) && !TET.contains(&before)
            // "Bank off America": gõ đúp để được "of", như trước giờ.
            || is_in(&["off"], keys) && self.last != Last::Foreign
            || capitals
                && (self.lowercase && is_in(CAPITALS, keys)
                    || follows(CAPITALS_AFTER)
                    || is_roman_nine(keys) && before != "ầm")
    }

    /// Gõ xong một từ: `keys` là các phím, `text` là chữ đã chốt. Trả về từ ngay trước nếu giờ mới
    /// biết nó là tiếng Anh.
    pub(crate) fn finish(
        &mut self,
        keys: &[char],
        text: &str,
        options: &Options,
    ) -> Option<Earlier> {
        let mut earlier = self.settle(keys, text, options);
        if let Some((found, doubt)) = earlier
            .as_mut()
            .and_then(|found| Some((found, self.doubt.take()?)))
        {
            // Hiểu lại từ chỗ đó như thể từ ấy đã hiện đúng; có khi nhờ vậy mà biết cả từ trước nó.
            *self = *doubt.known;
            self.quote = false;
            if let Some(first) = self.finish(&doubt.keys, &found.keys, options) {
                found.shown = format!("{}{}{}", first.shown, first.gap, found.shown);
                found.keys = format!("{}{}{}", first.keys, first.gap, found.keys);
            }
            if let Some(bridge) = &doubt.bridge {
                self.separate(' ');
                self.finish(&bridge.chars().collect::<Vec<_>>(), bridge, options);
                found.shown = format!("{} {bridge}", found.shown);
                found.keys = format!("{} {bridge}", found.keys);
            }
            self.separate(found.gap);
        }
        let raw = text.chars().eq(keys.iter().copied());
        if raw && earlier.is_none() && is_in(BRIDGES, keys) {
            let bridged = self
                .doubt
                .take()
                .filter(|d| d.gap == Some(' ') && d.bridge.is_none() && d.vietnamese.is_none());
            if let Some(doubt) = bridged {
                self.learn(keys, text, options);
                self.doubt = Some(Doubt {
                    gap: None,
                    bridge: Some(text.to_owned()),
                    ..doubt
                });
                return None;
            }
        }
        let doubtful = !raw
            && (self.start
                && (FIRSTS.iter().any(|f| is_in(&[f.keys], keys)) || opens_as_code(keys))
                || is_doubtful(keys));
        let vietnamese = (raw && self.is_guess(keys))
            .then(|| compose::transform(keys, options))
            .filter(|word| word != text && self.wants_raw(keys, word, None, false));
        let mut known = (doubtful || vietnamese.is_some()).then(|| Box::new(self.clone()));
        self.doubt = None;
        self.learn(keys, text, options);
        // Chỉ nhớ vài từ đang ngờ liền nhau.
        if let Some(known) = known.as_mut().filter(|k| {
            let depth = k.doubt.as_ref().map_or(0, Doubt::depth);
            depth >= MAX_DOUBTS
        }) {
            known.doubt = None;
        }
        self.doubt = known.map(|known| Doubt {
            keys: keys.to_vec(),
            shown: text.to_owned(),
            gap: None,
            bridge: None,
            known,
            vietnamese,
        });
        earlier
    }

    fn settle(&self, keys: &[char], text: &str, options: &Options) -> Option<Earlier> {
        let doubt = self.doubt.as_ref()?;
        let gap = doubt.gap?;
        if let Some(vietnamese) = &doubt.vietnamese {
            return (gap == ' ' && is_surely_vietnamese(keys, text, options)).then(|| Earlier {
                shown: doubt.shown.clone(),
                keys: vietnamese.clone(),
                gap,
            });
        }
        if doubt.bridge.is_some() {
            return (gap == ' ' && text.is_ascii() && doubt.is_english_before(keys, options)).then(
                || Earlier {
                    shown: doubt.shown.clone(),
                    keys: doubt.keys.iter().collect(),
                    gap,
                },
            );
        }
        let first = FIRSTS
            .iter()
            .find(|f| doubt.known.start && is_in(&[f.keys], &doubt.keys));
        // "VAR từ chối": giờ mới thấy cả dòng không viết hoa.
        let code = doubt.known.start
            && gap == ' '
            && opens_as_code(&doubt.keys)
            && keys.iter().all(char::is_ascii_lowercase);
        let sure = if self.quote {
            // Tiếng Việt không có dấu nháy giữa chữ.
            first.is_some() && (is_in(CONTRACTIONS, keys) || is_in(&["s"], keys))
        } else {
            let pair =
                |(word, next): &(&str, &[&str])| is_in(&[word], &doubt.keys) && is_in(next, keys);
            text.is_ascii()
                && (BEFORE.iter().any(pair)
                    || doubt.is_couple(keys)
                    || gap == ' ' && doubt.is_english_before(keys, options)
                    || first.is_some_and(|f| {
                        f.is_before(keys, is_in(LINKS, keys), is_foreign(keys, options))
                    }))
        };
        (sure || code).then(|| Earlier {
            shown: doubt.shown.clone(),
            keys: doubt.keys.iter().collect(),
            gap,
        })
    }

    fn learn(&mut self, keys: &[char], text: &str, options: &Options) {
        if std::mem::take(&mut self.after_digit) && keys.len() < 3 {
            self.before = text.to_lowercase();
            self.after_word = true;
            return;
        }
        let was_start = std::mem::replace(&mut self.start, false);
        self.clause &= is_in(OPENERS, keys);
        self.after_word = true;
        let follows_he = matches!(self.before.as_str(), "he" | "my");
        self.before = text.to_lowercase();
        self.small = text.chars().all(char::is_lowercase);
        // "WWF (US)": hai chữ viết tắt liền nhau không có nghĩa là cả câu viết hoa.
        let abbreviation = text.is_ascii() && !compose::is_plain_syllable(keys, options);
        self.lowercase = text.chars().any(char::is_lowercase) || self.lowercase && abbreviation;
        self.after_plain = false;
        let after_quote = std::mem::replace(&mut self.quote, false);
        if after_quote && is_in(&["s"], keys) {
            // "it's", "McDonald's": như chính từ đứng trước.
            return;
        }
        if !text.is_ascii() {
            // Ứng dụng chỉ cho xem lại chữ "Thí", không còn biết phím gốc: dạng gõ khác của nó hiếm.
            let this = text.to_lowercase() == "thí";
            let maybe = PAIRS
                .iter()
                .find(|(w, _)| was_start && (is_in(&[w], keys) || this && *w == "this"));
            self.score = 0;
            self.vietnamese = true;
            self.whole = false;
            self.carried = false;
            self.last = maybe.map_or(Last::Other, |(w, _)| Last::Maybe(w));
            return;
        }
        let link = after_quote && is_in(CONTRACTIONS, keys) || is_in(LINKS, keys) || keys == ['I'];
        // "IT", "AND" viết hoa cả, hay "The Face Shop" giữa câu Việt, là tên riêng.
        let capital = keys.first().is_some_and(char::is_ascii_uppercase);
        let shouting = keys.len() > 1 && keys.iter().all(char::is_ascii_uppercase);
        if link && !shouting && (self.score > 0 || !capital || was_start) {
            self.score = self.score.saturating_add(2);
            self.last = Last::Link;
            self.whole |= is_in(WHOLE, keys);
            // "Of" đứng một mình thì người trẻ hay viết thay chữ "của": "shop of tớ".
            self.linked |= !words::looks_vietnamese(keys);
            return;
        }
        let abroad = !self.vietnamese && self.foreign > 0;
        // "The San Diego Zoo", "Edward VI of": tên riêng, chữ viết tắt giữa câu Anh.
        let name = if shouting {
            self.lowercase && abroad
        } else {
            capital && !was_start && (self.score >= STARTED || abroad)
        } && !is_in(NEUTRAL, keys);
        let neutral =
            name || is_in(NEUTRAL, keys) || self.last == Last::Foreign && is_in(PARTICLES, keys);
        let plain = !neutral && compose::is_plain_syllable(keys, options);
        if plain {
            self.score = 0;
            self.vietnamese = true;
            self.carried = false;
        }
        let foreign = is_foreign(keys, options);
        self.foreign = self.foreign.saturating_add(u8::from(foreign));
        self.after_plain = is_plainly_english(keys, options);
        self.plain = self.plain.saturating_add(u8::from(self.after_plain));
        if self.score >= STARTED {
            self.score = self.score.saturating_add(1);
        } else if foreign
            && (self.score == HINT && (follows_he || self.last == Last::Foreign)
                || self.last == Last::Maybe("this"))
        {
            // "… in 1980. Rawlings began", "He worked": câu trước là tiếng Anh, câu này cũng vậy. Một danh
            // từ ("App") thì người Việt vẫn hay chen.
            // "Thí option": "thí" chỉ đi với chữ Việt ("thí dụ", "thí sinh").
            self.score = STARTED;
        } else if self.plain > 1 && !self.vietnamese {
            self.score = STARTED;
        }
        self.last = if neutral && !name && self.score >= STARTED {
            Last::Link
        } else if foreign || name {
            Last::Foreign
        } else {
            Last::Other
        };
    }

    /// Đọc cả đoạn chữ đứng trước con trỏ (xem [`Engine::read_before`](crate::Engine::read_before)).
    pub(crate) fn read(&mut self, text: &str, cut: bool, keys: Option<&str>, options: &Options) {
        let mut rest = text;
        if cut {
            rest = rest.trim_start_matches(char::is_alphabetic);
            self.start = false;
            self.clause = false;
        }
        while let Some(c) = rest.chars().next() {
            if !c.is_alphabetic() {
                self.separate(c);
                rest = &rest[c.len_utf8()..];
                continue;
            }
            let end = rest
                .find(|c: char| !c.is_alphabetic())
                .unwrap_or(rest.len());
            let (word, after) = rest.split_at(end);
            rest = after;
            // Chỉ từ cuối cùng mới còn nhớ phím gốc, và chỉ đúng nếu con trỏ chưa đi đâu. Các từ trước
            // thì đoán, để biết từ nào đáng ngờ.
            let typed = if rest.contains(char::is_alphabetic) {
                doubtful_keys(word, options)
            } else {
                keys.filter(|k| is_typed_as(k, word, options))
                    .map(|k| k.chars().collect())
            };
            let typed: Vec<char> = typed.unwrap_or_else(|| word.chars().collect());
            let remembered = keys.is_some_and(|k| typed.iter().copied().eq(k.chars()));
            self.finish(&typed, word, options);
            // Chữ dán vào, gõ lúc để E: không phải do đoán mà thành nguyên phím, nên không trả lại.
            if !remembered {
                self.doubt = self.doubt.take().filter(|d| d.vietnamese.is_none());
            }
        }
        self.notice_deleted(text, keys, options);
    }

    /// `keys` là phím của từ vừa chốt mà giờ không còn đứng trước con trỏ: người dùng đã xoá nó.
    pub(crate) fn notice_deleted(&mut self, text: &str, keys: Option<&str>, options: &Options) {
        let last = text.trim_end_matches(|c: char| !c.is_alphabetic());
        let last = &last[last.rfind(|c: char| !c.is_alphabetic()).map_or(0, |i| {
            i + last[i..].chars().next().map_or(1, char::len_utf8)
        })..];
        self.deleted = keys
            .filter(|k| !is_typed_as(k, last, options))
            .map_or_else(Vec::new, |k| k.chars().collect());
    }

    /// Một ký tự không thuộc từ nào (dấu cách, dấu câu), hoặc phím kết thúc từ vừa [`finish`](Self::finish).
    pub(crate) fn separate(&mut self, c: char) {
        // Khung soạn thảo của Firefox (Gmail, Messenger…) dùng dấu cách không ngắt ở cuối dòng.
        let c = if c == NO_BREAK_SPACE { ' ' } else { c };
        self.quote = matches!(c, '\'' | '’') && std::mem::take(&mut self.after_word);
        let mut before = self.before.chars();
        self.initial = before
            .next()
            .filter(|_| c == '.' && self.after_word && before.next().is_none());
        self.after_word = false;
        if !matches!(c, ' ' | '-') {
            self.before.clear();
        }
        self.lowercase &= !c.is_control();
        if let Some(doubt) = &mut self.doubt {
            if doubt.gap.is_none() && (self.quote || c == ' ') {
                doubt.gap = Some(c);
            } else {
                self.doubt = None;
            }
        }
        if c != ' ' {
            self.after_digit = c.is_ascii_digit();
        }
        match c {
            ' ' | '\'' | '’' | '-' | '/' => {}
            '0'..='9' => {
                self.last = Last::Other;
                self.after_plain = false;
            }
            _ => {
                self.carried |= self.is_surely_english();
                self.last = Last::Other;
                self.after_plain = false;
                self.score = self.score.min(HINT);
                self.clause = true;
                self.linked = false;
                self.whole = false;
                if c.is_control() || matches!(c, '.' | '!' | '?') {
                    self.start = true;
                    self.vietnamese = false;
                    self.foreign = 0;
                    self.plain = 0;
                    // Xuống dòng thì hay là sang hẳn chuyện khác, có khi là bản dịch của dòng trên.
                    self.carried &= !c.is_control();
                }
            }
        }
    }
}

/// Số La Mã tận cùng bằng IX (thế kỷ XIX, Louis IX): `x` là phím dấu ngã.
fn is_roman_nine(keys: &[char]) -> bool {
    keys.ends_with(&['I', 'X'])
        && keys
            .iter()
            .all(|k| matches!(k, 'I' | 'V' | 'X' | 'L' | 'C'))
}

/// `word` là chữ do các phím này gõ ra, hoặc chính các phím đó. Ứng dụng có thể đã viết hoa chữ đầu.
fn is_typed_as(keys: &str, word: &str, options: &Options) -> bool {
    let typed: Vec<char> = keys.chars().collect();
    let same = |text: &str| text.to_lowercase() == word.to_lowercase();
    same(keys)
        || same(&compose::transform(&typed, options))
        || mend::mend(&typed, options).is_some_and(|k| same(&compose::transform(&k, options)))
}

/// Từ có thể phải sửa lại khi biết từ ngay sau nó.
fn is_doubtful(keys: &[char]) -> bool {
    let first = |list: &[(&str, &[&str])]| list.iter().any(|(word, _)| is_in(&[word], keys));
    is_in(BEFORE_CLEAR, keys) || first(BEFORE) || first(COUPLES) || words::looks_vietnamese(keys)
}

/// Chữ Việt này có thể là một từ tiếng Anh hay gặp gõ ra ("há" là has): các phím của từ đó.
fn doubtful_keys(word: &str, options: &Options) -> Option<Vec<char>> {
    let first = word.chars().next()?;
    if word.is_ascii() || word.chars().count() > 5 {
        return None;
    }
    // Ghép thử thì tốn, mà hàm này chạy với mọi từ của câu: chỉ thử từ có cùng chữ cái đầu. `f`, `j`, `w`, `z`
    // đứng đầu thì gõ nhanh có thể đổi thành chữ khác.
    let base = syllable::take_apart(first).0.to_ascii_lowercase();
    let same_start = |keys: &&&str| {
        keys.starts_with(|k: char| k.eq_ignore_ascii_case(&base) || "fjwz".contains(k))
    };
    let couples = COUPLES.iter().map(|(word, _)| word);
    BEFORE_CLEAR
        .iter()
        .chain(couples)
        .filter(same_start)
        .map(|keys| {
            let mut keys: Vec<char> = keys.chars().collect();
            if first.is_uppercase() {
                keys[0].make_ascii_uppercase();
            }
            keys
        })
        .find(|keys| compose::transform(keys, options) == word)
}

/// Chắc chắn không phải tiếng Việt ("option", "number"), cũng không phải từ hay chen vào câu chat.
fn is_foreign(keys: &[char], options: &Options) -> bool {
    keys.len() > 2
        && !is_in(NEUTRAL, keys)
        && !is_in(CHAT, keys)
        && !compose::is_plain_syllable(keys, options)
}

/// Từ tiếng Anh mà người Việt không chen vào câu tiếng Việt ("believed", "unusual").
fn is_plainly_english(keys: &[char], options: &Options) -> bool {
    keys.len() > 3
        && keys.iter().all(char::is_ascii_lowercase)
        && is_foreign(keys, options)
        && !words::is_borrowed(keys)
}

/// Dạng chia mà người Việt không chen ("written" thì chưa chắc, "considered", "commonly" thì chắc).
fn is_strongly_english(keys: &[char], options: &Options) -> bool {
    keys.len() > 4
        && (keys.ends_with(&['e', 'd']) || keys.ends_with(&['l', 'y']))
        && is_plainly_english(keys, options)
}

/// Chắc chắn là chữ Việt: có dấu, hoặc là âm tiết không dấu mà tiếng Anh không có.
fn is_surely_vietnamese(keys: &[char], text: &str, options: &Options) -> bool {
    if text.is_ascii() {
        return keys.len() > 1
            && keys.iter().all(char::is_ascii_lowercase)
            && ![NEUTRAL, LINKS, PARTICLES]
                .iter()
                .any(|list| is_in(list, keys))
            && compose::is_plain_syllable(keys, options);
    }
    !words::looks_vietnamese(keys)
}

/// Gõ đúp phím dấu để được chữ này là có ý: "carr" → car, "tesst" → test.
fn can_be_undone_to(word: &[char]) -> bool {
    words::looks_vietnamese(word) || english::is_common_word(word) || is_in(&["test"], word)
}

pub(crate) fn is_link(keys: &[char]) -> bool {
    is_in(LINKS, keys)
}

pub(crate) fn is_neutral(keys: &[char]) -> bool {
    is_in(NEUTRAL, keys) || is_in(PARTICLES, keys)
}

fn is_in(words: &[&str], keys: &[char]) -> bool {
    words.iter().any(|w| {
        w.len() == keys.len() && w.chars().zip(keys).all(|(w, k)| k.eq_ignore_ascii_case(&w))
    })
}

#[cfg(test)]
mod tests {
    use crate::{Engine, InputMethod, Options, convert};

    /// Gõ như trong ứng dụng thật: trước mỗi từ chỉ biết đoạn chữ đứng trước con trỏ.
    fn type_like_an_app(input: &str, options: &Options) -> String {
        let mut engine = Engine::new(options.clone());
        let mut text = String::new();
        let mut recent: Option<String> = None;
        for key in input.chars() {
            if engine.accepts_key(key) {
                if engine.current_keys().is_empty() {
                    engine.read_before(&text, false, recent.as_deref());
                }
            } else if !engine.current_keys().is_empty() {
                recent = Some(engine.current_keys());
            }
            engine.push_key(key).apply_to(&mut text);
        }
        text
    }

    fn check(cases: &[(&str, &str)]) {
        let options = Options::default();
        for (keys, text) in cases {
            assert_eq!(convert(keys, &options), *text, "{keys}");
            assert_eq!(type_like_an_app(keys, &options), *text, "{keys}");
        }
    }

    #[test]
    fn english_sentences_keep_their_small_words() {
        check(&[
            (
                "the list is on the last page of this book ",
                "the list is on the last page of this book ",
            ),
            (
                "I think this is what you see now. ",
                "I think this is what you see now. ",
            ),
            (
                "we must see if it has been turned off, or not ",
                "we must see if it has been turned off, or not ",
            ),
            ("it's been too long ", "it's been too long "),
            ("don't use this one ", "don't use this one "),
            ("a number of files ", "a number of files "),
            ("and there's more here ", "and there's more here "),
            ("What is this? ", "What is this? "),
            // Từ đầu câu chưa có gì để đoán: gõ xong từ sau thì quay lại sửa.
            ("This is the best of them ", "This is the best of them "),
            (
                "If this is right, let me know ",
                "If this is right, let me know ",
            ),
            (
                "This option is the best of all ",
                "This option is the best of all ",
            ),
            (
                "There's a list. How to use it ",
                "There's a list. How to use it ",
            ),
            (
                "now you see the list\nthis can last ",
                "now you see the list\nthis can last ",
            ),
            ("These values are last ", "These values are last "),
            ("See npm for help ", "See npm for help "),
        ]);
    }

    /// Lỡ hiện chữ Việt giữa câu Anh: từ ngay sau cho biết thì quay lại sửa.
    #[test]
    fn a_later_word_restores_an_english_one() {
        check(&[
            ("Tokyo is the capital ", "Tokyo is the capital "),
            ("music of the world ", "music of the world "),
            ("Rawlings was born there ", "Rawlings was born there "),
            ("Obama has not been there ", "Obama has not been there "),
            ("Rowling began her career ", "Rowling began her career "),
            ("Soho is a village ", "Soho is a village "),
            (
                "It ended in 1980. He worked as an actor ",
                "It ended in 1980. He worked as an actor ",
            ),
        ]);
    }

    /// Cùng các phím đó, từ sau là tiếng Việt, hoặc là từ mà câu chat tiếng Việt vẫn chen.
    /// Hai, ba từ nghi ngờ đứng liền nhau: từ sau rõ rồi thì sửa cả chuỗi.
    /// Câu không có từ nối nào ở đầu, nhưng có từ mà người Việt không chen vào câu Việt.
    #[test]
    fn plainly_english_words_settle_the_words_around_them() {
        check(&[
            ("Wakulla County is unusual ", "Wakulla County is unusual "),
            ("Its capital ", "Its capital "),
            ("Three songs commonly ", "Three songs commonly "),
            ("As a professional ", "As a professional "),
            ("He was in charge ", "He was in charge "),
            ("commonly listed as ", "commonly listed as "),
            ("In most casinos ", "In most casinos "),
            ("one member of ", "one member of "),
            ("Password must have ", "Password must have "),
        ]);
    }

    #[test]
    fn a_long_english_sentence_vouches_for_the_next_one() {
        check(&[
            (
                "It started in the late 1960s. Its main transmitter was lost ",
                "It started in the late 1960s. Its main transmitter was lost ",
            ),
            (
                "They said that it was the 3rd time. Songs were written ",
                "They said that it was the 3rd time. Songs were written ",
            ),
        ]);
    }

    /// Đoán hớ thì từ ngay sau sửa lại.
    #[test]
    fn a_wrong_guess_is_taken_back() {
        check(&[
            (
                "Thank you for your order. Last em guiwr ",
                "Thank you for your order. Lát em gửi ",
            ),
            (
                "Thank you so much for that. Heets hangf ",
                "Thank you so much for that. Hết hàng ",
            ),
            ("machine learning is maf ", "machine learning í mà "),
            ("file not found as, sao ", "file not found á, sao "),
            ("work from home is, chans ", "work from home í, chán "),
            ("the new option is, chans ", "the new option is, chán "),
            ("i know where the file is. ", "i know where the file is. "),
            // Chữ người dùng cố ý gõ nguyên thì không đụng tới.
            ("commonly iss maf ", "commonly is mà "),
            ("cais lisst cuar em ", "cái list của em "),
            ("shop of tows ", "shop of tớ "),
        ]);
    }

    #[test]
    fn borrowed_words_say_nothing_about_the_sentence() {
        check(&[
            ("Team ddi trekking ", "Team đi trekking "),
            ("Team did camping ", "Team đi camping "),
            ("Shop its topping ", "Shop ít topping "),
            ("App is update rooif ", "App í update rồi "),
            ("Sale car shop ", "Sale cả shop "),
            ("Meeting been kia ", "Meeting bên kia "),
            ("Deadline this laf ", "Deadline thí là "),
        ]);
    }

    #[test]
    fn doubtful_words_in_a_row_are_settled_together() {
        check(&[
            ("has been lost ", "has been lost "),
            ("He was there ", "He was there "),
            ("Mary was here. ", "Mary was here. "),
            ("in his songs ", "in his songs "),
            ("most of these are towns ", "most of these are towns "),
            (
                "there is a list of his songs ",
                "there is a list of his songs ",
            ),
            (
                "anh nois this is most of his work ",
                "anh nói this is most of his work ",
            ),
            // Cũng các phím ấy trong câu Việt.
            ("cuj theer is ", "cụ thể í "),
            ("anh nois this is ", "anh nói thí í "),
            ("mooi ngayf mootj is ", "môi ngày một í "),
            ("nuwowcs mawts uwas ra ", "nước mắt ứa ra "),
            ("Google Drive is full roofi ", "Google Drive í full rồi "),
            ("Team marketing is deadline ", "Team marketing í deadline "),
        ]);
    }

    /// "W." viết tắt tên người giữ nguyên, còn chữ Ư thì vẫn là Ư.
    #[test]
    fn an_initial_w_is_not_a_vowel() {
        check(&[
            ("George W. Bush ", "George W. Bush "),
            ("George W Bush ", "George W Bush "),
            ("W.T.Wang vaf C.Y.Wu ", "W.T.Wang và C.Y.Wu "),
            ("coong suaats (W) ", "công suất (W) "),
            ("T.Uw ddax hopj ", "T.Ư đã họp "),
            ("chuwx W. ", "chữ Ư. "),
            ("vaayj uw. ", "vậy ư. "),
            ("W laf mootj nguyeen aam ", "Ư là một nguyên âm "),
        ]);
    }

    #[test]
    fn a_later_word_does_not_break_vietnamese() {
        check(&[
            ("cais app is update roofi ", "cái app í update rồi "),
            ("cais app is a ", "cái app í a "),
            ("ddepj as but hoiw ddawts ", "đẹp á but hơi đắt "),
            ("maays cais is and ", "mấy cái í and "),
            (
                "ddi The Coffee House as The Alley ",
                "đi The Coffee House á The Alley ",
            ),
            ("nuwowcs was ra ", "nước ứa ra "),
            ("cas won roofi ", "cá ươn rồi "),
            ("this sinh, this nghieemj ", "thí sinh, thí nghiệm "),
            ("nguwaj his vang ", "ngựa hí vang "),
            ("has mieejng ra ", "há miệng ra "),
        ]);
    }

    /// Từ mở đầu câu là tiếng Việt thật: từ sau nó không phải từ nối tiếng Anh.
    #[test]
    fn vietnamese_first_words_stay() {
        check(&[
            ("Thí sinh ", "Thí sinh "),
            ("This nghieemj ", "Thí nghiệm "),
            ("This cho anh ", "Thí cho anh "),
            ("This Facebook ", "Thí Facebook "),
            ("These thif sao ", "Thế thì sao "),
            ("These option nafo ", "Thế option nào "),
            ("There loaij ", "Thể loại "),
            ("As em ", "Á em "),
            ("As you ", "Á you "),
            ("Of you ", "Ò you "),
            ("Of ok ", "Ò ok "),
            ("Did the coffee ", "Did the coffee "),
            ("Did coffee ", "Đi coffee "),
            ("Did The Coffee House ", "Đi The Coffee House "),
            ("If achj ", "Ì ạch "),
            ("Now ddor ", "Nơ đỏ "),
            ("Now handmade ", "Nơ handmade "),
            ("Must blender ", "Mút blender "),
            ("Here, you ", "Hể, you "),
            ("If  you ", "Ì  you "),
        ]);
    }

    #[test]
    fn vietnamese_with_english_words_stays_vietnamese() {
        check(&[
            ("cais app is ddepj as ", "cái app í đẹp á "),
            (
                "team been em last nuwax meeting ",
                "team bên em lát nữa meeting ",
            ),
            (
                "anh nhow check mail been kia ",
                "anh nhơ check mail bên kia ",
            ),
            ("The Coffee House been kia ", "The Coffee House bên kia "),
            ("ddi The Coffee House is ", "đi The Coffee House í "),
            ("IT been em own anh nhieefu ", "IT bên em ơn anh nhiều "),
            ("ok of, cute of ", "ok ò, cute ò "),
            ("lab this nghieemj ", "lab thí nghiệm "),
            ("update its thooi ", "update ít thôi "),
            ("like been nayf own ", "like bên này ơn "),
            ("send for anh been kees toans ", "send for anh bên kế toán "),
            ("love you nhieefu own em ", "love you nhiều ơn em "),
            ("cos this sinh naof ", "có thí sinh nào "),
            ("thees is ", "thế í "),
            ("ddax dduwowcj of ", "đã được ò "),
            ("with ddepj is been em ", "with đẹp í bên em "),
            ("cuj there is ", "cụ thể í "),
            ("server if achj ", "server ì ạch "),
            ("he he been em ", "he he bên em "),
            (
                "Thank you for your email, been em last nuwax gọi ",
                "Thank you for your email, bên em lát nữa gọi ",
            ),
            (
                "We will do it with them. Been em own anh ",
                "We will do it with them. Bên em ơn anh ",
            ),
        ]);
    }

    /// Một chữ Việt là hết câu Anh; hết câu, xuống dòng thì chỉ còn tin các từ nhỏ đứng đầu.
    #[test]
    fn a_vietnamese_word_ends_the_english_sentence() {
        check(&[
            ("the one of anh last nuwax ", "the one of anh lát nữa "),
            (
                "with that. chieefu last nuwax ",
                "with that. chiều lát nữa ",
            ),
            ("with that\nlast nuwax ", "with that\nlát nữa "),
            ("with that. Do been em ", "with that. Do bên em "),
            ("with that. Moon toans ", "with that. Môn toán "),
            ("with that. App is ddepj ", "with that. App í đẹp "),
            (
                "with that\nThis is all of it ",
                "with that\nThis is all of it ",
            ),
            ("with that\nEm is nhes ", "with that\nEm í nhé "),
        ]);
    }

    /// Từ đứng cạnh cho biết từ nào trong câu Việt là tiếng Anh.
    #[test]
    fn common_phrases_inside_vietnamese_stay() {
        check(&[
            ("mua iphone 15 pro max cux ", "mua iphone 15 pro max cũ "),
            ("lafm 3D max ", "làm 3D max "),
            ("ddi xe bus ra quasn bar ", "đi xe bus ra quán bar "),
            ("cais chat box naof ", "cái chat box nào "),
            ("check var giups em ", "check var giúp em "),
            ("vaof room ddi ", "vào room đi "),
            ("app dang test thuwr ", "app dang test thử "),
            ("Test xong baso em ", "Test xong báo em "),
            ("sale off 50%, em off nhes ", "sale off 50%, em off nhé "),
            (
                "haxng best seller thasng nafy ",
                "hãng best seller tháng này ",
            ),
            ("nust caps lock hongr ", "nút caps lock hỏng "),
            ("xe Air Blade cuar anh ", "xe Air Blade của anh "),
            ("traajn AFF Cup hoom qua ", "trận AFF Cup hôm qua "),
            ("ddi Las Vegas chowi ", "đi Las Vegas chơi "),
            ("tajo tajo - top list - xong ", "tạo tạo - top list - xong "),
            ("ddi ddoor gas roofi thay gas ", "đi đổ gas rồi thay gas "),
            ("nhows turn off ddefn ", "nhớ turn off đèn "),
            ("He hasn't come ", "He hasn't come "),
            ("cawts turn murn ", "cắt tủn mủn "),
        ]);
    }

    /// Chính các phím đó mà đứng cạnh từ khác thì là tiếng Việt.
    #[test]
    fn vietnamese_neighbours_stay() {
        check(&[
            ("nhowf var ", "nhờ vả "),
            ("ddax seen nhaan ", "đã sên nhân "),
            ("rau bij seen awn ", "rau bị sên ăn "),
            ("lawps camera lens ", "lắp camera lén "),
            ("xin visa ", "xin vía "),
            ("phim sex ra ", "phim sẽ ra "),
            ("tuooir teen em ", "tuổi tên em "),
            ("cho box coong ", "cho bõ công "),
            ("cho con bus ", "cho con bú "),
            ("banhs test nhaan ddaaju ", "bánh tét nhân đậu "),
            ("ngheef gif ", "nghề gì "),
            ("file gif ", "file gì "),
            ("nhaajp max giarm ", "nhập mã giảm "),
            ("hoom qua. Las rung ", "hôm qua. Lá rung "),
            ("air Chi Lawng ", "ải Chi Lăng "),
        ]);
    }

    /// Tên nước ngoài viết hoa giữa câu. Đầu câu, trong tiêu đề, hay viết thường thì là chữ Việt.
    #[test]
    fn names_keep_their_letters_inside_a_sentence() {
        check(&[
            (
                "hocj Rust, vieets bawngf Rust ",
                "học Rust, viết bằng Rust ",
            ),
            ("ngoon nguwx rust ", "ngôn ngữ rust "),
            ("learn rust. rust compiler ", "learn rust. rust compiler "),
            (
                "banj Lisa vaf Mary owr Los Angeles ",
                "bạn Lisa và Mary ở Los Angeles ",
            ),
            ("ddi Laos lamf Visa ", "đi Laos làm Visa "),
            (
                "sao Mars, xem Boris, may Bosch ",
                "sao Mars, xem Boris, may Bosch ",
            ),
            ("rust tieenf, banj rust tieenf ", "rút tiền, bạn rút tiền "),
            ("Rust tieenf. Rust guwir ", "Rút tiền. Rút gửi "),
            ("Phieesu Rust Tieenf ", "Phiếu Rút Tiền "),
            ("PHIEESU RUST TIEENF ", "PHIẾU RÚT TIỀN "),
            ("noi: Rust ngay ddi ", "noi: Rút ngay đi "),
            (
                "\u{201c}noi\u{201d} Rust ngay ",
                "\u{201c}noi\u{201d} Rút ngay ",
            ),
            ("chij Max, tieengs Hans ", "chị Mã, tiếng Hán "),
            ("mons Laura, quans Bof ", "món Laura, quán Bò "),
        ]);
    }

    /// Chữ viết tắt giữa câu chữ thường. Cả câu viết hoa thì là chữ Việt.
    #[test]
    fn abbreviations_need_a_lowercase_neighbour() {
        check(&[
            ("casi OS nayf ", "cái OS này "),
            ("coong ngheej VAR vaf GIS ", "công nghệ VAR và GIS "),
            ("quyx IMF, mARN ", "quỹ IMF, mARN "),
            ("theo WWF (US) ", "theo WWF (US) "),
            ("DDOAIJ VAR ", "ĐOẠI VẢ "),
            ("DDOOI GAS LEEN ", "ĐÔI GÁ LÊN "),
            ("ddaauf dofng\nGAS ", "đầu dòng\nGÁ "),
            ("casi file GIF, casi GIF ", "cái file GIF, cái GÌ "),
            ("thees kyr XIX, Louis IX ", "thế kỷ XIX, Louis IX "),
            ("KHOSC AAMF IX ", "KHÓC ẦM Ĩ "),
            ("3 pin AA ", "3 pin AA "),
        ]);
    }

    /// Đầu dòng chưa biết cả dòng có viết hoa không: từ sau viết thường thì từ trước là chữ viết tắt.
    #[test]
    fn a_line_may_open_with_an_abbreviation() {
        check(&[
            ("VAR tuwf choois banf thawngs ", "VAR từ chối bàn thắng "),
            ("NAS laf gif ", "NAS là gì "),
            ("xong. GAS tawng gias ", "xong. GAS tăng giá "),
            ("OR DDAAU ", "Ỏ ĐÂU "),
            ("GAS LEEN ", "GÁ LÊN "),
            (
                "kinhs AR, chip ARM, phims ESC ",
                "kính AR, chip ARM, phím ESC ",
            ),
            ("hamf IF, hamf OR ", "hàm IF, hàm OR "),
            ("phaanf meemf MISA ", "phần mềm MISA "),
            ("NUWOWCS MISA ", "NƯỚC MÍA "),
            ("casi GIF nayf ", "cái GÌ này "),
        ]);
    }

    /// Tên phím, tên ứng dụng, tên hãng quen thuộc.
    #[test]
    fn everyday_names_are_kept() {
        check(&[
            ("baams Esc ", "bấm Esc "),
            (
                "mowr Google Docs, Google Photos ",
                "mở Google Docs, Google Photos ",
            ),
            ("Masan vaf Vingroup ", "Masan và Vingroup "),
            ("noi dosc, docs toor ", "noi dóc, dóc tổ "),
        ]);
    }

    /// Trong ngoặc nháy đơn cũng như trong ngoặc nháy kép.
    #[test]
    fn an_opening_quote_is_not_a_contraction() {
        check(&[
            ("the 'list' is ", "the 'list' is "),
            ("don't is ", "don't is "),
        ]);
    }

    #[test]
    fn vni_and_no_spell_check_are_left_alone() {
        let off = Options {
            spell_check: false,
            ..Options::default()
        };
        assert_eq!(convert("the list is ", &off), "the lít í ");
        let vni = Options {
            input_method: InputMethod::Vni,
            ..Options::default()
        };
        assert_eq!(convert("the last i1 ", &vni), "the last í ");
    }

    #[test]
    fn an_earlier_word_is_replaced_only_where_it_stands() {
        let of = |shown: &str, keys: &str, gap| super::Earlier {
            shown: shown.into(),
            keys: keys.into(),
            gap,
        };
        let this = of("thí", "this", ' ');
        assert_eq!(this.replaces("À. Thí ").as_deref(), Some("This "));
        assert_eq!(this.replaces("thí\u{a0}").as_deref(), Some("this\u{a0}"));
        assert_eq!(this.replaces("bố thị "), None);
        assert_eq!(this.replaces("athí "), None);
        assert_eq!(this.replaces("thí"), None);
        assert_eq!(this.replaces("í "), None);
        assert_eq!(this.replaces(""), None);
        let there = of("Thể", "There", '\'');
        assert_eq!(there.replaces("Thể’").as_deref(), Some("There’"));
        assert_eq!(there.replaces("Thể "), None);
    }

    #[test]
    fn a_no_break_space_is_a_space() {
        let mut engine = Engine::new(Options::default());
        for (before, keys) in [("the\u{a0}", "list"), ("with this\u{a0}", "is")] {
            engine.reset();
            engine.read_before(before, false, None);
            keys.chars().for_each(|c| drop(engine.push_key(c)));
            assert_eq!(engine.restored(Some(' ')).as_deref(), Some(keys));
        }
    }

    /// Chữ trước con trỏ là của chỗ khác thì phím gốc của từ vừa gõ không nói lên điều gì.
    #[test]
    fn stale_keys_are_ignored() {
        let mut engine = Engine::new(Options::default());
        engine.read_before("cho anh ", false, Some("this"));
        "is".chars().for_each(|c| drop(engine.push_key(c)));
        assert_eq!(engine.restored(Some(' ')), None);
        engine.reset();
        engine.read_before("Thí ", false, Some("This"));
        "is".chars().for_each(|c| drop(engine.push_key(c)));
        assert_eq!(engine.restored(Some(' ')).as_deref(), Some("is"));
    }

    /// Từ bị trả nguyên phím oan: xoá đi gõ lại thì ra chữ Việt.
    #[test]
    fn typing_the_word_again_means_vietnamese() {
        let mut engine = Engine::new(Options::default());
        let mut again = |before: &str, last: &str, keys: &str| {
            engine.reset();
            engine.read_before(before, false, Some(last));
            keys.chars().for_each(|c| drop(engine.push_key(c)));
            engine.restored(Some(' '))
        };
        assert_eq!(
            again("we go with ", "with", "been").as_deref(),
            Some("been")
        );
        assert_eq!(again("we go with ", "been", "been"), None);
        assert_eq!(again("we go with ", "been", "of").as_deref(), Some("of"));
        // Gõ hai lần liền thì không phải xoá đi gõ lại; Word tự viết hoa chữ đầu cũng vậy.
        assert_eq!(again("the list of ", "of", "of").as_deref(), Some("of"));
        assert_eq!(again("Thí ", "this", "is").as_deref(), Some("is"));
    }
}
