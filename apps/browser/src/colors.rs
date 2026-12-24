//! 浏览器 Chrome UI 颜色（随 `prefers-color-scheme` / 系统主题切换）
//!
//! 「Quiet」设计体系（D 方案）：暖纸色单表面 + 墨色（亮）/ 纸白（暗）唯一强调色。
//! 亮暗两套必须逐字段成对定义；完整 token 对照见
//! `design/browser-ui-redesign.html` 方向 D 的 token 表。

use zero_engine::PrefersColorSchemeValue;
use zero_render_foundation::color::Color;

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color { r, g, b, a: 255 }
}

const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color {
    Color { r, g, b, a }
}

/// 浏览器外壳配色方案。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChromePalette {
    pub background: Color,
    pub tab_bar_bg: Color,
    pub toolbar_bg: Color,
    pub tab_active_bg: Color,
    pub tab_hover_bg: Color,
    pub tab_text: Color,
    pub tab_close: Color,
    /// 相邻非激活标签之间的竖线分隔
    pub tab_separator: Color,
    pub tab_crashed: Color,
    pub tab_attention: Color,
    pub address_bar_bg: Color,
    pub address_bar_bg_focused: Color,
    pub address_bar_border: Color,
    pub address_bar_border_focused: Color,
    pub address_bar_text: Color,
    pub address_bar_placeholder: Color,
    pub address_bar_selection_bg: Color,
    pub address_bar_insecure: Color,
    pub address_bar_internal: Color,
    pub address_bar_secure: Color,
    pub text_selection_bg: Color,
    pub page_bg: Color,
    pub nav_button: Color,
    pub nav_button_disabled: Color,
    pub nav_button_pressed: Color,
    pub separator: Color,
    pub loading_indicator: Color,
    pub page_title: Color,
    pub page_url: Color,
    pub page_hint: Color,
    pub status_text: Color,
    pub autocomplete_bg: Color,
    pub autocomplete_hover_bg: Color,
    pub autocomplete_selected_bg: Color,
    pub autocomplete_text: Color,
    pub autocomplete_url: Color,
    pub autocomplete_bookmark: Color,
    pub find_bar_bg: Color,
    pub find_bar_border: Color,
    pub find_bar_text: Color,
    pub find_match_text: Color,
    pub find_active_option_bg: Color,
    pub find_active_option_text: Color,
    /// 页面内查找：非当前匹配淡黄底。
    pub find_other_match_bg: Color,
    /// 页面内查找：当前匹配橙底。
    pub find_current_match_bg: Color,
    /// 页面内查找：当前匹配描边。
    pub find_current_match_border: Color,
    pub new_tab_button: Color,
    pub window_control_hover: Color,
    pub window_control_close_hover: Color,
    pub window_control_icon: Color,
    pub context_menu_bg: Color,
    pub context_menu_hover_bg: Color,
    pub context_menu_text: Color,
    pub context_menu_separator: Color,
    pub bookmarks_bar_bg: Color,
    pub bookmarks_bar_text: Color,
    pub bookmarks_bar_hover_bg: Color,
    pub bookmarks_bar_icon: Color,
    pub download_bar_bg: Color,
    pub download_bar_fill: Color,
    pub download_bar_text: Color,
    /// 页面滚动条轨道（overlay 风格默认透明）
    pub scrollbar_track: Color,
    /// 页面滚动条滑块
    pub scrollbar_thumb: Color,
    /// 页面滚动条滑块 hover
    pub scrollbar_thumb_hover: Color,
    /// 页面滚动条滑块拖拽
    pub scrollbar_thumb_active: Color,
    /// Wayland 无系统装饰时，非最大化窗口外框描边
    pub window_frame_border: Color,
    /// 窗口非激活（失焦）时的 chrome 背景色（标签栏 + 工具栏统一变灰）
    pub chrome_inactive_bg: Color,
    /// 窗口非激活时的地址栏边框色（弱化焦点感知）
    pub address_bar_border_inactive: Color,
}

impl ChromePalette {
    /// 按颜色方案返回 Chrome 配色。
    pub fn for_scheme(scheme: PrefersColorSchemeValue) -> Self {
        match scheme {
            PrefersColorSchemeValue::Dark => Self::dark(),
            PrefersColorSchemeValue::Light => Self::light(),
        }
    }

