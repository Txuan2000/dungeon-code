//! In-window Liquid Glass prompt, replacing the native Windows dialog for `window.prompt(...)`:
//! matches the app's look and stays inside the window (Enter = first button, Esc = last).

use gpui_kit::base::{h_flex, v_flex};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Icon, IconName, Sizable as _};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::glass::Glass;

pub fn init(cx: &mut App) {
    cx.set_prompt_builder(|level, message, detail, actions, handle, window, cx| {
        let view = cx.new(|cx| GlassPrompt {
            level,
            message: message.to_string().into(),
            detail: detail.map(|d| d.to_string().into()),
            actions: actions.iter().map(|a| a.label().clone()).collect(),
            focus: cx.focus_handle(),
        });
        handle.with_view(view, window, cx)
    });
}

struct GlassPrompt {
    level: PromptLevel,
    message: SharedString,
    detail: Option<SharedString>,
    actions: Vec<SharedString>,
    focus: FocusHandle,
}

impl EventEmitter<PromptResponse> for GlassPrompt {}

impl Focusable for GlassPrompt {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for GlassPrompt {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let glass = Glass::new(cx.theme().mode.is_dark());
        let (icon, color) = match self.level {
            PromptLevel::Critical => (IconName::CircleX, glass.error),
            PromptLevel::Warning => (IconName::TriangleAlert, glass.warning),
            _ => (IconName::Info, glass.accent),
        };
        let last = self.actions.len().saturating_sub(1);
        let buttons = self.actions.iter().enumerate().map(|(ix, label)| {
            Button::new(("prompt-btn", ix))
                .label(label.clone())
                .small()
                .when(ix == 0, |b| b.primary())
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(PromptResponse(ix))))
        });
        div()
            .id("glass-prompt")
            .track_focus(&self.focus)
            .size_full()
            .absolute()
            .top_0()
            .left_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(hsla(0., 0., 0., 0.35))
            .on_key_down(cx.listener(move |_, ev: &KeyDownEvent, _, cx| match ev.keystroke.key.as_str() {
                "enter" => cx.emit(PromptResponse(0)),
                "escape" => cx.emit(PromptResponse(last)),
                _ => {}
            }))
            .child(
                v_flex()
                    .w(px(420.))
                    .p_5()
                    .gap_3()
                    .rounded_xl()
                    .bg(glass.overlay)
                    .border_1()
                    .border_color(glass.rim_strong)
                    .shadow_xl()
                    .text_color(glass.text)
                    .child(
                        h_flex()
                            .gap_3()
                            .items_start()
                            .child(Icon::new(icon).size(px(22.)).text_color(color))
                            .child(
                                v_flex()
                                    .gap_1()
                                    .child(div().font_weight(FontWeight::SEMIBOLD).child(self.message.clone()))
                                    .children(self.detail.clone().map(|d| div().text_sm().text_color(glass.muted).child(d))),
                            ),
                    )
                    .child(h_flex().pt_2().gap_2().justify_end().children(buttons)),
            )
    }
}
