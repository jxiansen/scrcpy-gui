//! 界面主题。
//!
//! [`Palette`] 保存一套配色：只写 [`Tokens`] 里的基本颜色，其余层次由 [`Palette::build`]
//! 按同一套规则算出来，各主题的层次和对比度一致，换主题只换色相。
//! [`Palette::to_theme`] 把配色换算成 CPUI 的 [`Theme`]，直接交给 `Context` 与窗口。
//!
//! 内置 16 套主题（浅色 8 + 深色 8）见 [`list`]；默认深色「夜航」、浅色「晴昼」。

mod list;
mod palettes;

pub use list::*;

use cpui::{Color, Theme};

/// 项目徽章的配色种数。
pub const BADGE_COLORS: usize = 10;

/// 一套界面配色，通过 `dark` 区分深色和浅色。
///
/// 颜色字段按用途分组：底色、线条与阴影、文字、交互状态、编辑区、语法高亮。
#[derive(Debug, Clone, PartialEq)]
pub struct Palette {
    /// 是否为深色配色。
    pub dark: bool,

    // 底色
    /// 窗口底色：侧栏、编辑区两张卡片四周和之间的留白，以及状态栏。
    pub frame_bg: Color,
    /// 侧栏卡片的底色；所有配色里都与编辑区相同。
    pub sidebar_bg: Color,
    /// 编辑区卡片的底色。
    pub editor_bg: Color,
    /// 浮层底色：快速打开、菜单和设置卡片。
    pub popup_bg: Color,
    /// 当前标签的底色和外圈细边，带一点强调色；未选中的标签是凸起的一块灰。
    pub tab_fill: Color,
    /// 标签的描边：当前标签带强调色，未选中的标签是同色系的一圈细线。
    pub tab_edge: Color,
    /// 设置页中一组设置项的底色：叠在编辑区底色之上，浅色配色下比编辑区底色略深，深色配色下略浅。
    pub group_bg: Color,

    // 线条与阴影
    /// 卡片内部的分隔线、设置项的描边。
    pub border: Color,
    /// 浮层的描边；比 `border` 淡，浮层叠在卡片上时不显重。
    pub popup_border: Color,
    /// 浮层的投影颜色（半透明的黑）。
    pub shadow: Color,
    /// 相邻两个未选中标签之间的竖线。
    pub tab_divider: Color,
    /// 模态浮层后方覆盖整个窗口的半透明遮罩。
    pub scrim: Color,
    /// 设置浮层后方的遮罩：卡片占去大半个窗口，遮罩比 [`Self::scrim`] 深。
    pub scrim_strong: Color,

    // 文字
    /// 界面正文：文件树、标签、按钮。
    pub text: Color,
    /// 次要文字：路径、说明、未选中的标签。
    pub text_muted: Color,
    /// 更淡的文字：占位符、快捷键提示。
    pub text_dim: Color,
    /// 铺满强调色的底上的文字颜色。
    pub text_on_accent: Color,
    /// 细线、图标和链接字用的强调色；整块铺满时改用 `accent_fill`。
    pub accent: Color,
    /// 整块铺满强调色的底（主按钮、勾上的勾选框），上面的字用 `text_on_accent`。
    pub accent_fill: Color,
    /// 出错时的文字、图标和描边颜色。
    pub error: Color,
    /// 不算出错但需要留意的提醒，比 `error` 温和。
    pub warning: Color,
    /// 状态栏中临时消息的颜色：与正文同色。
    pub status_message: Color,

    // 交互状态
    /// 鼠标悬停的列表行和按钮的底色，半透明，叠在下面的卡片上。
    pub hover: Color,
    /// 列表和侧栏中选中项的底色。
    pub selected: Color,
    /// 窗口没有焦点时选中项的底色，比 `selected` 淡。
    pub selected_inactive: Color,
    /// 列表没有焦点时选中行的底色。
    pub selected_unfocused: Color,
    /// 文件树中编辑区当前打开的文件所在行的底色，半透明。
    pub current_file: Color,
    /// 关闭状态的开关底色；开启状态使用 `accent`。
    pub switch_off: Color,
    /// 开关滑块的底色。
    pub switch_knob: Color,
    /// 设置页一组内，行与行之间的细线颜色。
    pub separator: Color,
    /// 文件树中目录名的颜色，与次要文字同色，和文件名区分。
    pub folder: Color,

