//! Nội dung của bộ cài: các bảng mà Windows Installer đọc.
//!
//! Mã của từng thành phần ([`Part::id`]) và [`UPGRADE_CODE`] phải giữ nguyên ở mọi bản sau: nhờ vậy khi nâng cấp,
//! gỡ bản cũ không kéo theo thứ bản mới vừa đặt vào đúng chỗ ấy.

use std::io::{self, Read, Seek, Write};

use msi::{Category, CodePage, Column, Insert, LanguageId, Package, PackageType, Value};
use uuid::Uuid;

const CLSID: &str = "{470C6CE7-9E50-4E89-95AB-87CB722CA34A}";
const NAME: &str = "Phím Mộc";
const MAKER: &str = "Mai Mỹ Toàn";
const UPGRADE_CODE: &str = "{D657D827-82A5-4F33-8AAF-38BD7B24AFC1}";
const VIETNAMESE: i32 = 1066;
const CABINET: &str = "phimmoc.cab";
const STANDARD_DLL: &str = "PMTSF.DLL|phimmoc_tsf.dll";

pub(crate) struct Payload {
    pub(crate) settings: Vec<u8>,
    pub(crate) x64: Vec<u8>,
    pub(crate) x86: Vec<u8>,
    /// DLL ARM64 và DLL chuyển tiếp. Máy build thiếu công cụ thì không có, bộ cài sẽ từ chối máy ARM64.
    pub(crate) arm64: Option<(Vec<u8>, Vec<u8>)>,
    pub(crate) icon: Vec<u8>,
    pub(crate) quick_icon: Vec<u8>,
}

/// Một thành phần: Windows Installer cài trọn hoặc bỏ trọn.
struct Part {
    name: &'static str,
    id: &'static str,
    dir: &'static str,
    attributes: i32,
    condition: &'static str,
    /// Tệp (hay dòng registry) cho biết thành phần còn nguyên.
    key: &'static str,
}

/// Registry của ứng dụng 64-bit.
const BITS64: i32 = 256;
/// Dấu hiệu còn nguyên là dòng registry, không phải tệp.
const BY_REGISTRY: i32 = 4;

const ON_ARM64: &str = r#"PHIMMOC_ARCH = "ARM64""#;
const NOT_ON_ARM64: &str = r#"PHIMMOC_ARCH <> "ARM64""#;

const SETTINGS: Part = Part {
    name: "Settings",
    id: "{AC7DA889-D7F6-4635-9283-AF8BC032C005}",
    dir: "PhimMocDir",
    attributes: BITS64,
    condition: "",
    key: "settings.exe",
};
const X64: Part = Part {
    name: "TextServiceX64",
    id: "{F70FC4DE-6854-44CC-827F-E628BCABC417}",
    dir: "X64Dir",
    attributes: BITS64,
    condition: NOT_ON_ARM64,
    key: "x64.dll",
};
const X86: Part = Part {
    name: "TextServiceX86",
    id: "{890E3470-E051-4BE3-A9F4-00F04AF69DFC}",
    dir: "X86Dir",
    attributes: BITS64,
    condition: "",
    key: "x86.dll",
};
/// Registry mà ứng dụng 32-bit đọc; tách riêng vì tệp của nó nằm trong thư mục 64-bit.
const X86_CLASS: Part = Part {
    name: "ClassX86",
    id: "{3D284DAD-8B6E-4D6E-9DFE-38C873C96077}",
    dir: "TARGETDIR",
    attributes: BY_REGISTRY,
    condition: "",
    key: "ClassX86Dll",
};
/// Máy ARM64: ứng dụng ARM64 và ứng dụng x64 giả lập dùng chung một chỗ đăng ký, nên tệp đăng ký là DLL chuyển tiếp
/// kiểu ARM64X (`scripts/arm64x.ps1`).
const ARM64: Part = Part {
    name: "TextServiceArm64",
    id: "{38FDED22-3FF1-4D95-A409-342C9ABA2BBC}",
    dir: "Arm64Dir",
    attributes: BITS64,
    condition: ON_ARM64,
    key: "arm64x.dll",
};

/// Khi nào một bước được chạy. Nâng cấp thì bản cũ tự gỡ bằng bộ cài của nó, lúc ấy bàn phím phải để yên.
const INSTALLING: &str = r#"NOT REMOVE~="ALL""#;
const REMOVING: &str = r#"REMOVE~="ALL" AND NOT UPGRADINGPRODUCTCODE"#;

/// Chạy `phimmoc-settings.exe`, lệnh nằm ở cột Target.
const RUN: i32 = 18;
/// Lỗi thì vẫn đi tiếp.
const GO_ON: i32 = 64;
/// Chỉ chạy khi việc cài dừng giữa chừng, để trả lại.
const ROLLBACK: i32 = 256;
/// Nằm trong phần có quyền đổi máy; không có [`AS_SYSTEM`] thì vẫn bằng tài khoản đang dùng máy.
const DEFERRED: i32 = 1024;
const AS_SYSTEM: i32 = 2048;
/// Đặt một thuộc tính.
const SET: i32 = 51;
/// Dừng lại và báo.
const STOP: i32 = 19;

struct Step {
    name: &'static str,
    kind: i32,
    source: &'static str,
    target: &'static str,
    condition: String,
    at: i32,
}

