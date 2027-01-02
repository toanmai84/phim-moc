//! Các bảng từ tiếng Anh, để biết một câu có phải tiếng Anh không.

use std::cmp::Ordering;

use crate::{Options, compose, syllable};

/// Từ và tên tiếng Anh gõ vào thì thành chữ Việt ("lost" → lót, "days" → dáy). Chỉ tin khi đã chắc cả câu
/// là tiếng Anh, hoặc khi chính người dùng bảo vậy.
const LOOK_ALIKES: &str = "\
    afar air airs ajar ar ara arm arms as bans bar barn bars bats bays bee beef been beer beers bees bern \
    best bets bias bins bits boer bois bono boo boos boost boots boson bots bow bows box buns bur burn \
    burns burst bus busch bust cams caps car cars cast cats cern chair chairs chaos char charm chars chasm \
    chats cheers chef chefs cher chest chins chips choir chops chose chow cis como congo cops corn cost \
    cow cows cox cups cuts dad dams darn dawn days dee deeds deer defends der deserts did dims dips donors \
    doo dorm dos dots dow downs dust dwarf eps eros est gaa gaps gars gary gas gays gets gown gowns gust \
    hair hairs hams hangs hans haram harms has hats hays hens her here hero hers hips his hits homo honor \
    hoops hops horn host how hums huts if ira is its kee keen keeps kits lair lama laos laps lar lars las \
    last laura lawn lays lee lees lens ler les lets liars lips lisa lisp list loaf loans loom looms loops \
    lori los lose losers lost lots low lows luis lungs lust macaws mama mans mars mary mas mast mats max \
    maxi maya meer meets mets mex mis mist mix moms mono mons moon moor most mow mows muir mums must nair \
    naps nasi nero nes nest nets nics noon noons nor norms norse now nuts oats of oops ops or ore ores oro \
    os own owns oxes pans pars pas pats peps photos pics pins pits pius por pox pus queen queens quest \
    quits raj rar rats rays reef reefs refs reps rest rex rims roo roof room rooms roots rots row rows runs \
    rust saar sachs safi sar says see seem seen seer serf sets sexes sins sips sir siraj siri sirs sits \
    six sofas songs sons soo sos sows sox sufi sums suns sur surf tamar tans taps tar tars tax teen tees \
    tens tex theme there these this thongs thorn thus tins tips toes too tops tor tow towns trans traps \
    trays tree trims trots trust turf turn ups us usa usaf vans vars vary vast veer veers verse vest vets \
    vex visa vows wars was won wong worms yens";

/// Trong các từ trên, những từ mà chữ Việt cùng phím thì ngày nào cũng gõ ("bên", "cả", "quên"),
/// kể cả tiếng đệm ("í", "ò").
const EVERYDAY: &str = "\
    air airs ar arms as bans barn bars bats bee beef been beer bits boos boson buns burns burst bust cams caps \
    car cars cast cats chaos cheers chest chins congo cow cows cups dad dams dee deeds defends did eps hair \
    hairs hans has hats homo host huts if is its kee lama lars las last lawn lee ler lost lots low macaws \
    mars mas mast mats max maxi maya mets mex mono mons moon mow must nest nets noon nuts of or oro own \
    queen quest rays rest roo roots row rust sachs see sets sir six songs sows tans tar tars teen tees theme there \
    these this thus tins too tor tow trans turf us vans vars vary vex wong yens";

