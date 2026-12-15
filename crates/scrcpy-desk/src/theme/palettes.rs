//! 内置的 16 套配色（移植自上游的主题文件，深浅各 8 套）。
//!
//! 每套只写基本颜色 [`Tokens`]，其余层次由 [`super::Palette::build`] 按同一套规则算出来：
//! 各主题的层次和对比度一致，换主题只换色相。两张卡片（侧栏、编辑区）在所有主题里是同一个
//! 颜色；窗框（四周的留白、状态栏）由各主题的 `frame` 决定，比卡片深一档或浅一档。

use super::{Color, Palette, Tokens};

pub(super) const fn hex(rgb: u32) -> Color {
    Color::hex(rgb)
}

// ---------------------------------------------------------------------------
// 晴昼 / 宣纸 / 夜航 / 远山：为长时间写代码设计的两深两浅四套配色，也是默认的主题（深色
//「夜航」、浅色「晴昼」）。
//
// 取色按可测量的对比度约束：底色不用纯黑纯白；正文至少 7:1（WCAG AAA），次要文字与注释至少
// 4.5:1，其余语法色至少 6:1，强调色底上的文字至少 4.5:1。语法色按 `OKLCH` 取相同的明度和彩度，
// 只在色相上拉开距离，色相感知较弱的用户仍能靠明度区分；Git 新增用偏青的绿、删除用偏橙的红，
// 冲突用品红。
// ---------------------------------------------------------------------------

/// 「夜航」：默认的深色主题，蓝灰炭底。
///
/// 橙色关键字、浅蓝函数、青色类型、海绿字符串、兰紫数字、浅金装饰器、粉色属性名；底色不用纯黑，
/// 避免长时间阅读时纯黑底与亮字之间的强对比。
pub static NIGHT: Palette = Palette::build(NIGHT_TOKENS);

pub(super) const NIGHT_TOKENS: Tokens = Tokens {
    dark: true,
    frame: hex(0x15171C),
    card: hex(0x1B1E24),
    popup: hex(0x23272E),
    text: hex(0xD4D8DF),
    text_muted: hex(0x959CA8),
    text_dim: hex(0x656C78),
    accent: hex(0x78AEF2),
    accent_fill: hex(0x3D6FC4),
    selection: hex(0x2C4468),
    gutter: [hex(0x4E5562), hex(0xA9B0BC)],
    error: hex(0xF07F7F),
    warning: hex(0xE2BA6A),
    git: [hex(0x72A7EC), hex(0x5FBFA0), hex(0xEB7F6C), hex(0xD898E0)],
    tinted_tab: true,
    syntax: [
        hex(0xD4D8DF),
        hex(0xD7915C),
        hex(0x6DDAD6),
        hex(0x75B18B),
        hex(0xC28EC4),
        hex(0x7F8796),
        hex(0x6FB7F0),
        hex(0xE4CF7A),
        hex(0xF9AEB9),
        hex(0x78AEF2),
    ],
    ansi: [
        hex(0x2A2E36),
        hex(0xEC7A7A),
        hex(0x8EC48A),
        hex(0xDDBB6E),
        hex(0x6FA6EE),
        hex(0xC890D0),
        hex(0x5FC6C2),
        hex(0xC9CED6),
        hex(0x6B7280),
        hex(0xF59A98),
        hex(0xA6D6A0),
        hex(0xEBCD88),
        hex(0x91BCF5),
        hex(0xDAAAE0),
        hex(0x80DAD6),
        hex(0xEEF0F4),
    ],
};

/// 「远山」：「夜航」的柔和版，底色亮一档的岩灰、正文稍暗，明暗反差小，适合白天开灯的
/// 房间；色相和「夜航」一一对应。
pub static RIDGE: Palette = Palette::build(RIDGE_TOKENS);