    /// 亮色「Quiet」配色：暖纸色单表面（`#F5F4F1`）+ 墨色强调（`#1B1A18`）。
    ///
    /// 约定：`background`/`tab_bar_bg`/`toolbar_bg` 统一为同一张纸色表面；
    /// `tab_active_bg` 与 `page_bg` 同色（活动标签与页面连续）；
    /// `address_bar_bg` 与 `page_bg` 同色；强调色只有墨色一种。
    pub const fn light() -> Self {
        Self {
            background: rgb(245, 244, 241),
            tab_bar_bg: rgb(245, 244, 241),
            toolbar_bg: rgb(245, 244, 241),
            tab_active_bg: rgb(255, 255, 255),
            tab_hover_bg: rgba(27, 26, 24, 13),
            tab_text: rgb(27, 26, 24),
            tab_close: rgb(122, 118, 110),
            // Quiet 体系以行距/色块分隔，不再绘制竖线分隔。
            tab_separator: rgba(0, 0, 0, 0),
            tab_crashed: rgb(192, 57, 43),
            tab_attention: rgb(168, 91, 15),
            address_bar_bg: rgb(255, 255, 255),
            address_bar_bg_focused: rgb(255, 255, 255),
            address_bar_border: rgba(27, 26, 24, 23),
            address_bar_border_focused: rgb(27, 26, 24),
            address_bar_text: rgb(27, 26, 24),
            address_bar_placeholder: rgb(122, 118, 110),
            address_bar_selection_bg: rgba(27, 26, 24, 36),
            address_bar_insecure: rgb(168, 91, 15),
            address_bar_internal: rgb(122, 118, 110),
            address_bar_secure: rgb(35, 122, 60),
            text_selection_bg: rgba(27, 26, 24, 90),
            page_bg: rgb(255, 255, 255),
            nav_button: rgb(122, 118, 110),
            nav_button_disabled: rgb(185, 181, 172),
            nav_button_pressed: rgba(27, 26, 24, 18),
            separator: rgba(27, 26, 24, 23),
            loading_indicator: rgb(27, 26, 24),
            page_title: rgb(27, 26, 24),
            page_url: rgb(122, 118, 110),
            page_hint: rgb(150, 146, 138),
            status_text: rgb(122, 118, 110),
            autocomplete_bg: rgb(255, 255, 255),
            autocomplete_hover_bg: rgba(27, 26, 24, 13),
            autocomplete_selected_bg: rgba(27, 26, 24, 18),
            autocomplete_text: rgb(27, 26, 24),
            autocomplete_url: rgb(122, 118, 110),
            autocomplete_bookmark: rgb(168, 91, 15),
            find_bar_bg: rgba(255, 255, 255, 247),
            find_bar_border: rgba(27, 26, 24, 23),
            find_bar_text: rgb(27, 26, 24),
            find_match_text: rgb(122, 118, 110),
            find_active_option_bg: rgb(27, 26, 24),
            find_active_option_text: rgb(255, 255, 255),
            find_other_match_bg: rgba(255, 215, 90, 110),
            find_current_match_bg: rgba(255, 150, 50, 160),
            find_current_match_border: rgba(230, 120, 20, 220),
            new_tab_button: rgb(122, 118, 110),
            window_control_hover: rgba(27, 26, 24, 18),
            window_control_close_hover: rgb(196, 55, 43),
            window_control_icon: rgb(122, 118, 110),
            context_menu_bg: rgb(255, 255, 255),
            context_menu_hover_bg: rgba(27, 26, 24, 13),
            context_menu_text: rgb(27, 26, 24),
            context_menu_separator: rgba(27, 26, 24, 18),
            bookmarks_bar_bg: rgb(245, 244, 241),
            bookmarks_bar_text: rgb(87, 83, 74),
            bookmarks_bar_hover_bg: rgba(27, 26, 24, 13),
            bookmarks_bar_icon: rgb(168, 91, 15),
            download_bar_bg: rgb(245, 244, 241),
            download_bar_fill: rgb(27, 26, 24),
            download_bar_text: rgb(27, 26, 24),
            scrollbar_track: rgba(0, 0, 0, 0),
            // overlay 风格半透明滑块：默认更柔和（墨色低透明），hover/active 递进加深。
            scrollbar_thumb: rgba(27, 26, 24, 60),
            scrollbar_thumb_hover: rgba(27, 26, 24, 110),
            scrollbar_thumb_active: rgba(27, 26, 24, 160),
            window_frame_border: rgb(201, 196, 187),
            chrome_inactive_bg: rgb(235, 234, 230),
            address_bar_border_inactive: rgba(27, 26, 24, 14),
        }
    }