fn run(name: &'static str, kind: i32, target: &'static str, condition: &str, at: i32) -> Step {
    Step {
        name,
        kind: RUN | kind,
        source: SETTINGS.key,
        target,
        condition: condition.into(),
        at,
    }
}

/// Các bước riêng của Phím Mộc trong lúc cài, gỡ. Số thứ tự xen giữa các bước chuẩn ở [`EXECUTE`].
fn steps() -> Vec<Step> {
    let user = DEFERRED | GO_ON;
    let undo = DEFERRED | GO_ON | ROLLBACK;
    // Gỡ có hiện cửa sổ thì hỏi giữ hay xoá cài đặt; gỡ im lặng thì xoá, trừ khi có KEEPSETTINGS=1.
    let asking = "UILevel > 2 AND NOT MsiUIProgressOnly AND NOT KEEPSETTINGS";
    vec![
        // Cài, sửa lại: bước chuẩn CreateShortcuts (4500) ghi đè mục Ô gõ nhanh, kèm phím nóng người dùng đã đổi.
        run(
            "KeepHotkey",
            user | AS_SYSTEM,
            "--msi keep-hotkey",
            INSTALLING,
            4410,
        ),
        run(
            "GiveHotkeyBack",
            user | AS_SYSTEM,
            "--msi give-hotkey-back",
            INSTALLING,
            4510,
        ),
        // Cài: xong phần tệp và registry.
        run("UndoPrepare", undo, "--msi unprepare", INSTALLING, 5010),
        run("Prepare", user, "--msi prepare", INSTALLING, 5020),
        // Hỏng khi cài mới thì gỡ đăng ký. Khi sửa lại bản đang có thì đừng: nó vẫn phải chạy.
        run(
            "UndoAdd",
            undo | AS_SYSTEM,
            "--msi remove",
            "NOT Installed AND NOT OLDERFOUND",
            5030,
        ),
        run("Add", DEFERRED | AS_SYSTEM, "--msi add", INSTALLING, 5040),
        // Cài từ dòng lệnh, không có cửa sổ: thêm bàn phím ngay ở đây.
        run(
            "Enable",
            GO_ON,
            "--msi enable",
            &format!("{INSTALLING} AND NOT PHIMMOC_UI AND NOT HIDEWINDOWSKEYBOARDS"),
            6660,
        ),
        run(
            "EnableAndHide",
            GO_ON,
            "--msi enable hide",
            &format!("{INSTALLING} AND NOT PHIMMOC_UI AND HIDEWINDOWSKEYBOARDS"),
            6661,
        ),
        // Gỡ: trả bàn phím trước, lúc DLL còn đăng ký.
        run("UndoLeave", undo, "--msi come-back", REMOVING, 1810),
        run("Leave", user, "--msi leave", REMOVING, 1820),
        run("UndoRemove", undo | AS_SYSTEM, "--msi add", REMOVING, 1830),
        run("Remove", user | AS_SYSTEM, "--msi remove", REMOVING, 1840),
        // Ngay trước lúc xoá tệp: sau đó không còn gì có thể làm việc gỡ quay lại.
        run(
            "ForgetAsking",
            user,
            "--msi forget ask",
            &format!("{REMOVING} AND {asking}"),
            3410,
        ),
        run(
            "ForgetButKeep",
            user,
            "--msi forget keep",
            &format!("{REMOVING} AND KEEPSETTINGS"),
            3420,
        ),
        run(
            "Forget",
            user,
            "--msi forget",
            &format!("{REMOVING} AND NOT KEEPSETTINGS AND NOT ({asking})"),
            3430,
        ),
    ]
}

/// Những bước có ở cả hai trình tự (có cửa sổ và không).
fn common_steps() -> Vec<Step> {
    vec![
        Step {
            name: "StopNewerInstalled",
            kind: STOP,
            source: "",
            target: "Máy đang có bản Phím Mộc mới hơn. Muốn quay về bản này thì gỡ bản mới trong Settings → Apps → Installed apps rồi cài lại; khi gỡ, chọn giữ lại gõ tắt và cài đặt.",
            condition: "NEWERFOUND AND NOT Installed".into(),
            at: 210,
        },
        // Chạy lại đúng bộ cài này: chép lại tệp, đăng ký lại.
        Step {
            name: "RepairAll",
            kind: SET,
            source: "REINSTALL",
            target: "ALL",
            condition: "Installed AND NOT REMOVE AND NOT REINSTALL".into(),
            at: 220,
        },
        Step {
            name: "SetInstallLocation",
            kind: SET,
            source: "ARPINSTALLLOCATION",
            target: "[PhimMocDir]",
            condition: INSTALLING.into(),
            at: 1010,
        },
    ]
}

/// Mở bộ cài bằng cách bấm đúp: Windows hiện cửa sổ tiến độ của nó, xong thì hiện trang của Phím Mộc. Trình tự này
/// chạy bằng chính tài khoản của người dùng, không có quyền quản trị.
fn window_steps() -> Vec<Step> {
    vec![
        Step {
            name: "MarkWindow",
            kind: SET,
            source: "PHIMMOC_UI",
            target: "1",
            condition: String::new(),
            at: 230,
        },
        // Bước này mở trang cuối rồi về ngay. Nhờ Windows Installer mở mà không chờ (kiểu 192) thì trên Windows
        // Server 2022 và Windows 11 ARM không có gì hiện ra, chỉ có lỗi 1631 trong nhật ký.
        run("Welcome", GO_ON, "--msi welcome", INSTALLING, 1310),
    ]
}