pub(super) const RIDGE_TOKENS: Tokens = Tokens {
    dark: true,
    frame: hex(0x1E2127),
    card: hex(0x252930),
    popup: hex(0x2C3038),
    text: hex(0xCED3DB),
    text_muted: hex(0x99A0AC),
    text_dim: hex(0x6C7380),
    accent: hex(0x7DB2F2),
    accent_fill: hex(0x4472C2),
    selection: hex(0x35496B),
    gutter: [hex(0x575E6B), hex(0xADB4BF)],
    error: hex(0xF08585),
    warning: hex(0xE2BD70),
    git: [hex(0x78ABEC), hex(0x66C2A5), hex(0xEC8573), hex(0xDA9DE2)],
    tinted_tab: true,
    syntax: [
        hex(0xCED3DB),
        hex(0xDB9763),
        hex(0x72DCD8),
        hex(0x7DB892),
        hex(0xC895CA),
        hex(0x8A92A0),
        hex(0x76BCF2),
        hex(0xE6D282),
        hex(0xF9B3BE),
        hex(0x9ECBFF),
    ],
    ansi: [
        hex(0x343943),
        hex(0xEE8080),
        hex(0x93C88F),
        hex(0xDFBF74),
        hex(0x76ABEE),
        hex(0xCC96D4),
        hex(0x66CAC6),
        hex(0xCED3DB),
        hex(0x767D8A),
        hex(0xF6A09E),
        hex(0xABD9A5),
        hex(0xECD08E),
        hex(0x97C0F5),
        hex(0xDCAFE2),
        hex(0x86DCD8),
        hex(0xF0F2F5),
    ],
};

/// 「晴昼」：默认的浅色主题，略带灰的白底。
///
/// 砖红关键字、蓝色函数、钢青类型、深绿字符串、靛紫数字、橄榄装饰器、梅红属性名；底色不用纯白，
/// 以降低屏幕亮度高时的眩光。
pub static DAY: Palette = Palette::build(DAY_TOKENS);

pub(super) const DAY_TOKENS: Tokens = Tokens {
    dark: false,
    frame: hex(0xE9EBEF),
    card: hex(0xFBFBFC),
    popup: hex(0xFFFFFF),
    text: hex(0x24272E),
    text_muted: hex(0x5C6370),
    text_dim: hex(0x9AA0AB),
    accent: hex(0x2B66D2),
    accent_fill: hex(0x2B66D2),
    selection: hex(0xC9DCFA),
    gutter: [hex(0xA4AAB5), hex(0x5A606B)],
    error: hex(0xC2373A),
    warning: hex(0x9A6200),
    git: [hex(0x2B66D2), hex(0x16805F), hex(0xC4432F), hex(0xA43F98)],
    tinted_tab: true,
    syntax: [
        hex(0x24272E),
        hex(0xA43E3A),
        hex(0x156686),
        hex(0x1D691A),
        hex(0x58309D),
        hex(0x6B717D),
        hex(0x0A59CA),
        hex(0x574504),
        hex(0x7E2166),
        hex(0x0A59CA),
    ],
    ansi: [
        hex(0x24272E),
        hex(0xC23B3B),
        hex(0x2E7D32),
        hex(0x8A6400),
        hex(0x2563C9),
        hex(0x8E3FB0),
        hex(0x0F7480),
        hex(0x6B7280),
        hex(0x575E6A),
        hex(0xD14B4B),
        hex(0x3C8F3F),
        hex(0x9E7400),
        hex(0x3577E0),
        hex(0xA052C4),
        hex(0x1A8794),
        hex(0xB4B9C2),
    ],
};

/// 「宣纸」：「晴昼」的暖色版，米白的纸底、暖灰的字。
///
/// 色相与「晴昼」一一对应，再按纸底略微压暗，使在暖色底上的对比度与「晴昼」一致。
pub static XUAN: Palette = Palette::build(XUAN_TOKENS);

pub(super) const XUAN_TOKENS: Tokens = Tokens {
    dark: false,
    frame: hex(0xEAE6DE),
    card: hex(0xF7F4EE),
    popup: hex(0xFCFAF6),
    text: hex(0x2A2824),
    text_muted: hex(0x5F5A52),
    text_dim: hex(0x9C968C),
    accent: hex(0x2A62C8),
    accent_fill: hex(0x2A62C8),
    selection: hex(0xD6E0EE),
    gutter: [hex(0xA9A398), hex(0x5F5A52)],
    error: hex(0xBB3434),
    warning: hex(0x935C00),
    git: [hex(0x2A62C8), hex(0x157A5A), hex(0xBC402C), hex(0x9D3B92)],
    tinted_tab: true,
    syntax: [
        hex(0x2A2824),
        hex(0x9C3934),
        hex(0x12607E),
        hex(0x1B6318),
        hex(0x542D96),
        hex(0x6A665E),
        hex(0x0954C0),
        hex(0x524000),
        hex(0x781E5F),
        hex(0x0954C0),
    ],
    ansi: [
        hex(0x2A2824),
        hex(0xBA3737),
        hex(0x2C772F),
        hex(0x846000),
        hex(0x245EC0),
        hex(0x8A3CA9),
        hex(0x0E6E7A),
        hex(0x67625A),
        hex(0x55504A),
        hex(0xC94646),
        hex(0x388839),
        hex(0x966E00),
        hex(0x3370D6),
        hex(0x9A4FBC),
        hex(0x18818D),
        hex(0xB3ADA2),
    ],
};