    /// 深色「Quiet」配色：暖黑单表面（`#1C1B19`）+ 纸白强调（`#ECEAE6`）。
    ///
    /// 与 [`Self::light`] 逐字段成对定义：表面层次关系、同色约定一致，
    /// 仅明度反转，不存在暗色专属的结构性差异。
    pub const fn dark() -> Self {
        Self {
            background: rgb(28, 27, 25),
            tab_bar_bg: rgb(28, 27, 25),
            toolbar_bg: rgb(28, 27, 25),
            tab_active_bg: rgb(39, 38, 35),
            tab_hover_bg: rgba(236, 234, 230, 15),
            tab_text: rgb(236, 234, 230),
            tab_close: rgb(150, 146, 137),
            tab_separator: rgba(0, 0, 0, 0),
            tab_crashed: rgb(224, 96, 82),
            tab_attention: rgb(210, 154, 74),
            address_bar_bg: rgb(39, 38, 35),
            address_bar_bg_focused: rgb(39, 38, 35),
            address_bar_border: rgba(236, 234, 230, 26),
            address_bar_border_focused: rgb(236, 234, 230),
            address_bar_text: rgb(236, 234, 230),
            address_bar_placeholder: rgb(150, 146, 137),
            address_bar_selection_bg: rgba(236, 234, 230, 38),
            address_bar_insecure: rgb(210, 154, 74),
            address_bar_internal: rgb(150, 146, 137),
            address_bar_secure: rgb(76, 159, 107),
            text_selection_bg: rgba(236, 234, 230, 90),
            page_bg: rgb(39, 38, 35),
            nav_button: rgb(150, 146, 137),
            nav_button_disabled: rgb(92, 89, 82),
            nav_button_pressed: rgba(236, 234, 230, 18),
            separator: rgba(236, 234, 230, 26),
            loading_indicator: rgb(236, 234, 230),
            page_title: rgb(236, 234, 230),
            page_url: rgb(150, 146, 137),
            page_hint: rgb(125, 122, 114),
            status_text: rgb(150, 146, 137),
            autocomplete_bg: rgb(39, 38, 35),
            autocomplete_hover_bg: rgba(236, 234, 230, 15),
            autocomplete_selected_bg: rgba(236, 234, 230, 18),
            autocomplete_text: rgb(236, 234, 230),
            autocomplete_url: rgb(150, 146, 137),
            autocomplete_bookmark: rgb(210, 154, 74),
            find_bar_bg: rgba(39, 38, 35, 247),
            find_bar_border: rgba(236, 234, 230, 26),
            find_bar_text: rgb(236, 234, 230),
            find_match_text: rgb(150, 146, 137),
            find_active_option_bg: rgb(236, 234, 230),
            find_active_option_text: rgb(28, 27, 25),
            find_other_match_bg: rgba(255, 215, 90, 110),
            find_current_match_bg: rgba(255, 150, 50, 160),
            find_current_match_border: rgba(230, 120, 20, 220),
            new_tab_button: rgb(150, 146, 137),
            window_control_hover: rgba(236, 234, 230, 18),
            window_control_close_hover: rgb(224, 96, 82),
            window_control_icon: rgb(150, 146, 137),
            context_menu_bg: rgb(39, 38, 35),
            context_menu_hover_bg: rgba(236, 234, 230, 15),
            context_menu_text: rgb(236, 234, 230),
            context_menu_separator: rgba(236, 234, 230, 18),
            bookmarks_bar_bg: rgb(28, 27, 25),
            bookmarks_bar_text: rgb(181, 177, 168),
            bookmarks_bar_hover_bg: rgba(236, 234, 230, 15),
            bookmarks_bar_icon: rgb(210, 154, 74),
            download_bar_bg: rgb(28, 27, 25),
            download_bar_fill: rgb(236, 234, 230),
            download_bar_text: rgb(236, 234, 230),
            scrollbar_track: rgba(0, 0, 0, 0),
            scrollbar_thumb: rgba(236, 234, 230, 70),
            scrollbar_thumb_hover: rgba(236, 234, 230, 120),
            scrollbar_thumb_active: rgba(236, 234, 230, 170),
            window_frame_border: rgb(74, 71, 65),
            chrome_inactive_bg: rgb(33, 31, 29),
            address_bar_border_inactive: rgba(236, 234, 230, 15),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_and_dark_palettes_differ() {
        let light = ChromePalette::light();
        let dark = ChromePalette::dark();
        assert_ne!(light.tab_bar_bg, dark.tab_bar_bg);
        assert_ne!(light.tab_text, dark.tab_text);
        assert_ne!(light.background, dark.background);
    }

    /// Quiet 体系核心约定：chrome 统一单表面，活动标签与页面底色同色
    /// （标签“连页面”），地址栏与页面同底（亮色白、暗色抬起面）。
    #[test]
    fn quiet_single_surface_and_active_tab_merges_with_page() {
        for (name, palette) in [("light", ChromePalette::light()), ("dark", ChromePalette::dark())] {
            assert_eq!(palette.background, palette.tab_bar_bg, "{name}: 单表面");
            assert_eq!(palette.background, palette.toolbar_bg, "{name}: 单表面");
            assert_eq!(palette.tab_active_bg, palette.page_bg, "{name}: 活动标签连页面");
            assert_eq!(palette.address_bar_bg, palette.page_bg, "{name}: 地址栏同页面底");
            // 强调色唯一：加载指示与聚焦边框同色。
            assert_eq!(palette.loading_indicator, palette.address_bar_border_focused);
        }
    }

    #[test]
    fn for_scheme_selects_palette() {
        assert_eq!(
            ChromePalette::for_scheme(PrefersColorSchemeValue::Light),
            ChromePalette::light()
        );
        assert_eq!(
            ChromePalette::for_scheme(PrefersColorSchemeValue::Dark),
            ChromePalette::dark()
        );
    }
}