const SEARCH: [(&str, i32); 6] = [
    ("AppSearch", 50),
    ("LaunchConditions", 100),
    ("FindRelatedProducts", 200),
    ("CostInitialize", 800),
    ("FileCost", 900),
    ("CostFinalize", 1000),
];
/// Bước chuẩn nhưng không bao giờ chạy: nó liệt kê mọi ứng dụng đang mở (ứng dụng nào cũng nạp bộ gõ) rồi đứng lại
/// đòi đóng chúng. Bỏ qua nó thì Windows vẫn thay được DLL đang dùng: tệp cũ dời sang chỗ khác, xoá khi khởi động
/// lại. Vẫn phải có tên trong bảng, không thì bộ quy tắc ICE coi cả trình tự là sai chỗ.
const NEVER: [(&str, i32); 1] = [("InstallValidate", 1400)];
const EXECUTE: [(&str, i32); 15] = [
    ("InstallInitialize", 1500),
    ("ProcessComponents", 1600),
    ("UnpublishFeatures", 1800),
    ("RemoveRegistryValues", 2600),
    ("RemoveShortcuts", 3200),
    ("RemoveFiles", 3500),
    ("InstallFiles", 4000),
    ("CreateShortcuts", 4500),
    ("WriteRegistryValues", 5000),
    ("RegisterUser", 6000),
    ("RegisterProduct", 6100),
    ("PublishFeatures", 6300),
    ("PublishProduct", 6400),
    ("InstallFinalize", 6600),
    // Sau khi bản mới đã xong: gỡ bản cũ chỉ bỏ những gì bản mới không còn dùng.
    ("RemoveExistingProducts", 6650),
];

struct Packed<'a> {
    id: &'static str,
    part: &'static Part,
    name: &'static str,
    bytes: &'a [u8],
}

fn files(payload: &Payload) -> Vec<Packed<'_>> {
    let file = |part: &'static Part, id, name, bytes| Packed {
        id,
        part,
        name,
        bytes,
    };
    let mut all = vec![
        file(
            &SETTINGS,
            SETTINGS.key,
            "PMSET.EXE|phimmoc-settings.exe",
            payload.settings.as_slice(),
        ),
        file(&X64, X64.key, STANDARD_DLL, &payload.x64),
        file(&X86, X86.key, STANDARD_DLL, &payload.x86),
    ];
    if let Some((arm64, forwarder)) = &payload.arm64 {
        all.extend([
            file(&ARM64, "arm64.dll", "PMARM64.DLL|phimmoc_arm64.dll", arm64),
            file(
                &ARM64,
                "arm64_x64.dll",
                "PMX64.DLL|phimmoc_x64.dll",
                &payload.x64,
            ),
            file(&ARM64, ARM64.key, STANDARD_DLL, forwarder),
        ]);
    }
    all
}

/// Số phiên bản ghi trong tài nguyên của DLL hay EXE (`VS_FIXEDFILEINFO`).
pub(crate) fn file_version(bytes: &[u8]) -> Option<String> {
    const MARK: [u8; 8] = [0xbd, 0x04, 0xef, 0xfe, 0, 0, 1, 0];
    let start = bytes.windows(MARK.len()).position(|w| w == MARK)?;
    let word = |at: usize| -> Option<u16> {
        let at = start + at;
        Some(u16::from_le_bytes([*bytes.get(at)?, *bytes.get(at + 1)?]))
    };
    Some(format!(
        "{}.{}.{}.{}",
        word(10)?,
        word(8)?,
        word(14)?,
        word(12)?
    ))
}

/// Cột theo lối viết quen thuộc của Windows Installer: `*` khoá chính, `s`/`l` chữ (`l` dịch được), `i` số, `v` dữ liệu;
/// viết hoa là được để trống.
fn column(text: &str) -> Column {
    let (name, kind) = text.split_once(':').unwrap_or((text, "s72"));
    let (name, key) = match name.strip_prefix('*') {
        Some(name) => (name, true),
        None => (name, false),
    };
    let (letter, size) = kind.split_at(1);
    let size: usize = size.parse().unwrap_or(0);
    let mut column = Column::build(name);
    if key {
        column = column.primary_key();
    }
    if letter.chars().all(char::is_uppercase) {
        column = column.nullable();
    }
    match letter.to_ascii_lowercase().as_str() {
        "i" if size == 2 => column.int16(),
        "i" => column.int32(),
        "v" => column.category(Category::Binary).binary(),
        "l" => column.localizable().string(size),
        _ => column.string(size),
    }
}

struct Maker<F> {
    msi: Package<F>,
}

impl<F: Read + Write + Seek> Maker<F> {
    fn table(&mut self, name: &str, columns: &str, rows: Vec<Vec<Value>>) -> io::Result<()> {
        let columns = columns.split_whitespace().map(column).collect();
        self.msi.create_table(name, columns)?;
        if rows.is_empty() {
            return Ok(());
        }
        self.msi.insert_rows(Insert::into(name).rows(rows))
    }

    fn stream(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
        self.msi.write_stream(name)?.write_all(bytes)
    }
}

/// Chữ rỗng là ô trống.
fn s(text: &str) -> Value {
    if text.is_empty() {
        Value::Null
    } else {
        Value::Str(text.into())
    }
}

