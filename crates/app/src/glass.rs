//! Liquid Glass palette: translucent layers over the Mica backdrop, 1px light rims, accent tints.

use std::sync::Arc;

use gpui_kit::base::h_flex;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::prelude::*;
use gpui_kit::{App, Div, Entity, Focusable as _, Hsla, Window, hsla, px};

#[derive(Clone, Copy)]
pub struct Glass {
    pub base: Hsla,
    pub chrome: Hsla,
    pub panel: Hsla,
    pub editor: Hsla,
    pub overlay: Hsla,
    pub rim: Hsla,
    pub rim_strong: Hsla,
    pub text: Hsla,
    pub muted: Hsla,
    pub accent: Hsla,
    pub accent_tint: Hsla,
    pub hover: Hsla,
    pub status: Hsla,
    pub error: Hsla,
    pub warning: Hsla,
    /// Fill of text fields (macOS-style inset field).
    pub field: Hsla,
}

const ACCENT_H: f32 = 211. / 360.; // #0A84FF

impl Glass {
    pub fn new(dark: bool) -> Self {
        if dark {
            Self {
                base: hsla(225. / 360., 0.18, 0.07, 0.30),
                chrome: hsla(225. / 360., 0.16, 0.12, 0.42),
                panel: hsla(225. / 360., 0.14, 0.10, 0.48),
                editor: hsla(225. / 360., 0.14, 0.08, 0.78),
                overlay: hsla(225. / 360., 0.16, 0.14, 0.985),
                rim: hsla(0., 0., 1., 0.09),
                rim_strong: hsla(0., 0., 1., 0.16),
                text: hsla(0., 0., 0.92, 1.),
                muted: hsla(220. / 360., 0.08, 0.62, 1.),
                accent: hsla(ACCENT_H, 1., 0.52, 1.),
                accent_tint: hsla(ACCENT_H, 1., 0.52, 0.20),
                hover: hsla(0., 0., 1., 0.06),
                status: hsla(ACCENT_H, 1., 0.45, 0.85),
                error: hsla(0., 0.85, 0.62, 1.),
                warning: hsla(40. / 360., 0.95, 0.55, 1.),
                field: hsla(0., 0., 1., 0.07),
            }
        } else {
            Self {
                base: hsla(220. / 360., 0.25, 0.95, 0.30),
                chrome: hsla(220. / 360., 0.25, 0.97, 0.45),
                panel: hsla(220. / 360., 0.25, 0.98, 0.52),
                editor: hsla(0., 0., 1., 0.80),
                overlay: hsla(0., 0., 1., 0.96),
                rim: hsla(0., 0., 0., 0.08),
                rim_strong: hsla(0., 0., 0., 0.16),
                text: hsla(220. / 360., 0.20, 0.14, 1.),
                muted: hsla(220. / 360., 0.10, 0.45, 1.),
                accent: hsla(ACCENT_H, 1., 0.47, 1.),
                accent_tint: hsla(ACCENT_H, 1., 0.50, 0.14),
                hover: hsla(0., 0., 0., 0.05),
                status: hsla(ACCENT_H, 1., 0.45, 0.90),
                error: hsla(0., 0.75, 0.48, 1.),
                warning: hsla(35. / 360., 0.95, 0.42, 1.),
                field: hsla(0., 0., 0., 0.05),
            }
        }
    }
}

/// Switch gpui-component's theme and make its opaque surfaces transparent, so the window's
/// acrylic backdrop (real blur of what is behind the window) shows through our glass layers.
pub fn apply_theme(dark: bool, mono_font_size: f32, window: &mut Window, cx: &mut App) {
    Theme::change(if dark { ThemeMode::Dark } else { ThemeMode::Light }, Some(window), cx);
    let glass = Glass::new(dark);
    let clear = hsla(0., 0., 0., 0.);
    let theme = Theme::global_mut(cx);
    theme.mono_font_size = px(mono_font_size);
    macro_rules! set {
        ($($field:ident = $color:expr),* $(,)?) => {$(
            theme.colors.$field = $color;
            theme.tokens.$field = $color.into();
        )*};
    }
    set!(
        background = clear,
        title_bar = clear,
        sidebar = clear,
        tab_bar = clear,
        status_bar = clear,
        list = clear,
        list_even = clear,
        table = clear,
        popover = glass.overlay,
    );
    let mut highlight = (*theme.highlight_theme).clone();
    highlight.style.editor_background = Some(clear);
    theme.highlight_theme = Arc::new(highlight);
    window.refresh();
}

/// A macOS-style text field: rounded inset fill, hairline rim, soft accent focus ring.
pub fn field(input: &Entity<InputState>, glass: Glass, window: &Window, cx: &App) -> Div {
    let focused = input.read(cx).focus_handle(cx).is_focused(window);
    h_flex()
        .h(px(28.))
        .px_2()
        .rounded(px(7.))
        .bg(glass.field)
        .border_1()
        .border_color(if focused { glass.accent } else { glass.rim_strong })
        .when(focused, |d| d.shadow(vec![gpui_kit::BoxShadow {
            color: glass.accent_tint,
            offset: gpui_kit::point(px(0.), px(0.)),
            blur_radius: px(0.),
            spread_radius: px(3.),
            inset: false,
        }]))
        .child(Input::new(input).appearance(false).text_sm())
}