    // 编辑区
    /// 行号栏中普通行号的颜色。
    pub gutter_text: Color,
    /// 行号栏中光标所在行的行号颜色，比 `gutter_text` 亮。
    pub gutter_text_current: Color,
    /// 光标所在行的底色。
    pub current_line: Color,
    /// 选区中文字的底色。
    pub selection: Color,
    /// 编辑区没有键盘焦点时选区的底色。
    pub selection_inactive: Color,
    /// 光标竖线的颜色。
    pub caret: Color,
    /// 缩进参考线的颜色。
    pub indent_guide: Color,
    /// 光标所在代码块的缩进参考线颜色，比 `indent_guide` 深。
    pub indent_guide_active: Color,
    /// 查找结果中非当前匹配的底色。
    pub search_match: Color,
    /// 查找结果中当前匹配的底色，比 `search_match` 浓。
    pub search_current: Color,
    /// 配对括号的底色。
    pub match_brace: Color,
    /// 光标所在的词在其他位置的出现；比选区淡得多。
    pub occurrence: Color,
    /// 滚动条滑块的颜色，半透明，叠在卡片上。
    pub scrollbar: Color,
    /// 滚动条上标出光标所在词的其他出现所在行的颜色。
    pub ruler_occurrence: Color,
    /// 滚动条上标出光标所在行的颜色。
    pub ruler_caret: Color,
    /// 鼠标悬停或拖动滚动条时滑块的颜色。
    pub scrollbar_active: Color,
    /// 拖动时放置目标目录及其子行的底色。
    pub drop_target: Color,
    /// 标签上表示有未保存修改的圆点颜色。
    pub modified_dot: Color,
    /// Git 状态：修改的文件名和行号栏标记。
    pub git_modified: Color,
    /// Git 状态：新增、未跟踪的文件名和行号栏标记。
    pub git_added: Color,
    /// Git 状态：删除的文件名和行号栏标记。
    pub git_deleted: Color,
    /// Git 状态：有冲突的文件名。
    pub git_conflict: Color,
    /// 差异里修改的一段。
    pub diff_modified: DiffShade,
    /// 差异里新增的一段。
    pub diff_added: DiffShade,
    /// 差异里删掉的一段。
    pub diff_deleted: DiffShade,
    /// 项目徽章的（底色，字色）。
    pub badges: [(Color, Color); BADGE_COLORS],

    // 语法高亮
    /// 代码正文；与界面正文 `text` 同色。
    pub syntax_text: Color,
    /// 关键字。
    pub syntax_keyword: Color,
    /// 内建的类型与函数名。
    pub syntax_builtin: Color,
    /// 字符串字面量。
    pub syntax_string: Color,
    /// 数字字面量。
    pub syntax_number: Color,
    /// 注释。
    pub syntax_comment: Color,
    /// 函数名与函数定义。
    pub syntax_function: Color,
    /// 装饰器、注解。
    pub syntax_decorator: Color,
    /// 配置文件中的键、样式表中的属性名。
    pub syntax_property: Color,
    /// 变量展开的起止符。
    pub syntax_interpolation: Color,

    /// 终端的 16 色（黑、红、绿、黄、蓝、品红、青、白，再是各自的亮色）。
    pub ansi: [Color; 16],
}

/// 差异里一种改动的各层颜色，都是不透明的柔和色，长时间看也不刺眼。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DiffShade {
    /// 改动的行和中间带子的底色。
    pub line: Color,
    /// 行里改了的字的底色。
    pub word: Color,
    /// 合并冲突一方标题条的底色。
    pub head: Color,
    /// 带子的边和一侧没有行时的插入线。
    pub edge: Color,
    /// 行号栏里的改动标记。
    pub mark: Color,
}