fn n(number: i32) -> Value {
    Value::Int(number)
}

pub(crate) fn build<F: Read + Write + Seek>(
    payload: &Payload,
    version: &str,
    out: F,
) -> io::Result<F> {
    let files = files(payload);
    // Cùng nội dung thì cùng mã, khác một byte là bộ cài khác: cài đè được cả khi số phiên bản chưa đổi.
    let mut all = version.as_bytes().to_vec();
    for file in &files {
        all.extend(file.id.as_bytes());
        all.extend(Uuid::new_v5(&Uuid::NAMESPACE_OID, file.bytes).as_bytes());
    }
    for step in steps().iter().chain(&common_steps()).chain(&window_steps()) {
        all.extend(
            format!(
                "{}{}{}{}{}",
                step.name, step.kind, step.target, step.condition, step.at
            )
            .bytes(),
        );
    }
    let family = Uuid::new_v5(&Uuid::NAMESPACE_OID, UPGRADE_CODE.as_bytes());
    let product = Uuid::new_v5(&family, &all);
    let package = Uuid::new_v5(&product, b"package");

    let mut msi = Package::create(PackageType::Installer, out)?;
    msi.set_database_codepage(CodePage::Utf8);
    let summary = msi.summary_info_mut();
    // Phần tóm tắt không nhận UTF-8, nên viết không dấu. Tên có dấu nằm ở bảng Property.
    summary.set_codepage(CodePage::Windows1252);
    summary.set_title("Installation Database");
    summary.set_subject("Phim Moc");
    summary.set_author("Mai My Toan");
    summary.set_keywords(&["Installer".to_string()]);
    summary.set_arch("x64");
    summary.set_languages(&[LanguageId::from_tag("vi-VN")]);
    summary.set_uuid(package);
    summary.set_creating_application("phimmoc-msi");
    // Windows Installer 5.0, có từ Windows 7.
    summary.set_page_count(500);
    // Tên tệp dài, các tệp nằm trong cabinet.
    summary.set_word_count(2);
    summary.set_doc_security(2);

    let mut maker = Maker { msi };
    properties(&mut maker, product, version)?;
    places(&mut maker, payload.arm64.is_some())?;
    contents(&mut maker, &files)?;
    registry(&mut maker, payload.arm64.is_some())?;
    shortcuts(&mut maker, payload)?;
    conditions(&mut maker, version, payload.arm64.is_some())?;
    sequences(&mut maker)?;
    maker.msi.into_inner()
}

fn properties<F: Read + Write + Seek>(
    maker: &mut Maker<F>,
    product: Uuid,
    version: &str,
) -> io::Result<()> {
    let product = format!("{{{}}}", product.to_string().to_uppercase());
    let language = VIETNAMESE.to_string();
    let rows = [
        ("ProductName", NAME),
        ("ProductCode", product.as_str()),
        ("ProductVersion", version),
        ("ProductLanguage", language.as_str()),
        ("Manufacturer", MAKER),
        ("UpgradeCode", UPGRADE_CODE),
        ("ALLUSERS", "1"),
        ("ARPPRODUCTICON", "phimmoc.ico"),
        ("ARPNOMODIFY", "1"),
        ("ARPNOREPAIR", "1"),
        // Chép đè mọi tệp, ghi lại mọi khoá, kể cả khi số phiên bản không đổi.
        ("REINSTALLMODE", "amus"),
        // Ứng dụng đang mở giữ DLL cũ, mở lại thì dùng DLL mới: không đóng ứng dụng nào, không tự khởi động lại máy.
        ("MSIRESTARTMANAGERCONTROL", "Disable"),
        ("REBOOT", "ReallySuppress"),
        (
            "SecureCustomProperties",
            "OLDERFOUND;NEWERFOUND;PHIMMOC_ARCH;PHIMMOC_WINDOWS;PHIMMOC_UI;KEEPSETTINGS;HIDEWINDOWSKEYBOARDS",
        ),
    ];
    let rows = rows.iter().map(|(k, v)| vec![s(k), s(v)]).collect();
    maker.table("Property", "*Property:s72 Value:l0", rows)?;
    maker.table(
        "Error",
        "*Error:i2 Message:L255",
        vec![
            // Bước của Phím Mộc hỏng.
            vec![n(1722), s("Windows không đăng ký được bộ gõ Phím Mộc. Mọi thứ được trả lại như trước khi cài. Hãy khởi động lại máy rồi cài lại. ([2], [3])")],
        ],
    )
}