// ---------------------------------------------------------------------------
// 通用系列：`palettes.rs` 里的几套配色。
// ---------------------------------------------------------------------------

/// 「墨蓝」：深色主题，文件树和编辑区共用近黑的蓝灰底。
///
/// 橙色关键字、蓝色函数、绿色字符串、紫色的内建名和属性，当前标签带一点蓝。语法色按色相分类
/// （关键字暖、函数冷），再靠明度拉开：色弱时红绿轴最先丢失，冷暖这一轴仍然可分。
pub static DARK: Palette = Palette::build(DARK_TOKENS);

pub(super) const DARK_TOKENS: Tokens = Tokens {
    dark: true,
    frame: hex(0x101114),
    card: hex(0x181A1E),
    popup: hex(0x212328),
    text: hex(0xDFE1E5),
    text_muted: hex(0x8C9098),
    text_dim: hex(0x5F636B),
    accent: hex(0x548AF7),
    accent_fill: hex(0x3574F0),
    selection: hex(0x214283),
    gutter: [hex(0x4B5059), hex(0xA1A3AB)],
    error: hex(0xF75464),
    warning: hex(0xF2C55C),
    git: [hex(0x6C9FE8), hex(0x73BD79), hex(0x868A91), hex(0xE06C75)],
    tinted_tab: true,
    syntax: [
        hex(0xBCBEC4),
        hex(0xCF8E6D),
        hex(0xC77DBB),
        hex(0x6AAB73),
        hex(0x2AACB8),
        hex(0x7A7E85),
        hex(0x56A8F5),
        hex(0xB3AE60),
        hex(0xC77DBB),
        hex(0x548AF7),
    ],
    ansi: [
        hex(0x2B2D30),
        hex(0xF75464),
        hex(0x5FB865),
        hex(0xD6AE58),
        hex(0x548AF7),
        hex(0xC77DBB),
        hex(0x2AACB8),
        hex(0xDFE1E5),
        hex(0x6F737A),
        hex(0xFF7A86),
        hex(0x73BD79),
        hex(0xF2C55C),
        hex(0x6BA0FF),
        hex(0xD896CB),
        hex(0x4CC3CE),
        hex(0xFFFFFF),
    ],
};

/// 「晴空」：浅色主题，白底、浅灰窗框。
///
/// 藏青关键字、绿色字符串、蓝绿色函数、紫色的内建名和属性，当前标签带一点蓝。语法色按白底
/// 压暗，在卡片底色上的对比度至少 6:1，否则细笔画的彩色字会发虚。
pub static LIGHT: Palette = adjust_light(Palette::build(LIGHT_TOKENS));

pub(super) const LIGHT_TOKENS: Tokens = Tokens {
    dark: false,
    frame: hex(0xEBECF0),
    card: hex(0xFFFFFF),
    popup: hex(0xFFFFFF),
    text: hex(0x1E1F22),
    text_muted: hex(0x6C707E),
    text_dim: hex(0xA8ADBD),
    accent: hex(0x3574F0),
    accent_fill: hex(0x3574F0),
    selection: hex(0xA6D2FF),
    gutter: [hex(0xAEB3C2), hex(0x767A8A)],
    error: hex(0xE55765),
    warning: hex(0xC27D04),
    git: [hex(0x3A6FD8), hex(0x3E8F48), hex(0x8C8F99), hex(0xD5441B)],
    tinted_tab: true,
    syntax: [
        hex(0x080808),
        hex(0x0033B3),
        hex(0x871094),
        hex(0x057414),
        hex(0x1750EB),
        hex(0x767676),
        hex(0x00627A),
        hex(0x736207),
        hex(0x871094),
        hex(0x0033B3),
    ],
    ansi: [
        hex(0x000000),
        hex(0xC7222D),
        hex(0x067D17),
        hex(0x9E7B0A),
        hex(0x1750EB),
        hex(0x871094),
        hex(0x00627A),
        hex(0x6C707E),
        hex(0x5E6066),
        hex(0xE55765),
        hex(0x3E8F48),
        hex(0xC27D04),
        hex(0x3574F0),
        hex(0xA33EB5),
        hex(0x0E8C9E),
        hex(0xA8ADBD),
    ],
};