/// 颜色的相对亮度（0–1，按 WCAG 2.1 的定义）。
pub(crate) fn luminance(c: Color) -> f32 {
    let lin = |x: f32| {
        if x <= 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
}

/// 两个颜色的对比度（1–21，按 WCAG 2.1 的定义）。
pub(crate) fn contrast(a: Color, b: Color) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// 返回调整后的 `fg`：在 `bg` 上的对比度至少为 `min`。
///
/// 方向跟随 `fg` 本身：比底色亮的往白调，暗的往黑调，色相大致不变；朝该方向调到极端仍不够时
/// 才翻到另一方向。
///
/// `min` 不大于 1，或 `fg` 与 `bg` 相同时原样返回。
pub(crate) fn readable(fg: Color, bg: Color, min: f32) -> Color {
    if min <= 1.0 || fg == bg || contrast(fg, bg) >= min {
        return fg;
    }
    let lighter = luminance(fg) > luminance(bg);
    let (near, far) = if lighter {
        (WHITE, BLACK)
    } else {
        (BLACK, WHITE)
    };
    let toward = if contrast(near, bg) >= min || contrast(near, bg) >= contrast(far, bg) {
        near
    } else {
        far
    };
    if toward == far {
        return far;
    }
    let past = |c: Color| (luminance(c) > luminance(bg)) == (toward == WHITE);
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..12 {
        let mid = (lo + hi) / 2.0;
        let c = mix(toward, fg, mid);
        if past(c) && contrast(c, bg) >= min {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    mix(toward, fg, hi)
}

const WHITE: Color = Color::hex(0xFFFFFF);
const BLACK: Color = Color::hex(0x000000);

/// 项目徽章：深色主题用浅色底、深色字，各色的色相在色环上相隔。
const BADGES_DARK: [(Color, Color); BADGE_COLORS] = {
    let ink = Color::hex(0x1A1B1F);
    [
        (Color::hex(0xF2949F), ink),
        (Color::hex(0xF5B07E), ink),
        (Color::hex(0xEBCB72), ink),
        (Color::hex(0x9AD3A2), ink),
        (Color::hex(0x7DD3CB), ink),
        (Color::hex(0x86C5EE), ink),
        (Color::hex(0x9FB4F7), ink),
        (Color::hex(0xC4A8F2), ink),
        (Color::hex(0xEBA0D2), ink),
        (Color::hex(0xB6BFCC), ink),
    ]
};

/// 项目徽章的配色：浅色主题用饱和度较高的底色、白字。
const BADGES_LIGHT: [(Color, Color); BADGE_COLORS] = [
    (Color::hex(0xD9475D), WHITE),
    (Color::hex(0xDE7333), WHITE),
    (Color::hex(0xB98618), WHITE),
    (Color::hex(0x3E9C58), WHITE),
    (Color::hex(0x1F948C), WHITE),
    (Color::hex(0x2E86C7), WHITE),
    (Color::hex(0x4767DB), WHITE),
    (Color::hex(0x8454D4), WHITE),
    (Color::hex(0xC14596), WHITE),
    (Color::hex(0x637189), WHITE),
];

/// 一套主题的基本颜色。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tokens {
    /// 是否为深色主题；决定后续层次是叠白还是叠黑。
    pub dark: bool,
    /// 窗框：两张卡片四周的留白、顶栏和状态栏。
    pub frame: Color,
    /// 两张卡片（侧栏、编辑区）共用的底色。
    pub card: Color,
    /// 浮层（快速打开、菜单、设置）的底色。
    pub popup: Color,
    /// 界面文字。
    pub text: Color,
    /// 次要文字。
    pub text_muted: Color,
    /// 更淡的文字。
    pub text_dim: Color,
    /// 细线、图标和链接字用的强调色。
    pub accent: Color,
    /// 整块铺满的强调色，上面是白字。
    pub accent_fill: Color,
    /// 编辑区选中文字的底色。
    pub selection: Color,
    /// 行号：普通的、光标所在行的。
    pub gutter: [Color; 2],
    pub error: Color,
    pub warning: Color,
    /// Git 状态：修改、新增、删除、冲突。
    pub git: [Color; 4],
    /// 当前标签是否带强调色。
    pub tinted_tab: bool,
    /// 语法色：正文、关键字、类型和内建名、字符串、数字、注释、函数、装饰器、属性名、变量展开的起止符。
    pub syntax: [Color; 10],
    /// 终端的 16 色，与所在主题的语法色同一色系。
    pub ansi: [Color; 16],
}

/// 把 `fg` 按 `t`（0–1）叠在不透明的 `bg` 上，得到不透明的颜色。
const fn mix(fg: Color, bg: Color, t: f32) -> Color {
    Color {
        r: bg.r + (fg.r - bg.r) * t,
        g: bg.g + (fg.g - bg.g) * t,
        b: bg.b + (fg.b - bg.b) * t,
        a: 1.0,
    }
}

/// 差异里一种改动的颜色：改动色 `mark` 按四档比例叠在卡片底色上。
const fn shade(mark: Color, card: Color, dark: bool) -> DiffShade {
    let t = if dark {
        [0.21, 0.36, 0.36, 0.46, 0.75]
    } else {
        [0.16, 0.40, 0.30, 0.48, 0.62]
    };
    DiffShade {
        line: mix(mark, card, t[0]),
        word: mix(mark, card, t[1]),
        head: mix(mark, card, t[2]),
        edge: mix(mark, card, t[3]),
        mark: mix(mark, card, t[4]),
    }
}

/// 深色主题下差异里删除的颜色：比编辑区底色亮、不带色相的灰。
const DELETED_DARK: Color = Color::hex(0x9DA1A8);
/// 浅色主题下差异里删除的颜色：比编辑区底色暗、不带色相的灰。
const DELETED_LIGHT: Color = Color::hex(0x70737D);

impl Palette {
    /// 按基本颜色 `t` 算出整套配色。
    ///
    /// 深色主题在卡片上叠白、浅色主题叠黑，得到悬停、选中、边线、当前行这些层次；两边的浓度
    /// 各自调过，看上去一样深。
    pub const fn build(t: Tokens) -> Palette {
        let dark = t.dark;
        let ink = if dark { WHITE } else { BLACK };
        let (tab, fill, edge) = match (t.tinted_tab, dark) {
            (true, true) => (t.accent_fill, 0.24, 0.6),
            (true, false) => (t.accent_fill, 0.1, 0.45),
            (false, true) => (ink, 0.085, 0.14),
            (false, false) => (ink, 0.04, 0.11),
        };
        let (tab_fill, tab_edge) = (mix(tab, t.card, fill), mix(tab, t.card, edge));
        Palette {
            dark,
            frame_bg: t.frame,
            sidebar_bg: t.card,
            editor_bg: t.card,
            popup_bg: t.popup,
            tab_fill,
            tab_edge,
            group_bg: mix(ink, t.card, if dark { 0.035 } else { 0.03 }),
            border: mix(ink, t.card, if dark { 0.07 } else { 0.09 }),
            popup_border: ink.alpha(if dark { 0.09 } else { 0.08 }),
            shadow: BLACK.alpha(if dark { 0.5 } else { 0.14 }),
            tab_divider: ink.alpha(if dark { 0.08 } else { 0.1 }),
            scrim: BLACK.alpha(if dark { 0.4 } else { 0.08 }),
            scrim_strong: BLACK.alpha(if dark { 0.5 } else { 0.3 }),
            text: t.text,
            text_muted: t.text_muted,
            text_dim: t.text_dim,
            text_on_accent: WHITE,
            accent: t.accent,
            accent_fill: t.accent_fill,
            error: t.error,
            warning: t.warning,
            status_message: t.text,
            hover: ink.alpha(if dark { 0.05 } else { 0.045 }),
            selected: if dark {
                mix(t.accent_fill, t.card, 0.32)
            } else {
                mix(t.accent_fill, t.card, 0.16)
            },
            selected_inactive: mix(ink, t.card, if dark { 0.12 } else { 0.07 }),
            selected_unfocused: if dark {
                mix(t.accent_fill, t.card, 0.16)
            } else {
                mix(t.accent_fill, t.card, 0.08)
            },
            current_file: ink.alpha(if dark { 0.08 } else { 0.07 }),
            switch_off: ink.alpha(if dark { 0.16 } else { 0.14 }),
            switch_knob: WHITE,
            separator: ink.alpha(if dark { 0.06 } else { 0.07 }),
            folder: t.text_muted,
            gutter_text: t.gutter[0],
            gutter_text_current: t.gutter[1],
            current_line: ink.alpha(if dark { 0.03 } else { 0.025 }),
            selection: t.selection,
            selection_inactive: mix(
                t.selection,
                mix(ink, t.card, if dark { 0.12 } else { 0.08 }),
                0.3,
            ),
            caret: if dark { mix(WHITE, t.text, 0.4) } else { BLACK },
            indent_guide: ink.alpha(if dark { 0.07 } else { 0.08 }),
            indent_guide_active: ink.alpha(if dark { 0.2 } else { 0.24 }),
            search_match: t.git[1].alpha(if dark { 0.34 } else { 0.24 }),
            search_current: t.git[1].alpha(if dark { 0.62 } else { 0.46 }),
            match_brace: ink.alpha(if dark { 0.12 } else { 0.1 }),
            occurrence: t.accent.alpha(if dark { 0.14 } else { 0.1 }),
            scrollbar: ink.alpha(if dark { 0.16 } else { 0.18 }),
            ruler_occurrence: ink.alpha(if dark { 0.34 } else { 0.24 }),
            ruler_caret: ink.alpha(if dark { 0.55 } else { 0.45 }),
            scrollbar_active: ink.alpha(if dark { 0.32 } else { 0.36 }),
            drop_target: t.accent.alpha(if dark { 0.14 } else { 0.1 }),
            badges: if dark { BADGES_DARK } else { BADGES_LIGHT },
            modified_dot: t.text,
            git_modified: t.git[0],
            git_added: t.git[1],
            git_deleted: t.git[2],
            git_conflict: t.git[3],
            diff_modified: shade(t.git[0], t.card, dark),
            diff_added: shade(t.git[1], t.card, dark),
            diff_deleted: {
                let gray = if dark { DELETED_DARK } else { DELETED_LIGHT };
                DiffShade {
                    mark: gray,
                    ..shade(gray, t.card, dark)
                }
            },
            syntax_text: t.syntax[0],
            syntax_keyword: t.syntax[1],
            syntax_builtin: t.syntax[2],
            syntax_string: t.syntax[3],
            syntax_number: t.syntax[4],
            syntax_comment: t.syntax[5],
            syntax_function: t.syntax[6],
            syntax_decorator: t.syntax[7],
            syntax_property: t.syntax[8],
            syntax_interpolation: t.syntax[9],
            ansi: t.ansi,
        }
    }

    /// 换算成 CPUI 的 [`Theme`]。
    ///
    /// 配色按编辑器的用途分组（标签、选区、行号、语法色……），CPUI 的 [`Theme`] 是
    /// 通用控件的设计令牌，两者按用途对应：窗口底色、卡片、正文、次要文字、边框、主按钮、
    /// 危险/成功/警告、遮罩和选区一一对上，其余（语法色、Git 色、行号）本项目用不到，留在
    /// [`Palette`] 里备将来使用。
    ///
    /// 尺寸沿用 CPUI 的默认值，只统一套上 `with_font_size(14).compact()`：与移植前的行为一致，
    /// 切换主题时布局不会跳动。次要文字会按 WCAG 4.5:1 校正，保证在卡片底色上可读。
    pub fn to_theme(&self) -> Theme {
        let dark = self.dark;
        let ink = if dark { WHITE } else { BLACK };
        let card = self.sidebar_bg;
        // 主按钮的悬停与按下：深色主题往白调、浅色主题往黑调，与 CPUI 自带的两套一致。
        let (accent_hover, accent_active) = if dark {
            (
                mix(WHITE, self.accent_fill, 0.18),
                mix(BLACK, self.accent_fill, 0.2),
            )
        } else {
            (
                mix(BLACK, self.accent_fill, 0.15),
                mix(BLACK, self.accent_fill, 0.25),
            )
        };
        let (danger_hover, danger_active) = if dark {
            (mix(WHITE, self.error, 0.18), mix(BLACK, self.error, 0.2))
        } else {
            (mix(BLACK, self.error, 0.15), mix(BLACK, self.error, 0.25))
        };
        let base = if dark { Theme::dark() } else { Theme::light() };
        Theme {
            background: self.frame_bg,
            foreground: self.text,
            surface: card,
            muted: self.group_bg,
            muted_foreground: readable(self.text_muted, card, 4.5),
            border: self.border,
            border_strong: mix(ink, card, 0.14),
            accent: self.accent_fill,
            accent_hover,
            accent_active,
            accent_foreground: self.text_on_accent,
            secondary: mix(ink, card, if dark { 0.10 } else { 0.08 }),
            secondary_foreground: self.text,
            danger: self.error,
            danger_hover,
            danger_active,
            danger_foreground: WHITE,
            success: self.git_added,
            success_foreground: if dark { WHITE } else { BLACK },
            warning: self.warning,
            warning_foreground: WHITE,
            ring: self.accent.alpha(if dark { 0.4 } else { 0.28 }),
            shadow: self.shadow,
            scrim: self.scrim,
            tooltip: self.popup_bg,
            tooltip_foreground: self.text,
            selection: self.selection,
            ..base
        }
        .with_font_size(14)
        .compact()
    }
}

/// 内置的浅色主题（默认「晴昼」）。
pub fn light() -> Theme {
    themes().resolve(false, None)
}

/// 内置的深色主题（默认「夜航」）。
pub fn dark() -> Theme {
    themes().resolve(true, None)
}

/// 按配置里的主题 id 取主题；未设置或 id 无效时回退到该外观的默认主题。
pub fn resolve(dark: bool, id: Option<&str>) -> Theme {
    themes().resolve(dark, id)
}

/// 设置里按外观分开保存的主题选择：浅色一套、深色一套。
///
/// 外观（跟随系统 / 浅色 / 深色）和主题是两件事：同一套主题在两种外观下各有一套，
/// 切外观时不必重新挑主题。默认即各自外观的默认主题。
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ThemeChoice {
    /// 浅色外观下用的主题 id。
    pub light: String,
    /// 深色外观下用的主题 id。
    pub dark: String,
}

impl Default for ThemeChoice {
    fn default() -> Self {
        Self {
            light: "day".to_owned(),
            dark: "night".to_owned(),
        }
    }
}

impl ThemeChoice {
    /// 该外观下实际生效的 CPUI 主题；id 不在内置列表里时回退到该外观的默认主题。
    pub fn theme(&self, dark: bool) -> Theme {
        let id = if dark { &self.dark } else { &self.light };
        themes().resolve(dark, Some(id))
    }

    /// 浅色与深色两套，供窗口的 `.themes()` 使用。
    pub fn pair(&self) -> (Theme, Theme) {
        (self.theme(false), self.theme(true))
    }

    /// 把浅色与深色主题立即应用到界面。
    ///
    /// 窗口的主题只在创建时从 [`root_options`](crate::app::root_options) 读一次，
    /// 在设置页换主题时必须显式重设，否则界面不会跟着变。
    pub fn apply(&self, ui: &mut cpui::Ui<'_>) {
        let (light, dark) = self.pair();
        ui.set_themes(light, dark);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_built_in_theme_builds_and_maps() {
        let themes = themes();
        // 浅色 8 套、深色 8 套，共 16 套。
        assert_eq!(themes.list(false).len(), 8);
        assert_eq!(themes.list(true).len(), 8);
        for dark in [false, true] {
            for entry in themes.list(dark) {
                assert_eq!(entry.palette.dark, dark, "{} 的外观不对", entry.id);
                let theme = entry.theme();
                // 底色、正文、卡片、强调色都来自这套配色，不是 CPUI 的默认值。
                assert_eq!(theme.background, entry.palette.frame_bg, "{}", entry.id);
                assert_eq!(theme.foreground, entry.palette.text, "{}", entry.id);
                assert_eq!(theme.surface, entry.palette.sidebar_bg, "{}", entry.id);
                assert_eq!(theme.accent, entry.palette.accent_fill, "{}", entry.id);
                assert_eq!(theme.danger, entry.palette.error, "{}", entry.id);
                assert_eq!(theme.success, entry.palette.git_added, "{}", entry.id);
                assert_eq!(theme.warning, entry.palette.warning, "{}", entry.id);
                assert_eq!(theme.selection, entry.palette.selection, "{}", entry.id);
            }
        }
    }

    #[test]
    fn ids_are_unique_and_defaults_resolve() {
        let themes = themes();
        let mut ids = std::collections::BTreeSet::new();
        for dark in [false, true] {
            for entry in themes.list(dark) {
                assert!(ids.insert(entry.id), "主题 id 重复：{}", entry.id);
            }
        }
        assert_eq!(ids.len(), 16);
        // 默认：浅色 day、深色 night。
        assert_eq!(themes.list(false)[0].id, "day");
        assert_eq!(themes.list(true)[0].id, "night");
        // 未知 id 或未设置都回退到该外观的默认主题。
        assert_eq!(themes.get(false, Some("nope")).id, "day");
        assert_eq!(themes.get(true, None).id, "night");
    }

    #[test]
    fn derived_layers_differ_from_the_base_colour() {
        // 悬停、选中、当前行都是叠出来的层次，不该与卡片底色相同。
        let palette = &super::palettes::NIGHT;
        assert_ne!(palette.hover, palette.sidebar_bg);
        assert_ne!(palette.selected, palette.sidebar_bg);
        assert_ne!(palette.border, palette.sidebar_bg);
        // 语法色与终端色都按基本颜色推算，长度固定。
        assert_eq!(palette.ansi.len(), 16);
    }
}