fn places<F: Read + Write + Seek>(maker: &mut Maker<F>, arm64: bool) -> io::Result<()> {
    let dirs = [
        ("TARGETDIR", "", "SourceDir"),
        ("ProgramFiles64Folder", "TARGETDIR", "."),
        ("ProgramMenuFolder", "TARGETDIR", "."),
        ("PhimMocDir", "ProgramFiles64Folder", "PhimMoc"),
        ("X64Dir", "PhimMocDir", "x64"),
        ("X86Dir", "PhimMocDir", "x86"),
        ("Arm64Dir", "PhimMocDir", "arm64"),
    ];
    maker.table(
        "Directory",
        "*Directory:s72 Directory_Parent:S72 DefaultDir:l255",
        dirs.iter()
            .map(|(a, b, c)| vec![s(a), s(b), s(c)])
            .collect(),
    )?;
    let parts = parts(arm64);
    maker.table(
        "Component",
        "*Component:s72 ComponentId:S38 Directory_:s72 Attributes:i2 Condition:S255 KeyPath:S72",
        parts
            .iter()
            .map(|p| {
                vec![
                    s(p.name),
                    s(p.id),
                    s(p.dir),
                    n(p.attributes),
                    s(p.condition),
                    s(p.key),
                ]
            })
            .collect(),
    )?;
    maker.table(
        "Feature",
        "*Feature:s38 Feature_Parent:S38 Title:L64 Description:L255 Display:I2 Level:i2 Directory_:S72 Attributes:i2",
        // 8 + 16: không "quảng cáo" (cài khi cần), không cho bỏ chọn.
        vec![vec![s("PhimMoc"), s(""), s(NAME), s(""), n(1), n(1), s(""), n(24)]],
    )?;
    maker.table(
        "FeatureComponents",
        "*Feature_:s38 *Component_:s72",
        parts
            .iter()
            .map(|p| vec![s("PhimMoc"), s(p.name)])
            .collect(),
    )
}

fn parts(arm64: bool) -> Vec<&'static Part> {
    let mut parts = vec![&SETTINGS, &X64, &X86, &X86_CLASS];
    if arm64 {
        parts.push(&ARM64);
    }
    parts
}