/// Từ Anh mà người Việt hay chen vào câu tiếng Việt ("shop í sale kìa", "team bên em"): gặp chúng thì chưa
/// thể nói cả câu là tiếng Anh.
const BORROWED: &str = "\
    account acoustic adapter admin aerobic aesthetic affiliate agency agenda agile aimbot airdrop airport \
    album allergy altcoin americano amply android angel angry angular anime anniversary antifan apartment \
    approve approved april audience audio august auth authentic avocado babe baby backdrop backend \
    background backlog backpack backpacker backup badminton bagel bags baguette balance ballet band banking \
    banned banner barber barbershop barista bartender basic bass battery battlepass beach bear beat bestie \
    betting bias bikini bill birthday bitcoin black blacklist blazer block blockchain blocked blog blogger \
    blouse blue blueberry bluetooth blush boardgame bodysuit bolero bonus book booking boots boss bottle \
    boxer boxing boys branch brand branding bread break breakfast breakup brief bronze brother browser \
    brunch brush budget buff buffet bugs build building bull bulldog burger burnout burpee business butter \
    button cable cache cafe call camera campaign camper camping campus cancel canceled cancelled cappuccino \
    caption caramel card cardigan cardio carry case cash cashback casino cats cell center central \
    challenger champagne champion change changes channel charger chart chat chatbot check checkin checkout \
    cheese cheesecake chelsea cherry chill chips chocolate christmas chrome cider clan class classic clean \
    cleanser click client clinic clip close closed cloud club coach cocktail code coder coding coffee coin \
    collab collaboration collagen color column combat combo comeback comic comics comment comments \
    commission commit company computer concealer concept concert condo config confirm confirmed console \
    contact container content contract control controller conversion convert converter cookie cookies cool \
    cooldown copy corgi cosplay cosplayer cotta countdown couple couples coupon course cover covid crack \
    craft crafting crash crazy cream creative creator credit crepe croissant crop croptop crush crypto \
    cupcake cushion customer cycling daddy daily dance dancer dark darling dashboard data database dating \
    deadline deal deals debit debug debut decal december deck deductible defender delay delayed delete demo \
    deploy depression derby design designer desktop dessert detox devops diamond diet digital dinner \
    discord discount dock docker doctor dogs domain donate done donut double down downgrade download draft \
    drama dream dress drink drinks drive driver dropship dropshipping dump dungeon duplex early easy edit \
    effect email encore energy english epic episode error errors espresso event events excel exfoliate \
    export extension extra eyeliner facebook facial fail failed fake family fancam fanchant fandom fanpage \
    farm farmer farming fashion fast feature february feed feedback feeder field figure figures file files \
    film filter final firefox first fitness fixed flashsale flex flight flutter folder follow follower font \
    food foods football form format foundation frame franchise free freelance freelancer freeship freesize \
    fresh fresher friday friend friends friendzone frontend full fullstack funding funnel funny future game \
    gamer games gaming gank garage garden gears gelato ghosting gift girl girls github gitlab giveaway \
    glass global gluten gmail goal gold golden golf good goodbye google gorgeous gosu grab graduation \
    grammar grandmaster granola great green greenflag grooming gross group groups guild guitar gundam hack \
    hacker halloween hamster handmade handsome happy hard hashtag hattrick haul headhunter headphone \
    headset headshot healthy heart hello high highlighter hiphop hipster hits holiday home homestay honey \
    honeymoon hoodie hosting hotdog hotel hotline hotpot hotspot house housekeeping husky hybrid icecream \
    icon idol ielts image immortal import inbox influencer input insert insight install insurance intern \
    international interview interviewer invest invoice ipad iphone iron issue issues jacket jackpot january \
    java javascript jeans jira judo juice july jumpsuit june jungle junior kanban karaoke karate keeper \
    keratin kernel keto keyboard keyword kickboxing kids kimchi king kotlin lady lager lake landing laptop \
    large lasagna last late latte laundry layer layout lead leader leads league legend legendary legging \
    leggings lego lesson level leverage license life light lightstick like likes limited link links linux \
    lipbalm lipstick listening live livestream livestreamer load loading loafer local lockdown login \
    logistics logo logout lonely long loot loser loss lottery lotus love lunch macaron macbook macchiato \
    mail makeup maknae mall manager manga mango manhua manhwa marathon march margin market marketing \
    married mart mascara mashup mask massage master matcha matte media medical medium meeting mega member \
    members membership memecoin memo mental menu merge messenger metaverse microchip midfielder milestone \
    milk mindset miner mini minigame mining minutes mocha mocktail mode model modem modern mommy monday \
    monitor monthly mood moody mouse mousse movie muay muesli mullet music mythical nail nails name nerf \
    netflix newbie news next niacinamide nice nintendo node noel noob notion november nude nugget nuggets \
    number nurse oatmeal october odds offboard offer office offline offshore offside onboard onboarding \
    online only onsite open order orders organic original outfit outlet output outsource oversize overtime \
    oxford package padel page pancake panna park parking parties partner party pass passport password pasta \
    paste patch pause payment peanut peel peeling penalty pending penthouse people perfect perm pets phone \
    photo piano pickle pickleball picnic pilates ping pink pitch pitchdeck pitching pixel pizza plan plank \
    planning platinum play player playlist please plugin plus podcast point points poker poodle popcorn \
    popup portfolio post poster posts power preloved premium preorder present presentation price prince \
    princess print private probation process profile profit project prom prompt prompts proposal protein \
    proxy public pudding pull pump push puzzle python quality queen query quest quests quick quiz raid \
    ramen rank ranked ranking rapper rare rate react reading ready real rebase receptionist recruiter \
    redflag reels referee refresh register reject rejected relax release reload remix remote render replay \
    replica repo report reports repository request reset resolution resort respawn response restart restock \
    restore resume retail retinol retro retrospective review reviewer reviews reward river roadmap roulette \
    router rumor rumour runner safari salad sale sales salon salsa sample sandal sandals sandwich santa \
    sashimi saturday sauna scam school score screen scroll scrum search season seated second secondhand \
    seed seminar senior september series serum server service session setlist setting settings setup sexy \
    share shares shark sheet ship shipper shirt shoes shop shophouse shopping short show showcase showroom \
    silver simple single sister situationship size skill skills skin skincare skins skip skirt skype slack \
    slay slide slides slot slow small smart smartphone smoothie snack snacks sneaker sneakerhead sneakers \
    soccer soda sofa sold solo song sorry soulmate spaghetti spam sparkling spawn speaker speaking spec \
    special speech sponsor sport sports sprint squad squat staff stakeholder staking standard standee \
    standing standup star start startup status steak sticker stickers stock stop store story strawberry \
    stream streamer street stress striker student studio style subscribe sugar sundae sunday sunscreen \
    sunset super superchat supermarket supplier support sushi swatch swatches sweater swift swipe switch \
    sync system table tango tank target task tasks taxi teacher team teams teaser telegram template tennis \
    tequila terminal tester text thank thanks theme third thursday ticket ticketing tickets tiktok time \
    timeout times tiramisu toeic tokbokki token toner topper topping toppings touch tour tower toxic \
    tracker trade trader trading traffic trailer train trainee trainer training trang transfer travel \
    treadmill trekking trello trend trending trendy trial trip truck tuesday typescript ubuntu udon \
    ultimate ultra unbox unboxing undercut unicorn unlimited update updated updates upgrade upload user \
    users vaccine valentine valuation vanilla vector vegan vendor verified version vibe viber vibes video \
    videos view viewer views villa vintage viral virus visual vitamin vlog vlogger vodka voucher waffle \
    waiter wallet wallpaper warehouse water webinar website webtoon wedding wednesday weekend weekly \
    welcome whale whiskey whisky white wholesale wifi windows wine winner word work working workshop world \
    wrestling wristband writing xbox yearbook yoga yogurt youtube zalo zoom zumba";

