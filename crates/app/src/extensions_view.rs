//! Extensions sidebar: installed VS Code extensions, what they contribute, and icon theme choice.

use gpui_kit::assets::IconName as AssetIcon;
use gpui_kit::base::{h_flex, v_flex};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Icon, Sizable as _};
use gpui_kit::prelude::*;
use gpui_kit::*;

use dng_app::vscode_ext::{Extension, Source};

use crate::glass::Glass;
use crate::workspace::Workspace;

/// shortcut: only the first 300 matches are listed; add virtualization if lists grow larger.
const MAX_ROWS: usize = 300;

impl Workspace {
    pub fn render_extensions(&self, glass: Glass, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let filter = self.ext_filter.read(cx).value().to_lowercase();
        let matches = |e: &Extension| {
            filter.is_empty()
                || e.display_name.to_lowercase().contains(&filter)
                || e.id.to_lowercase().contains(&filter)
                || e.description.to_lowercase().contains(&filter)
        };
        let group = |src: Source| self.extensions.iter().filter(|e| e.source == src && matches(e)).collect::<Vec<&Extension>>();
        let (own, user, builtin) = (group(Source::DngCode), group(Source::User), group(Source::VsCodeBuiltin));
        let active_icons = self.icon_theme.as_ref().map(|t| t.id.clone());
        let header = |title: String| div().px_4().pt_3().pb_1().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(glass.muted).child(title);
        let mut list = v_flex();
        for (title, items) in [("DNG-CODE · DUNGEON", own), ("ĐÃ CÀI", user), ("CÓ SẴN TRONG VS CODE", builtin)] {
            if items.is_empty() {
                continue;
            }
            list = list.child(header(format!("{title} ({})", items.len())));
            for (i, e) in items.into_iter().take(MAX_ROWS).enumerate() {
                list = list.child(self.extension_card(e, (title, i), glass, active_icons.as_deref(), cx));
            }
        }
        if self.extensions.is_empty() {
            list = list.child(div().px_4().py_2().text_sm().text_color(glass.muted).child("Đang quét extension của VS Code..."));
        }
        v_flex()
            .size_full()
            .gap_2()
            .child(div().px_3().child(crate::glass::field(&self.ext_filter, glass, window, cx)))
            .child(div().id("ext-list").flex_1().overflow_y_scroll().child(list))
    }

    fn extension_card(&self, e: &Extension, key: (&'static str, usize), glass: Glass, active_icons: Option<&str>, cx: &mut Context<Self>) -> impl IntoElement {
        let icon = match &e.icon {
            Some(path) => img(path.clone()).size(px(36.)).rounded(px(6.)).flex_none().into_any_element(),
            None => div()
                .size(px(36.))
                .flex_none()
                .rounded(px(6.))
                .bg(glass.hover)
                .flex()
                .items_center()
                .justify_center()
                .text_color(glass.muted)
                .child(Icon::new(AssetIcon::Blocks).size(px(20.)))
                .into_any_element(),
        };
        let badge = |label: String| div().px_1p5().rounded(px(4.)).bg(glass.hover).text_xs().text_color(glass.muted).child(label);
        let mut badges = h_flex().gap_1().flex_wrap();
        if !e.icon_themes.is_empty() {
            badges = badges.child(badge("Icon theme".into()));
        }
        if !e.color_themes.is_empty() {
            badges = badges.child(badge(format!("{} color theme", e.color_themes.len())));
        }
        if !e.languages.is_empty() {
            badges = badges.child(badge(format!("{} ngôn ngữ", e.languages.len())));
        }
        if e.grammars > 0 {
            badges = badges.child(badge(format!("{} grammar", e.grammars)));
        }
        if e.snippets > 0 {
            badges = badges.child(badge("Snippets".into()));
        }
        if e.dungeon.is_some() {
            badges = badges.child(badge("Dungeon".into()));
        } else if e.main.is_some() {
            badges = badges.child(badge("JavaScript · Node".into()));
        }
        if self.ext_is_running(&e.id) {
            badges = badges.child(div().px_1p5().rounded(px(4.)).bg(glass.accent_tint).text_xs().text_color(glass.accent).child("đang chạy"));
        }
        // Icon-theme extensions get a "use" button per theme they contribute.
        let theme_buttons = e.icon_themes.iter().enumerate().map(|(ti, t)| {
            let id = t.id.clone();
            let active = active_icons == Some(t.id.as_str());
            Button::new(SharedString::from(format!("use-icons-{}-{}-{ti}", key.0, key.1)))
                .label(if active { format!("✓ {}", t.label) } else { format!("Dùng: {}", t.label) })
                .xsmall()
                .when(active, |b| b.primary())
                .when(!active, |b| b.ghost())
                .on_click(cx.listener(move |this, _, _, cx| this.set_icon_theme(&id, true, cx)))
        });
        // Extensions with code (Dungeon / JS) can be turned on and off.
        let toggle = (e.dungeon.is_some() || e.main.is_some()).then(|| {
            let (id, on) = (e.id.clone(), self.ext_enabled(e));
            Button::new(SharedString::from(format!("toggle-{}-{}", key.0, key.1)))
                .label(if on { "Tắt" } else { "Bật" })
                .xsmall()
                .when(!on, |b| b.primary())
                .when(on, |b| b.ghost())
                .on_click(cx.listener(move |this, _, _, cx| this.set_ext_enabled(&id, !on, cx)))
        });
        h_flex()
            .id(SharedString::from(format!("ext-{}-{}", key.0, key.1)))
            .px_3()
            .py_2()
            .gap_3()
            .items_start()
            .rounded(px(8.))
            .hover(|s| s.bg(glass.hover))
            .child(icon)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(
                        h_flex()
                            .gap_2()
                            .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).overflow_hidden().whitespace_nowrap().child(e.display_name.clone()))
                            .child(div().text_xs().text_color(glass.muted).child(e.version.clone())),
                    )
                    .child(div().text_xs().text_color(glass.muted).overflow_hidden().whitespace_nowrap().child(e.description.clone()))
                    .child(div().text_xs().text_color(glass.muted).child(e.publisher.clone()))
                    .child(badges)
                    .child(h_flex().gap_1().flex_wrap().children(toggle).children(theme_buttons)),
            )
    }
}