/// 在「晴空」推算出的配色上改写当前行和相同词的底色。
pub(super) const fn adjust_light(palette: Palette) -> Palette {
    Palette {
        current_line: hex(0xF5F8FE),
        occurrence: hex(0xEDEBFC),
        ..palette
    }
}

/// 「炭火」：深色主题，炭灰底、比底色浅一档的窗框。
///
/// 橙色关键字、黄色函数、暗绿字符串、紫色的内建名；查找结果是在卡片上叠出的墨绿色，括号匹配
/// 是暗青色，两者都不与选区的蓝色混淆。
pub static EMBER: Palette = adjust_ember(Palette::build(EMBER_TOKENS));

pub(super) const EMBER_TOKENS: Tokens = Tokens {
    dark: true,
    frame: hex(0x313335),
    card: hex(0x2B2B2B),
    popup: hex(0x3C3F41),
    text: hex(0xBBBBBB),
    text_muted: hex(0x8C8C8C),
    text_dim: hex(0x666666),
    accent: hex(0x589DF6),
    accent_fill: hex(0x365880),
    selection: hex(0x214283),
    gutter: [hex(0x606366), hex(0xA4A3A3)],
    error: hex(0xFF6B68),
    warning: hex(0xBBB529),
    git: [hex(0x6897BB), hex(0x629755), hex(0x6C6C6C), hex(0xD5756C)],
    tinted_tab: true,
    syntax: [
        hex(0xA9B7C6),
        hex(0xCC7832),
        hex(0x9876AA),
        hex(0x6A8759),
        hex(0x6897BB),
        hex(0x808080),
        hex(0xFFC66D),
        hex(0xBBB529),
        hex(0x9876AA),
        hex(0x589DF6),
    ],
    ansi: [
        hex(0x3C3F41),
        hex(0xFF6B68),
        hex(0xA8C023),
        hex(0xD6BF55),
        hex(0x5394EC),
        hex(0xAE8ABE),
        hex(0x299999),
        hex(0xBBBBBB),
        hex(0x787878),
        hex(0xFF8785),
        hex(0xB8D433),
        hex(0xE8D06B),
        hex(0x7EAEF1),
        hex(0xC69DD6),
        hex(0x6CDADA),
        hex(0xFFFFFF),
    ],
};

/// 在「炭火」推算出的配色上改写查找结果、括号匹配和相同词的底色。
pub(super) const fn adjust_ember(palette: Palette) -> Palette {
    Palette {
        search_match: hex(0x32593D),
        search_current: hex(0x3F7F4E),
        match_brace: hex(0x3B514D),
        occurrence: hex(0x344134),
        ..palette
    }
}

/// 「深夜」：深色主题，编辑区比窗框暗一档（近黑）。
///
/// 青蓝色的按钮和链接，蓝色关键字、青绿色类型、橙色字符串、淡黄色函数；语法色为深色底调亮，
/// 注释仍比正文暗一档，不抢正文。
pub static MIDNIGHT: Palette = Palette::build(MIDNIGHT_TOKENS);