/// Các phím này (không kể hoa thường) là một từ trong bảng. Bảng xếp theo thứ tự, nên cứ chia đôi mà tìm.
fn is_listed(table: &str, keys: &[char]) -> bool {
    let wanted = || keys.iter().map(char::to_ascii_lowercase);
    let mut left = table;
    while !left.is_empty() {
        let middle = left.len() / 2;
        let start = left[..middle].rfind(' ').map_or(0, |at| at + 1);
        let end = left[start..].find(' ').map_or(left.len(), |at| start + at);
        match left[start..end].chars().cmp(wanted()) {
            Ordering::Equal => return true,
            Ordering::Less => left = left.get(end + 1..).unwrap_or_default(),
            Ordering::Greater => left = left[..start].trim_end(),
        }
    }
    false
}

fn is_same(word: &str, keys: &[char]) -> bool {
    word.len() == keys.len()
        && word
            .chars()
            .zip(keys)
            .all(|(w, k)| k.eq_ignore_ascii_case(&w))
}

pub(crate) fn looks_vietnamese(keys: &[char]) -> bool {
    is_listed(LOOK_ALIKES, keys)
}

pub(crate) fn is_borrowed(keys: &[char]) -> bool {
    is_listed(BORROWED, keys)
}

/// Chữ Việt gõ bằng cùng các phím này là chữ hay dùng.
pub(crate) fn has_everyday_twin(keys: &[char]) -> bool {
    is_listed(EVERYDAY, keys)
}