fn contents<F: Read + Write + Seek>(maker: &mut Maker<F>, files: &[Packed<'_>]) -> io::Result<()> {
    let language = VIETNAMESE.to_string();
    let too_big = |_| io::Error::other("tệp quá lớn");
    let mut rows = Vec::new();
    for (i, file) in files.iter().enumerate() {
        let version = file_version(file.bytes).unwrap_or_default();
        rows.push(vec![
            s(file.id),
            s(file.part.name),
            s(file.name),
            n(i32::try_from(file.bytes.len()).map_err(too_big)?),
            s(&version),
            s(if version.is_empty() { "" } else { &language }),
            // Thiếu tệp này thì coi như cài hỏng.
            n(512),
            n(i as i32 + 1),
        ]);
    }
    let last = n(rows.len() as i32);
    maker.table(
        "File",
        "*File:s72 Component_:s72 FileName:l255 FileSize:i4 Version:S72 Language:S20 Attributes:I2 Sequence:i4",
        rows,
    )?;
    maker.table(
        "Media",
        "*DiskId:i2 LastSequence:i4 DiskPrompt:L64 Cabinet:S255 VolumeLabel:S32 Source:S72",
        vec![vec![
            n(1),
            last,
            s(""),
            s(&format!("#{CABINET}")),
            s(""),
            s(""),
        ]],
    )?;

    let mut cabinet = cab::CabinetBuilder::new();
    let folder = cabinet.add_folder(cab::CompressionType::None);
    for file in files {
        folder.add_file(file.id);
    }
    let mut writer = cabinet.build(io::Cursor::new(Vec::new()))?;
    let mut left = files.iter();
    while let Some(mut target) = writer.next_file()? {
        if let Some(file) = left.next() {
            target.write_all(file.bytes)?;
        }
    }
    maker.stream(CABINET, writer.finish()?.get_ref())?;

    // Dọn đồ của bộ cài .exe (tới bản 2.3.0). Số 1: lúc cài; 3: cả lúc cài lẫn lúc gỡ.
    let has_arm64 = files.iter().any(|f| f.part.name == ARM64.name);
    let old = "OLD~1.OLD|*.old-*";
    let mut rows = vec![
        (
            "OldSetup",
            &SETTINGS,
            "PMSETUP.EXE|phimmoc-setup.exe",
            "PhimMocDir",
            1,
        ),
        ("OldInRoot", &SETTINGS, old, "PhimMocDir", 3),
        ("OldInX64", &X64, old, "X64Dir", 3),
        ("OldInX86", &X86, old, "X86Dir", 3),
        // Không ghi tên tệp: bỏ thư mục nếu đã trống. 2: lúc gỡ. Thư mục có sẵn từ bộ cài .exe thì Windows không tự bỏ.
        ("X64Folder", &X64, "", "X64Dir", 2),
        ("X86Folder", &X86, "", "X86Dir", 2),
        ("RootFolder", &SETTINGS, "", "PhimMocDir", 2),
    ];
    if has_arm64 {
        rows.extend([
            ("OldInArm64", &ARM64, old, "Arm64Dir", 3),
            ("Arm64Folder", &ARM64, "", "Arm64Dir", 2),
            // Bản tới 2.2.1 trên máy ARM64 chỉ có phần x64.
            ("X64OnArm64", &ARM64, STANDARD_DLL, "X64Dir", 1),
            ("X64DirOnArm64", &ARM64, "", "X64Dir", 1),
        ]);
    }
    maker.table(
        "RemoveFile",
        "*FileKey:s72 Component_:s72 FileName:L255 DirProperty:s72 InstallMode:i2",
        rows.iter()
            .map(|(id, part, name, dir, mode)| vec![s(id), s(part.name), s(name), s(dir), n(*mode)])
            .collect(),
    )
}

/// HKEY_LOCAL_MACHINE trong các bảng của Windows Installer.
const MACHINE: i32 = 2;

/// Khai báo DLL với Windows, như `register` trong `crates/tsf`. Phần của TSF thì phải qua hàm của Windows, không ghi
/// thẳng được.
fn registry<F: Read + Write + Seek>(maker: &mut Maker<F>, arm64: bool) -> io::Result<()> {
    let class = format!(r"SOFTWARE\Classes\CLSID\{CLSID}");
    let server = format!(r"{class}\InprocServer32");
    let mut rows = Vec::new();
    let mut classes = vec![
        (&X64, X64.key, ["ClassX64", "ClassX64Dll", "ClassX64Model"]),
        (
            &X86_CLASS,
            X86.key,
            ["ClassX86", "ClassX86Dll", "ClassX86Model"],
        ),
    ];
    if arm64 {
        classes.push((
            &ARM64,
            ARM64.key,
            ["ClassArm64", "ClassArm64Dll", "ClassArm64Model"],
        ));
    }
    for (part, file, [name, dll, model]) in classes {
        let mut row = |id, key: &str, value, text: &str| {
            rows.push(vec![
                s(id),
                n(MACHINE),
                s(key),
                s(value),
                s(text),
                s(part.name),
            ]);
        };
        row(name, &class, "", NAME);
        row(dll, &server, "", &format!("[#{file}]"));
        row(model, &server, "ThreadingModel", "Apartment");
    }
    // Dấu "-": xoá cả khoá khi gỡ. Lưới đỡ cho trường hợp phimmoc-settings.exe đã mất, không tự gỡ đăng ký được.
    rows.push(vec![
        s("TextServiceKey"),
        n(MACHINE),
        s(&format!(r"SOFTWARE\Microsoft\CTF\TIP\{CLSID}")),
        s("-"),
        s(""),
        s(SETTINGS.name),
    ]);
    maker.table(
        "Registry",
        "*Registry:s72 Root:i2 Key:l255 Name:L255 Value:L0 Component_:s72",
        rows,
    )?;
    maker.table(
        "RemoveRegistry",
        "*RemoveRegistry:s72 Root:i2 Key:l255 Name:L255 Component_:s72",
        vec![vec![
            s("OldUninstallEntry"),
            n(MACHINE),
            s(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\PhimMoc"),
            s("-"),
            s(SETTINGS.name),
        ]],
    )
}

fn shortcuts<F: Read + Write + Seek>(maker: &mut Maker<F>, payload: &Payload) -> io::Result<()> {
    // Ctrl (2) + Alt (4) + G.
    let hotkey = n(0x0600 | i32::from(b'G'));
    let row = |id, name, args, about, key, icon| {
        vec![
            s(id),
            s("ProgramMenuFolder"),
            s(name),
            s(SETTINGS.name),
            s("[#settings.exe]"),
            s(args),
            s(about),
            key,
            s(icon),
            n(0),
            n(1),
            s("PhimMocDir"),
        ]
    };
    maker.table(
        "Shortcut",
        "*Shortcut:s72 Directory_:s72 Name:l128 Component_:s72 Target:s72 Arguments:S255 Description:L255 Hotkey:I2 Icon_:S72 IconIndex:I2 ShowCmd:I2 WkDir:S72",
        vec![
            row(
                "SettingsLink",
                "PMCAIDAT|Cài đặt Phím Mộc",
                "",
                "Kiểu gõ, gõ tắt, V/E của từng ứng dụng",
                Value::Null,
                "phimmoc.ico",
            ),
            row(
                "QuickLink",
                "PMGOVAN|Ô gõ nhanh Phím Mộc",
                "--quick",
                "Gõ tiếng Việt rồi gửi vào game hay phần mềm không nhận bộ gõ",
                hotkey,
                "go_nhanh.ico",
            ),
        ],
    )?;
    let icons = [
        ("phimmoc.ico", &payload.icon),
        ("go_nhanh.ico", &payload.quick_icon),
    ];
    maker.table(
        "Icon",
        "*Name:s72 Data:v0",
        icons
            .iter()
            .map(|(name, _)| vec![s(name), Value::Binary])
            .collect(),
    )?;
    for (name, bytes) in icons {
        maker.stream(&format!("Icon.{name}"), bytes)?;
    }
    Ok(())
}

fn conditions<F: Read + Write + Seek>(
    maker: &mut Maker<F>,
    version: &str,
    arm64: bool,
) -> io::Result<()> {
    // 2: giá trị registry; 16: phần 64-bit.
    let searches = [
        (
            "PHIMMOC_ARCH",
            "SearchArch",
            r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment",
            "PROCESSOR_ARCHITECTURE",
        ),
        // Chỉ có từ Windows 10. VersionNT thì dừng ở 6.3 với mọi bản sau.
        (
            "PHIMMOC_WINDOWS",
            "SearchWindows",
            r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
            "CurrentMajorVersionNumber",
        ),
    ];
    maker.table(
        "AppSearch",
        "*Property:s72 *Signature_:s72",
        searches.iter().map(|r| vec![s(r.0), s(r.1)]).collect(),
    )?;
    maker.table(
        "RegLocator",
        "*Signature_:s72 Root:i2 Key:s255 Name:S255 Type:I2",
        searches
            .iter()
            .map(|r| vec![s(r.1), n(MACHINE), s(r.2), s(r.3), n(2 | 16)])
            .collect(),
    )?;
    // Tìm theo registry thì bảng này trống, nhưng Windows vẫn đòi nó phải có (lỗi 2228).
    maker.table(
        "Signature",
        "*Signature:s72 FileName:s255 MinVersion:S20 MaxVersion:S20 MinSize:I4 MaxSize:I4 MinDate:I4 MaxDate:I4 Languages:S255",
        vec![],
    )?;
    let mut rows = vec![vec![
        s("Installed OR (VersionNT64 AND PHIMMOC_WINDOWS)"),
        s("Phím Mộc cần Windows 10 hoặc 11, bản 64-bit."),
    ]];
    if !arm64 {
        rows.push(vec![
            s(&format!("Installed OR {NOT_ON_ARM64}")),
            s("Bộ cài này không có phần cho máy ARM64."),
        ]);
    }
    maker.table("LaunchCondition", "*Condition:s255 Description:l255", rows)?;
    maker.table(
        "Upgrade",
        "*UpgradeCode:s38 *VersionMin:S20 *VersionMax:S20 *Language:S255 *Attributes:i4 Remove:S255 ActionProperty:s72",
        vec![
            // 512: kể cả đúng phiên bản này (bộ cài dựng lại). 1: chuyển trạng thái các phần sang bản mới.
            vec![s(UPGRADE_CODE), s(""), s(version), s(""), n(512 | 1), s(""), s("OLDERFOUND")],
            // 2: chỉ tìm, không gỡ.
            vec![s(UPGRADE_CODE), s(version), s(""), s(""), n(2), s(""), s("NEWERFOUND")],
        ],
    )
}

fn sequences<F: Read + Write + Seek>(maker: &mut Maker<F>) -> io::Result<()> {
    let (own, common, window) = (steps(), common_steps(), window_steps());
    let all = own.iter().chain(&common).chain(&window);
    maker.table(
        "CustomAction",
        "*Action:s72 Type:i2 Source:S72 Target:S255 ExtendedType:I4",
        all.map(|x| vec![s(x.name), n(x.kind), s(x.source), s(x.target), Value::Null])
            .collect(),
    )?;
    let only_if = |steps: &[(&str, i32)], condition: &str| -> Vec<Vec<Value>> {
        steps
            .iter()
            .map(|(name, at)| vec![s(name), s(condition), n(*at)])
            .collect()
    };
    let standard = |steps| only_if(steps, "");
    let ours = |steps: &[Step]| -> Vec<Vec<Value>> {
        steps
            .iter()
            .map(|x| vec![s(x.name), s(&x.condition), n(x.at)])
            .collect()
    };
    let columns = "*Action:s72 Condition:S255 Sequence:I2";
    let execute = [
        standard(&SEARCH),
        standard(&EXECUTE),
        only_if(&NEVER, "0"),
        ours(&common),
        ours(&own),
    ];
    maker.table("InstallExecuteSequence", columns, execute.concat())?;
    let window = [
        standard(&SEARCH),
        standard(&[("ExecuteAction", 1300)]),
        ours(&common),
        ours(&window),
    ];
    maker.table("InstallUISequence", columns, window.concat())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::io::Cursor;

    fn payload() -> Payload {
        Payload {
            settings: b"settings".to_vec(),
            x64: b"x64".to_vec(),
            x86: b"x86".to_vec(),
            arm64: Some((b"arm64".to_vec(), b"arm64x".to_vec())),
            icon: b"icon".to_vec(),
            quick_icon: b"quick".to_vec(),
        }
    }

    type Made = Package<Cursor<Vec<u8>>>;

    fn made(payload: &Payload, version: &str) -> Made {
        let out = build(payload, version, Cursor::new(Vec::new())).unwrap();
        Package::open(out).unwrap()
    }

    fn rows(msi: &mut Made, table: &str) -> Vec<Vec<Value>> {
        let rows = msi.select_rows(msi::Select::table(table)).unwrap();
        rows.map(|row| (0..row.len()).map(|i| row[i].clone()).collect())
            .collect()
    }

    fn property(msi: &mut Made, name: &str) -> String {
        let all = rows(msi, "Property");
        let row = all.iter().find(|r| r[0].as_str() == Some(name)).unwrap();
        row[1].as_str().unwrap().to_string()
    }

    #[test]
    fn files_come_back_unchanged_from_the_cabinet() {
        let payload = payload();
        let mut msi = made(&payload, "2.3.0");
        let mut bytes = Vec::new();
        msi.read_stream(CABINET)
            .unwrap()
            .read_to_end(&mut bytes)
            .unwrap();
        let mut cabinet = cab::Cabinet::new(Cursor::new(bytes)).unwrap();
        for file in files(&payload) {
            let mut out = Vec::new();
            cabinet
                .read_file(file.id)
                .unwrap()
                .read_to_end(&mut out)
                .unwrap();
            assert_eq!(out, file.bytes, "{}", file.id);
        }
    }

    #[test]
    fn the_product_code_follows_the_contents() {
        let code = |p: &Payload, v| property(&mut made(p, v), "ProductCode");
        let mut other = payload();
        other.x86.push(0);
        assert_eq!(code(&payload(), "2.3.0"), code(&payload(), "2.3.0"));
        assert_ne!(code(&payload(), "2.3.0"), code(&payload(), "2.3.1"));
        assert_ne!(code(&payload(), "2.3.0"), code(&other, "2.3.0"));
        assert_eq!(
            property(&mut made(&other, "9.0.0"), "UpgradeCode"),
            UPGRADE_CODE
        );
    }

    /// Tên trỏ từ bảng này sang bảng kia đều có thật, mỗi bước một số thứ tự riêng.
    #[test]
    fn tables_agree_with_each_other() {
        let mut msi = made(&payload(), "2.3.0");
        let mut keys = |table: &str| -> HashSet<String> {
            let rows = rows(&mut msi, table);
            rows.iter().map(|r| r[0].as_str().unwrap().into()).collect()
        };
        let (components, dirs) = (keys("Component"), keys("Directory"));
        let (files, values) = (keys("File"), keys("Registry"));
        let (icons, actions) = (keys("Icon"), keys("CustomAction"));
        let has = |set: &HashSet<String>, value: &Value| match value.as_str() {
            Some(text) => assert!(set.contains(text), "{text}"),
            None => panic!("trống"),
        };
        for row in rows(&mut msi, "Component") {
            has(&dirs, &row[2]);
            let by_registry = row[3].as_int().unwrap() & BY_REGISTRY != 0;
            has(if by_registry { &values } else { &files }, &row[5]);
        }
        for (table, at) in [
            ("File", 1),
            ("Registry", 5),
            ("RemoveRegistry", 4),
            ("RemoveFile", 1),
            ("Shortcut", 3),
            ("FeatureComponents", 1),
        ] {
            for row in rows(&mut msi, table) {
                has(&components, &row[at]);
            }
        }
        for row in rows(&mut msi, "RemoveFile") {
            has(&dirs, &row[3]);
        }
        for row in rows(&mut msi, "Shortcut") {
            has(&icons, &row[8]);
        }
        let mut used = HashSet::new();
        for table in ["InstallExecuteSequence", "InstallUISequence"] {
            let mut numbers = HashSet::new();
            for row in rows(&mut msi, table) {
                assert!(numbers.insert(row[2].as_int()), "{table}: {:?}", row[0]);
                used.insert(row[0].as_str().unwrap().to_string());
            }
        }
        assert!(actions.is_subset(&used));
        // Xem ghi chú ở NEVER.
        for row in rows(&mut msi, "InstallExecuteSequence") {
            if row[0].as_str() == Some("InstallValidate") {
                assert_eq!(row[1].as_str(), Some("0"));
            }
        }
    }

    /// Nhớ phím nóng trước khi Windows Installer ghi lại mục trong menu Start, rồi mới đặt lại; cả hai bước phải sau
    /// lúc chép `phimmoc-settings.exe`, vì chính nó làm việc này.
    #[test]
    fn the_hotkey_is_kept_around_the_shortcut_step() {
        let mut msi = made(&payload(), "2.3.0");
        let rows = rows(&mut msi, "InstallExecuteSequence");
        let at = |name: &str| {
            let row = rows.iter().find(|r| r[0].as_str() == Some(name)).unwrap();
            row[2].as_int().unwrap()
        };
        let order = [
            "InstallFiles",
            "KeepHotkey",
            "CreateShortcuts",
            "GiveHotkeyBack",
        ]
        .map(at);
        assert!(order.is_sorted(), "{order:?}");
    }

    /// Bản mới phải nhận ra đồ của bản cũ. Đổi các mã này là nâng cấp sẽ gỡ nhầm phần vừa cài.
    #[test]
    fn identities_never_change() {
        let ids: Vec<&str> = parts(true).iter().map(|p| p.id).collect();
        assert_eq!(
            ids,
            [
                "{AC7DA889-D7F6-4635-9283-AF8BC032C005}",
                "{F70FC4DE-6854-44CC-827F-E628BCABC417}",
                "{890E3470-E051-4BE3-A9F4-00F04AF69DFC}",
                "{3D284DAD-8B6E-4D6E-9DFE-38C873C96077}",
                "{38FDED22-3FF1-4D95-A409-342C9ABA2BBC}",
            ]
        );
        assert_eq!(UPGRADE_CODE, "{D657D827-82A5-4F33-8AAF-38BD7B24AFC1}");
    }

    #[test]
    fn names_match_the_text_service() {
        let source = include_str!("../../../crates/tsf/src/lib.rs");
        let number = CLSID
            .trim_matches(['{', '}'])
            .to_lowercase()
            .replace('-', "_");
        // Trong mã nguồn, mười hai chữ số cuối liền một khối như ở đây.
        assert!(source.contains(&format!(
            "CLSID_PHIMMOC: GUID = GUID::from_u128(0x{number});"
        )));
        assert!(source.contains(&format!("DISPLAY_NAME: &str = \"{NAME}\";")));
    }

    #[test]
    fn a_package_without_arm64_refuses_such_machines() {
        let mut msi = made(
            &Payload {
                arm64: None,
                ..payload()
            },
            "2.3.0",
        );
        assert_eq!(rows(&mut msi, "LaunchCondition").len(), 2);
        assert_eq!(
            rows(&mut made(&payload(), "2.3.0"), "LaunchCondition").len(),
            1
        );
    }

    #[test]
    fn versions_are_read_from_the_file() {
        let mut bytes = b"....".to_vec();
        bytes.extend([0xbd, 0x04, 0xef, 0xfe, 0, 0, 1, 0]);
        bytes.extend([3, 0, 2, 0, 1, 0, 4, 0]);
        assert_eq!(file_version(&bytes).as_deref(), Some("2.3.4.1"));
        assert_eq!(file_version(b"khong"), None);
    }
}