pub(super) const MIDNIGHT_TOKENS: Tokens = Tokens {
    dark: true,
    frame: hex(0x181A1C),
    card: hex(0x121514),
    popup: hex(0x1E2022),
    text: hex(0xC0C2C1),
    text_muted: hex(0x8C8E90),
    text_dim: hex(0x5E6163),
    accent: hex(0x3FA2CC),
    accent_fill: hex(0x2A7BA3),
    selection: hex(0x264F78),
    gutter: [hex(0x6E7681), hex(0xCCCCCC)],
    error: hex(0xF48771),
    warning: hex(0xCCA700),
    git: [hex(0x4F9FD6), hex(0x73C991), hex(0xE5534B), hex(0xE4676B)],
    tinted_tab: false,
    syntax: [
        hex(0xCCCCCC),
        hex(0x569CD6),
        hex(0x4EC9B0),
        hex(0xCE9178),
        hex(0xB5CEA8),
        hex(0x6A9955),
        hex(0xDCDCAA),
        hex(0xC586C0),
        hex(0x9CDCFE),
        hex(0x3FA2CC),
    ],
    ansi: [
        hex(0x000000),
        hex(0xCD3131),
        hex(0x0DBC79),
        hex(0xE5E510),
        hex(0x2472C8),
        hex(0xBC3FBC),
        hex(0x11A8CD),
        hex(0xE5E5E5),
        hex(0x666666),
        hex(0xF14C4C),
        hex(0x23D18B),
        hex(0xF5F543),
        hex(0x3B8EEA),
        hex(0xD670D6),
        hex(0x29B8DB),
        hex(0xFFFFFF),
    ],
};

/// 「素纸」：浅色主题，纯白底、浅灰窗框。
///
/// 蓝色关键字、暗红字符串、绿色注释、棕色函数，全部按白底压暗到正文附近的明度。
pub static PAPER: Palette = Palette::build(PAPER_TOKENS);

pub(super) const PAPER_TOKENS: Tokens = Tokens {
    dark: false,
    frame: hex(0xF0F0F0),
    card: hex(0xFFFFFF),
    popup: hex(0xFFFFFF),
    text: hex(0x3B3B3B),
    text_muted: hex(0x6E6E6E),
    text_dim: hex(0xA0A0A0),
    accent: hex(0x005FB8),
    accent_fill: hex(0x005FB8),
    selection: hex(0xADD6FF),
    gutter: [hex(0x6E7681), hex(0x171184)],
    error: hex(0xC72E0F),
    warning: hex(0xBF8803),
    git: [hex(0x1F7ACC), hex(0x388A34), hex(0xD1402E), hex(0xAD0707)],
    tinted_tab: false,
    syntax: [
        hex(0x1F1F1F),
        hex(0x0000FF),
        hex(0x1F6B82),
        hex(0xA31515),
        hex(0x06724A),
        hex(0x008000),
        hex(0x795E26),
        hex(0xA500CE),
        hex(0x001080),
        hex(0x005FB8),
    ],
    ansi: [
        hex(0x000000),
        hex(0xCD3131),
        hex(0x1A7F1A),
        hex(0x856A00),
        hex(0x0451A5),
        hex(0xBC05BC),
        hex(0x0598BC),
        hex(0x555555),
        hex(0x666666),
        hex(0xCD3131),
        hex(0x14A314),
        hex(0xB08600),
        hex(0x0451A5),
        hex(0xBC05BC),
        hex(0x0598BC),
        hex(0xA5A5A5),
    ],
};

/// 「朱砂」：浅色主题，白底、浅灰窗框。
///
/// 绿色主按钮，红色关键字、深蓝字符串、紫色函数。强调色与主按钮色分开：细线和图标用蓝，
/// 整块铺满的按钮用绿。
pub static VERMILION: Palette = Palette::build(VERMILION_TOKENS);

pub(super) const VERMILION_TOKENS: Tokens = Tokens {
    dark: false,
    frame: hex(0xEFF2F5),
    card: hex(0xFFFFFF),
    popup: hex(0xFFFFFF),
    text: hex(0x1F2328),
    text_muted: hex(0x656D76),
    text_dim: hex(0x8C959F),
    accent: hex(0x0969DA),
    accent_fill: hex(0x1F883D),
    selection: hex(0xB6DCFF),
    gutter: [hex(0x8C959F), hex(0x1F2328)],
    error: hex(0xCF222E),
    warning: hex(0x9A6700),
    git: [hex(0x0969DA), hex(0x1A7F37), hex(0xCF222E), hex(0xBC4C00)],
    tinted_tab: false,
    syntax: [
        hex(0x1F2328),
        hex(0xC11F2A),
        hex(0x953800),
        hex(0x0A3069),
        hex(0x0550AE),
        hex(0x6E7781),
        hex(0x7547C9),
        hex(0x116329),
        hex(0x0550AE),
        hex(0x0A3069),
    ],
    ansi: [
        hex(0x24292F),
        hex(0xCF222E),
        hex(0x116329),
        hex(0x4D2D00),
        hex(0x0969DA),
        hex(0x8250DF),
        hex(0x1B7C83),
        hex(0x6E7781),
        hex(0x57606A),
        hex(0xA40E26),
        hex(0x1A7F37),
        hex(0x633C01),
        hex(0x218BFF),
        hex(0xA475F9),
        hex(0x3192AA),
        hex(0x8C959F),
    ],
};

