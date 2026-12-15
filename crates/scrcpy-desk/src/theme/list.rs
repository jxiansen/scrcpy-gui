//! 按外观分组的主题列表（去掉了插件主题与用户主题目录扫描——本项目只做内置主题）。

use super::Palette;
use super::palettes::*;
use crate::i18n::{Locale, Msg, t};

/// 一套内置主题：配置里用的标识、配色和显示名。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThemeEntry {
    /// 配置中的主题 id（如 `night`）。
    pub id: &'static str,
    /// 主题的配色。
    pub palette: &'static Palette,
    /// 显示名对应的文案；随界面语言取译文。
    pub name: Msg,
}

impl ThemeEntry {
    /// 设置里显示的主题名。
    pub fn name(self, locale: Locale) -> &'static str {
        t(locale, self.name)
    }

    /// 换算成 CPUI 的 [`cpui::Theme`]，可直接交给 `Context` 与窗口。
    pub fn theme(self) -> cpui::Theme {
        self.palette.to_theme()
    }
}

/// 内置主题的基本颜色、配色调整和显示名称。
struct BuiltIn {
    /// 配置文件中的主题 id。
    id: &'static str,
    /// 编译期算好的配色。
    palette: &'static Palette,
    /// 显示名对应的文案。
    name: Msg,
}

impl BuiltIn {
    const fn new(id: &'static str, palette: &'static Palette, name: Msg) -> Self {
        Self { id, palette, name }
    }
}

/// 16 套内置主题。浅色与深色各 8 套，顺序即设置页里的展示顺序：「晴昼」「宣纸」系列在前，
/// 其余按上游的排列，最后是「幕」系列。
static BUILT_INS: [BuiltIn; 16] = [
    BuiltIn::new("day", &DAY, Msg::ThemeDay),
    BuiltIn::new("xuan", &XUAN, Msg::ThemeXuan),
    BuiltIn::new("sky", &LIGHT, Msg::ThemeSky),
    BuiltIn::new("paper", &PAPER, Msg::ThemePaper),
    BuiltIn::new("vermilion", &VERMILION, Msg::ThemeVermilion),
    BuiltIn::new("mist", &MIST, Msg::ThemeMist),
    BuiltIn::new("veil-snow", &VEIL_SNOW, Msg::ThemeVeilSnow),
    BuiltIn::new("veil-linen", &VEIL_LINEN, Msg::ThemeVeilLinen),
    BuiltIn::new("night", &NIGHT, Msg::ThemeNight),
    BuiltIn::new("ridge", &RIDGE, Msg::ThemeRidge),
    BuiltIn::new("ink", &DARK, Msg::ThemeInk),
    BuiltIn::new("ember", &EMBER, Msg::ThemeEmber),
    BuiltIn::new("midnight", &MIDNIGHT, Msg::ThemeMidnight),
    BuiltIn::new("dusk", &DUSK, Msg::ThemeDusk),
    BuiltIn::new("veil-night", &VEIL_NIGHT, Msg::ThemeVeilNight),
    BuiltIn::new("veil-umber", &VEIL_UMBER, Msg::ThemeVeilUmber),
];

/// 浅色和深色主题的有序列表，每组的首项为默认主题。
#[derive(Debug, Clone, PartialEq)]
pub struct Themes {
    /// 浅色主题。
    light: Vec<ThemeEntry>,
    /// 深色主题。
    dark: Vec<ThemeEntry>,
}

impl Themes {
    /// 构建内置主题列表。
    pub fn built_in() -> Self {
        let mut themes = Self {
            light: Vec::new(),
            dark: Vec::new(),
        };
        for theme in &BUILT_INS {
            let entry = ThemeEntry {
                id: theme.id,
                palette: theme.palette,
                name: theme.name,
            };
            let list = if theme.palette.dark {
                &mut themes.dark
            } else {
                &mut themes.light
            };
            list.push(entry);
        }
        themes
    }

    /// 返回对应外观的主题列表。
    pub fn list(&self, dark: bool) -> &[ThemeEntry] {
        if dark { &self.dark } else { &self.light }
    }

    /// 按 id 取主题；找不到时回退到该外观的默认主题。
    pub fn get(&self, dark: bool, id: Option<&str>) -> ThemeEntry {
        id.and_then(|id| self.list(dark).iter().find(|theme| theme.id == id).copied())
            .unwrap_or_else(|| self.list(dark)[0])
    }

    /// 把配置里的主题 id 换算成 CPUI 主题。未设置或 id 无效时用该外观的默认主题。
    pub fn resolve(&self, dark: bool, id: Option<&str>) -> cpui::Theme {
        self.get(dark, id).theme()
    }
}

/// 全量的内置主题，进程里只算一次。
pub fn themes() -> &'static Themes {
    static THEMES: std::sync::OnceLock<Themes> = std::sync::OnceLock::new();
    THEMES.get_or_init(Themes::built_in)
}