/// Các từ tiếng Anh mà người dùng đã phải tự sửa ("lisst" để được "list"): lần sau khỏi sửa nữa. Chỉ nhớ
/// trong bộ nhớ, tới khi đóng ứng dụng.
#[derive(Debug, Clone, Default)]
pub(crate) struct Taught(Vec<String>);

/// Đủ cho một buổi làm việc; đầy thì quên từ lâu nhất.
const MAX_TAUGHT: usize = 64;

/// Đứng ngay trước "lít" thì là đang đong: "một lít", "mấy lít".
const AMOUNTS: &[&str] = &[
    "một", "hai", "ba", "bốn", "năm", "sáu", "bảy", "tám", "chín", "mười", "chục", "trăm", "mấy",
    "vài", "nửa", "mỗi", "từng", "bao", "nhiêu", "rưỡi", "đúng", "gần", "hơn",
];

impl Taught {
    /// Chỉ nhớ từ mà chữ Việt cùng phím ít khi gõ: nhớ "been" thì hỏng "bên".
    pub(crate) fn learn(&mut self, word: &str) {
        let keys: Vec<char> = word.chars().collect();
        let known = looks_vietnamese(&keys) || word.eq_ignore_ascii_case("test");
        if !known || has_everyday_twin(&keys) {
            return;
        }
        self.forget(&keys);
        if self.0.len() >= MAX_TAUGHT {
            self.0.remove(0);
        }
        self.0.push(word.to_ascii_lowercase());
    }

    pub(crate) fn forget(&mut self, keys: &[char]) {
        self.0.retain(|word| !is_same(word, keys));
    }

    /// `before`: từ đứng ngay trước, viết thường.
    pub(crate) fn has(&self, keys: &[char], before: &str) -> bool {
        self.0.iter().any(|word| is_same(word, keys))
            && !(is_same("list", keys) && AMOUNTS.contains(&before))
    }
}

/// Từ tiếng Anh gõ ra đúng chữ Việt này ("lít" → list), viết hoa như chữ ấy.
pub(crate) fn twin(shown: &str, options: &Options) -> Option<String> {
    let len = shown.chars().count();
    let first = syllable::take_apart(shown.chars().next()?)
        .0
        .to_ascii_lowercase();
    let capital = shown.starts_with(char::is_uppercase);
    let capitals = len > 1 && !shown.chars().any(char::is_lowercase);
    LOOK_ALIKES
        .split(' ')
        .filter(|word| word.starts_with(first) || first == 'u' && word.starts_with('w'))
        // Mỗi dấu là một phím nữa; "ươ" hai dấu mà một phím.
        .filter(|word| word.len() >= len && word.len() <= len + 3)
        .map(|word| match (capitals, capital) {
            (true, _) => word.to_ascii_uppercase(),
            (_, true) => word[..1].to_ascii_uppercase() + &word[1..],
            _ => word.to_owned(),
        })
        .filter(|word| compose::transform(&word.chars().collect::<Vec<_>>(), options) == shown)
        // "Gá": gas, không phải gars.
        .min_by_key(String::len)
}

#[cfg(test)]
mod tests {
    use super::{BORROWED, EVERYDAY, LOOK_ALIKES, is_listed};
    use crate::{Options, convert};

    #[test]
    fn the_tables_are_in_order_without_repeats() {
        for table in [LOOK_ALIKES, EVERYDAY, BORROWED] {
            let words: Vec<&str> = table.split(' ').collect();
            assert!(words.is_sorted_by(|a, b| a < b), "{words:?}");
            for word in words {
                let keys: Vec<char> = word.to_uppercase().chars().collect();
                assert!(is_listed(table, &keys), "{word}");
                assert!(!is_listed(table, &[&keys[..], &['q']].concat()), "{word}q");
            }
            for missing in ["", " ", "a", "zzz", "đi", "m n"] {
                assert!(!is_listed(table, &missing.chars().collect::<Vec<_>>()));
            }
        }
    }

    #[test]
    fn look_alikes_really_turn_vietnamese() {
        for word in LOOK_ALIKES.split(' ') {
            assert_ne!(convert(word, &Options::default()), word);
        }
    }
}