/// 「暮紫」：深色主题，蓝灰底、比底色深一档的窗框。
///
/// 紫色关键字、绿色字符串、蓝色函数、黄色类型；语法色明度都在正文附近，靠色相区分；注释、
/// 行号和次要文字的对比度与其他深色主题相当。
pub static DUSK: Palette = Palette::build(DUSK_TOKENS);

pub(super) const DUSK_TOKENS: Tokens = Tokens {
    dark: true,
    frame: hex(0x1E2227),
    card: hex(0x282C34),
    popup: hex(0x2F343E),
    text: hex(0xABB2BF),
    text_muted: hex(0x929BAB),
    text_dim: hex(0x737D8F),
    accent: hex(0x61AFEF),
    accent_fill: hex(0x4D78CC),
    selection: hex(0x3E4451),
    gutter: [hex(0x5C6370), hex(0xABB2BF)],
    error: hex(0xE06C75),
    warning: hex(0xE5C07B),
    git: [hex(0x61AFEF), hex(0x98C379), hex(0xE06C75), hex(0xD19A66)],
    tinted_tab: false,
    syntax: [
        hex(0xABB2BF),
        hex(0xC678DD),
        hex(0xE5C07B),
        hex(0x98C379),
        hex(0xD19A66),
        hex(0x8993A5),
        hex(0x61AFEF),
        hex(0x56B6C2),
        hex(0xE06C75),
        hex(0x61AFEF),
    ],
    ansi: [
        hex(0x3F4451),
        hex(0xE06C75),
        hex(0x98C379),
        hex(0xE5C07B),
        hex(0x61AFEF),
        hex(0xC678DD),
        hex(0x56B6C2),
        hex(0xABB2BF),
        hex(0x838C9D),
        hex(0xEF7B84),
        hex(0xA9D18D),
        hex(0xF0CD8E),
        hex(0x7ABEF5),
        hex(0xD394E5),
        hex(0x6CC5D0),
        hex(0xD7DAE0),
    ],
};

/// 「晨雾」：浅色主题，近白底、浅灰窗框。
///
/// 紫色关键字、绿色字符串、蓝色函数、土黄色类型；语法色按底色压暗，与正文区分靠色相与明度
/// 两方面。
pub static MIST: Palette = Palette::build(MIST_TOKENS);

pub(super) const MIST_TOKENS: Tokens = Tokens {
    dark: false,
    frame: hex(0xE8E8E9),
    card: hex(0xFAFAFA),
    popup: hex(0xFFFFFF),
    text: hex(0x383A42),
    text_muted: hex(0x696C77),
    text_dim: hex(0xA0A1A7),
    accent: hex(0x4078F2),
    accent_fill: hex(0x4078F2),
    selection: hex(0xE5E5E6),
    gutter: [hex(0x9D9D9F), hex(0x383A42)],
    error: hex(0xE45649),
    warning: hex(0xC18401),
    git: [hex(0x4078F2), hex(0x50A14F), hex(0xE45649), hex(0xC18401)],
    tinted_tab: false,
    syntax: [
        hex(0x383A42),
        hex(0xA325A1),
        hex(0x825800),
        hex(0x336C33),
        hex(0x9A4900),
        hex(0x737378),
        hex(0x2F5BBB),
        hex(0x016693),
        hex(0xA73D33),
        hex(0x2F5BBB),
    ],
    ansi: [
        hex(0x383A42),
        hex(0xE45649),
        hex(0x50A14F),
        hex(0xC18401),
        hex(0x4078F2),
        hex(0xA626A4),
        hex(0x0184BC),
        hex(0x696C77),
        hex(0x80838C),
        hex(0xCA1243),
        hex(0x3E953A),
        hex(0x986801),
        hex(0x2F5BBB),
        hex(0x8B2A8A),
        hex(0x016693),
        hex(0xC8C8CA),
    ],
};

// ---------------------------------------------------------------------------
// 「幕」系列主题：为窗口背景图设计的两深两浅四套配色。
//
// 背景图透出后，文字下方的底色不再是单一的颜色。取色时按最不利的情况约束对比度：背景图的
// 不透明度为 30%，深色主题下方是纯白的图，浅色主题下方是纯黑的图，此时正文至少 6.5:1，各语法色
// 至少 4.5:1（WCAG AA），注释和次要文字至少 3:1。因此深色主题的语法色比一般主题更亮、彩度更低，
// 浅色主题的更深。底色取中性的冷色或暖色，不带明显的色相，以免与图片的颜色冲突；浮层的底色与
// 卡片不同，浮层因而保持不透明。
// ---------------------------------------------------------------------------

/// 「夜幕」：冷色的近黑底，蓝色强调色，适合冷色调或颜色丰富的图片。
pub static VEIL_NIGHT: Palette = Palette::build(VEIL_NIGHT_TOKENS);

pub(super) const VEIL_NIGHT_TOKENS: Tokens = Tokens {
    dark: true,
    frame: hex(0x0A0B0D),
    card: hex(0x101114),
    popup: hex(0x1C1E23),
    text: hex(0xF4F5F8),
    text_muted: hex(0xA8AFBC),
    text_dim: hex(0x828995),
    accent: hex(0x8DBBFF),
    accent_fill: hex(0x3A6FCC),
    selection: hex(0x2B4A78),
    gutter: [hex(0x848992), hex(0xC9CFD7)],
    error: hex(0xFFBFBF),
    warning: hex(0xF1C97B),
    git: [hex(0x90BCF6), hex(0x66D0A8), hex(0xF7A494), hex(0xE4A2EA)],
    tinted_tab: true,
    syntax: [
        hex(0xF4F5F8),
        hex(0xF5C5A1),
        hex(0x7FE3DE),
        hex(0xA3DBB3),
        hex(0xE3C4E8),
        hex(0xA2A9B6),
        hex(0xA3D3FF),
        hex(0xF0D987),
        hex(0xFFBDC8),
        hex(0x8DBBFF),
    ],
    ansi: [
        hex(0x2A2E36),
        hex(0xF7A494),
        hex(0xA3DBB3),
        hex(0xF0D987),
        hex(0x90BCF6),
        hex(0xE3C4E8),
        hex(0x7FE3DE),
        hex(0xD5DAE2),
        hex(0x808794),
        hex(0xFFBFBF),
        hex(0xB9E8C6),
        hex(0xF7E6A6),
        hex(0xB4D4FF),
        hex(0xEED6F2),
        hex(0xA6F0EC),
        hex(0xF4F5F8),
    ],
};

/// 「檀幕」：暖色的近黑底，琥珀色强调色，适合暖色调的图片；色相与「夜幕」错开，函数用金色。
pub static VEIL_UMBER: Palette = Palette::build(VEIL_UMBER_TOKENS);

pub(super) const VEIL_UMBER_TOKENS: Tokens = Tokens {
    dark: true,
    frame: hex(0x0D0B09),
    card: hex(0x14110E),
    popup: hex(0x221D18),
    text: hex(0xF8F5EF),
    text_muted: hex(0xB8AD9E),
    text_dim: hex(0x91877A),
    accent: hex(0xF0B463),
    accent_fill: hex(0x9A5E14),
    selection: hex(0x4A3A22),
    gutter: [hex(0x8F887D), hex(0xD7CDBE)],
    error: hex(0xFFBFB7),
    warning: hex(0xF2C96D),
    git: [hex(0x92BDEF), hex(0x8FCB8A), hex(0xF5A691), hex(0xE2A6DA)],
    tinted_tab: true,
    syntax: [
        hex(0xF8F5EF),
        hex(0xF6C4A6),
        hex(0x9FDACB),
        hex(0xC1D79D),
        hex(0xEAC4DA),
        hex(0xB0A89C),
        hex(0xF2CE7A),
        hex(0xB7D1F2),
        hex(0xF7C3B6),
        hex(0xF0B463),
    ],
    ansi: [
        hex(0x2E2924),
        hex(0xF5A691),
        hex(0xC1D79D),
        hex(0xF2CE7A),
        hex(0x92BDEF),
        hex(0xEAC4DA),
        hex(0x9FDACB),
        hex(0xDDD4C6),
        hex(0x8F887D),
        hex(0xFFBFB7),
        hex(0xD3E4B5),
        hex(0xF7DC9A),
        hex(0xB7D1F2),
        hex(0xF2D6E6),
        hex(0xB8E6DA),
        hex(0xF8F5EF),
    ],
};

/// 「雪幕」：冷色的近白底，深蓝强调色；语法色取深的宝石色，在偏暗的图片上仍然清晰。
pub static VEIL_SNOW: Palette = Palette::build(VEIL_SNOW_TOKENS);

pub(super) const VEIL_SNOW_TOKENS: Tokens = Tokens {
    dark: false,
    frame: hex(0xEDEFF2),
    card: hex(0xFCFCFD),
    popup: hex(0xFFFFFF),
    text: hex(0x14171C),
    text_muted: hex(0x4C5462),
    text_dim: hex(0x717986),
    accent: hex(0x194DA8),
    accent_fill: hex(0x194DA8),
    selection: hex(0xC4D8F7),
    gutter: [hex(0x737883), hex(0x2C323C)],
    error: hex(0x831C16),
    warning: hex(0x5E3D00),
    git: [hex(0x194DA8), hex(0x0F5D3E), hex(0x942D19), hex(0x84288F)],
    tinted_tab: true,
    syntax: [
        hex(0x14171C),
        hex(0x70310A),
        hex(0x064B4E),
        hex(0x164D2A),
        hex(0x602E76),
        hex(0x565E6B),
        hex(0x14408A),
        hex(0x574000),
        hex(0x792441),
        hex(0x14408A),
    ],
    ansi: [
        hex(0x14171C),
        hex(0x942D19),
        hex(0x164D2A),
        hex(0x574000),
        hex(0x14408A),
        hex(0x602E76),
        hex(0x064B4E),
        hex(0x565E6B),
        hex(0x4C5462),
        hex(0xB3261E),
        hex(0x1E6B3A),
        hex(0x7A5A00),
        hex(0x1A56B8),
        hex(0x7A3A96),
        hex(0x08676B),
        hex(0xB4B9C2),
    ],
};

/// 「纱幕」：暖色的近白底，棕色强调色，适合暖色调的图片；色相与「雪幕」错开，函数用深琥珀色。
pub static VEIL_LINEN: Palette = Palette::build(VEIL_LINEN_TOKENS);

pub(super) const VEIL_LINEN_TOKENS: Tokens = Tokens {
    dark: false,
    frame: hex(0xF0ECE4),
    card: hex(0xFDFBF7),
    popup: hex(0xFFFFFF),
    text: hex(0x1C1814),
    text_muted: hex(0x574E42),
    text_dim: hex(0x7D7365),
    accent: hex(0x7C4307),
    accent_fill: hex(0x7C4307),
    selection: hex(0xF0DDBF),
    gutter: [hex(0x80786B), hex(0x362F27)],
    error: hex(0x801F16),
    warning: hex(0x5E3D00),
    git: [hex(0x225097), hex(0x305C26), hex(0x90321C), hex(0x82317C)],
    tinted_tab: true,
    syntax: [
        hex(0x1C1814),
        hex(0x742D0B),
        hex(0x164B48),
        hex(0x334A13),
        hex(0x6A2D5C),
        hex(0x655C4F),
        hex(0x5C3E00),
        hex(0x1F437B),
        hex(0x7B2435),
        hex(0x5C3E00),
    ],
    ansi: [
        hex(0x1C1814),
        hex(0x90321C),
        hex(0x334A13),
        hex(0x5C3E00),
        hex(0x1F437B),
        hex(0x6A2D5C),
        hex(0x164B48),
        hex(0x655C4F),
        hex(0x574E42),
        hex(0xB02A1E),
        hex(0x4A6B1C),
        hex(0x7A5200),
        hex(0x2A5CA8),
        hex(0x8A3A78),
        hex(0x1F6A66),
        hex(0xBDB5A8),
    ],
};
