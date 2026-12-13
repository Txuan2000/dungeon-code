//! Sidebar views (Search, Source Control) and the bottom panel (Terminal, Problems, Output, Settings).

use std::path::PathBuf;

use gpui_kit::base::{h_flex, v_flex};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Icon, IconName, Sizable as _};
use gpui_kit::prelude::*;
use gpui_kit::*;

use dng_app::log::{LogLevel, Severity};

use crate::glass::Glass;
use crate::workspace::{PanelTab, RunCheck, SwitchTheme, Workspace};

impl Workspace {
    pub fn render_search(&self, glass: Glass, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let q = self.search.query();
        let toggle = |id: &'static str, label: &'static str, on: bool| {
            Button::new(id).label(label).xsmall().compact().when(on, |b| b.primary()).when(!on, |b| b.ghost())
        };
        let mut body = v_flex().gap_1();
        if self.searching {
            body = body.child(div().px_4().text_xs().text_color(glass.muted).child("Đang tìm..."));
        } else if let Some(err) = self.search.error() {
            body = body.child(div().px_4().text_xs().text_color(glass.error).child(err.to_string()));
        } else if let Some(result) = self.search.result() {
            body = body.child(div().px_4().text_xs().text_color(glass.muted).child(format!("{} kết quả", result.matches.len())));
            for (fi, (file, matches)) in self.search.matches_by_file().into_iter().take(200).enumerate() {
                let rel = file.strip_prefix(&self.root).unwrap_or(&file).to_string_lossy().to_string();
                body = body.child(
                    h_flex()
                        .px_3()
                        .gap_1()
                        .text_sm()
                        .child(Icon::new(IconName::File).xsmall())
                        .child(rel)
                        .child(div().text_xs().text_color(glass.muted).child(format!("({})", matches.len()))),
                );
                for (mi, m) in matches.into_iter().take(50).enumerate() {
                    let (path, line, col): (PathBuf, usize, usize) = (m.file.clone(), m.line, m.column);
                    body = body.child(
                        div()
                            .id(("sr", fi * 1000 + mi))
                            .pl_8()
                            .pr_2()
                            .text_xs()
                            .text_color(glass.muted)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .rounded_sm()
                            .hover(|s| s.bg(glass.hover).text_color(glass.text))
                            .child(format!("{}: {}", line, m.text.trim()))
                            .on_click(cx.listener(move |this, _, window, cx| this.open_at(path.clone(), line, col, window, cx))),
                    );
                }
            }
        }
        v_flex()
            .size_full()
            .gap_2()
            .child(div().px_3().child(crate::glass::field(&self.search_input, glass, window, cx)))
            .child(
                h_flex()
                    .px_3()
                    .gap_1()
                    .child(toggle("s-case", "Aa", q.case_sensitive).on_click(cx.listener(|this, _, _, cx| {
                        let v = !this.search.query().case_sensitive;
                        this.search.set_case_sensitive(v);
                        this.run_search(cx);
                    })))
                    .child(toggle("s-regex", ".*", q.regex).on_click(cx.listener(|this, _, _, cx| {
                        let v = !this.search.query().regex;
                        this.search.set_regex(v);
                        this.run_search(cx);
                    }))),
            )
            .child(div().id("search-results").flex_1().overflow_y_scroll().child(body))
    }

    pub fn render_git(&self, glass: Glass, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = self.git_status.iter().enumerate().map(|(i, (code, rel))| {
            let path = self.root.join(rel);
            let color = match code.trim() {
                "M" | "MM" => glass.warning,
                "D" => glass.error,
                _ => hsla(140. / 360., 0.6, 0.5, 1.),
            };
                let staged = dng_app::git_ops::is_staged(code);
                let rel_clone = rel.clone();
            h_flex()
                .id(("git", i))
                .px_4()
                .gap_2()
                .text_sm()
                .rounded_sm()
                .hover(|s| s.bg(glass.hover))
                .child(div().w(px(22.)).text_xs().text_color(color).child(code.trim().to_string()))
                .child(rel.clone())
                    .child(Button::new(("git-stage", i)).icon(if staged { IconName::Minus } else { IconName::Plus }).ghost().xsmall().on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        if staged {
                            if let Err(e) = dng_app::git_ops::unstage(&this.root, &rel_clone) {
                                this.output.error(e);
                        }
                        } else {
                            if let Err(e) = dng_app::git_ops::stage(&this.root, &rel_clone) {
                                this.output.error(e);
                        }
                        }
                        this.refresh_git();
                        cx.notify();
                    })))
                .on_click(cx.listener(move |this, _, window, cx| {
                    if path.is_file() {
                        this.open_path(path.clone(), window, cx);
                    }
                }))
        });
        v_flex()
            .size_full()
            .child(
                h_flex()
                    .px_4()
                    .pb_2()
                    .gap_2()
                    .text_xs()
                    .text_color(glass.muted)
                    .child(if self.git_branch.is_empty() {
                        "Thư mục này không phải git repository.".to_string()
                    } else {
                        format!("Nhánh {} · {} thay đổi", self.git_branch, self.git_status.len())
                    })
                    .child(Button::new("git-refresh").icon(IconName::RefreshCw).ghost().xsmall().on_click(cx.listener(|this, _, _, cx| {
                        this.refresh_git();
                        cx.notify();
                    }))),
                                    )
                                    .child(h_flex().px_3().pb_2().gap_2().child(div().flex_1().child(crate::glass::field(&self.commit_input, glass, window, cx))).child(Button::new("git-commit").label("Commit").xsmall().on_click(cx.listener(|this, _, window, cx| this.do_commit(window, cx)))))
                                    .child(div().id("git-list").flex_1().overflow_y_scroll().children(rows))
    }

    pub fn render_panel(&self, glass: Glass, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tab_btn = |id: &'static str, label: String, tab: PanelTab, this: &Self, cx: &mut Context<Self>| {
            let active = this.panel_tab == tab;
            div()
                .id(id)
                .px_2()
                .py_1()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if active { glass.text } else { glass.muted })
                .when(active, |d| d.border_b_1().border_color(glass.accent))
                .hover(|s| s.text_color(glass.text))
                .child(label)
                .on_click(cx.listener(move |this, _, window, cx| this.show_panel(tab, window, cx)))
        };
        let body = match self.panel_tab {
            PanelTab::Terminal => self.render_terminal(glass, cx).into_any_element(),
            PanelTab::Problems => self.render_problems(glass, cx).into_any_element(),
            PanelTab::Output => self.render_output(glass, cx).into_any_element(),
        };
        v_flex()
            .size_full()
            .bg(glass.panel)
            .border_t_1()
            .border_color(glass.rim_strong)
            .child(
                h_flex()
                    .px_3()
                    .gap_3()
                    .h(px(32.))
                    .child(tab_btn("pt-term", "TERMINAL".into(), PanelTab::Terminal, self, cx))
                    .child(tab_btn("pt-prob", format!("PROBLEMS ({})", self.problems.len()), PanelTab::Problems, self, cx))
                    .child(tab_btn("pt-out", "OUTPUT".into(), PanelTab::Output, self, cx))
                    .child(div().flex_1())
                    .child(Button::new("panel-close").icon(IconName::Close).ghost().xsmall().on_click(cx.listener(|this, _, _, cx| {
                        this.panel_open = false;
                        cx.notify();
                    }))),
            )
            .child(div().flex_1().overflow_hidden().child(body))
    }

    fn render_terminal(&self, glass: Glass, cx: &mut Context<Self>) -> impl IntoElement {
        let title = self.terminal.as_ref().map(|t| t.read(cx).title.clone()).filter(|t| !t.is_empty());
        let body = match (&self.terminal, &self.terminal_error) {
            (Some(t), _) => t.clone().into_any_element(),
            (None, Some(e)) => div().p_3().text_sm().text_color(glass.error).child(e.clone()).into_any_element(),
            (None, None) => div().into_any_element(),
        };
        v_flex()
            .size_full()
            .child(
                h_flex()
                    .px_3()
                    .gap_1()
                    .text_xs()
                    .text_color(glass.muted)
                    .child(div().flex_1().overflow_hidden().whitespace_nowrap().child(title.unwrap_or_else(|| "Shell".into())))
                    .child(Button::new("term-new").icon(IconName::Plus).ghost().xsmall().tooltip("Phiên terminal mới").on_click(cx.listener(|this, _, window, cx| {
                        this.terminal = None;
                        this.show_panel(PanelTab::Terminal, window, cx);
                    })))
                    .child(Button::new("term-ext").icon(IconName::ExternalLink).ghost().xsmall().tooltip("Mở terminal của hệ thống tại thư mục này").on_click(cx.listener(|this, _, window, cx| {
                        if let Err(e) = crate::terminal_view::open_external(&this.root) {
                            this.report(format!("Không mở được terminal hệ thống: {e}"), window, cx);
                        }
                    }))),
            )
            .child(div().flex_1().overflow_hidden().child(body))
    }

    fn render_problems(&self, glass: Glass, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = self.problems.iter().enumerate().map(|(i, p)| {
            let (icon, color) = match p.severity {
                Severity::Error => (IconName::CircleX, glass.error),
                Severity::Warning => (IconName::TriangleAlert, glass.warning),
            };
            let (path, line, col) = (p.file.clone(), p.line, p.column);
            let rel = p.file.strip_prefix(&self.root).unwrap_or(&p.file).to_string_lossy().to_string();
            h_flex()
                .id(("prob", i))
                .px_3()
                .gap_2()
                .text_sm()
                .rounded_sm()
                .hover(|s| s.bg(glass.hover))
                .child(Icon::new(icon).xsmall().text_color(color))
                .child(div().flex_1().overflow_hidden().whitespace_nowrap().child(p.message.clone()))
                .child(div().text_xs().text_color(glass.muted).child(format!("{rel}:{line}:{col}")))
                .on_click(cx.listener(move |this, _, window, cx| this.open_at(path.clone(), line, col, window, cx)))
        });
        v_flex()
            .size_full()
            .child(
                h_flex().px_3().pb_1().gap_2().child(
                    Button::new("run-check")
                        .label(if self.checking { "Đang chạy cargo check..." } else { "Chạy cargo check" })
                        .xsmall()
                        .loading(self.checking)
                        .on_click(cx.listener(|this, _, window, cx| this.run_check(&RunCheck, window, cx))),
                ),
            )
            .child(div().id("prob-list").flex_1().overflow_y_scroll().children(rows).when(self.problems.is_empty(), |d| {
                d.child(div().px_3().text_sm().text_color(glass.muted).child("Không có vấn đề nào."))
            }))
    }

    fn render_output(&self, glass: Glass, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .id("output-panel")
            .size_full()
            .child(
                h_flex()
                    .justify_between()
                    .px_3()
                    .py_1()
                    .border_b_1()
                    .border_color(glass.rim_strong)
                    .child(div().text_xs().text_color(glass.muted).child("Output"))
                    .child(
                        Button::new("clear-output")
                            .label("Xóa")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.output.clear();
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .id("output")
                    .flex_1()
                    .px_3()
                    .overflow_y_scroll()
                    .text_xs()
                    .children(self.output.entries().iter().map(|e| {
                        let color = match e.level {
                            LogLevel::Info => glass.text,
                            LogLevel::Warn => glass.warning,
                            LogLevel::Error => glass.error,
                        };
                        h_flex().gap_2().child(div().text_color(glass.muted).child(e.timestamp.clone())).child(div().text_color(color).child(e.message.clone()))
                    })),
            )
    }

    /// Settings page shown as an editor tab: grouped rows, macOS-style switches and steppers.
    pub fn render_settings_page(&self, glass: Glass, cx: &mut Context<Self>) -> impl IntoElement {
        let s = &self.settings;
        let section = |title: &'static str| {
            div().pt_6().pb_2().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(glass.muted).child(title)
        };
        let row = |label: &'static str, key: &'static str, desc: &'static str, control: AnyElement| {
            h_flex()
                .py_3()
                .gap_6()
                .border_b_1()
                .border_color(glass.rim)
                .child(
                    v_flex()
                        .flex_1()
                        .gap_0p5()
                        .child(h_flex().gap_2().child(div().text_sm().font_weight(FontWeight::MEDIUM).child(label)).child(div().text_xs().text_color(glass.muted).child(key)))
                        .child(div().text_xs().text_color(glass.muted).child(desc)),
                )
                .child(control)
        };
        let stepper = |id: &'static str, value: String, dec: fn(&mut Workspace), inc: fn(&mut Workspace), cx: &mut Context<Self>| {
            h_flex()
                .h(px(28.))
                .rounded(px(7.))
                .bg(glass.field)
                .border_1()
                .border_color(glass.rim_strong)
                .child(Button::new((id, 0usize)).icon(IconName::Minus).ghost().xsmall().on_click(cx.listener(move |this, _, window, cx| {
                    dec(this);
                    this.apply_editor_settings(window, cx);
                })))
                .child(div().w(px(36.)).text_center().text_sm().child(value))
                .child(Button::new((id, 1usize)).icon(IconName::Plus).ghost().xsmall().on_click(cx.listener(move |this, _, window, cx| {
                    inc(this);
                    this.apply_editor_settings(window, cx);
                })))
                .into_any_element()
        };
        let switch = |id: &'static str, on: bool, flip: fn(&mut Workspace), cx: &mut Context<Self>| {
            let view = cx.entity().downgrade();
            Switch::new(id)
                .checked(on)
                .on_click(move |_, window, cx| {
                    view.update(cx, |this, cx| {
                        flip(this);
                        this.apply_editor_settings(window, cx);
                    })
                    .ok();
                })
                .into_any_element()
        };
        let dark = s.theme() != "light";
        let segment = |id: &'static str, label: &'static str, selected: bool, to_dark: bool, cx: &mut Context<Self>| {
            div()
                .id(id)
                .px_3()
                .py_0p5()
                .rounded(px(5.))
                .text_sm()
                .when(selected, |d| d.bg(glass.overlay).shadow_sm().text_color(glass.text))
                .when(!selected, |d| d.text_color(glass.muted).hover(|s| s.text_color(glass.text)))
                .child(label)
                .on_click(cx.listener(move |this, _, window, cx| {
                    if (this.settings.theme() != "light") != to_dark {
                        this.switch_theme(&SwitchTheme, window, cx);
                    }
                }))
        };
        div().id("settings-page").size_full().overflow_y_scroll().child(
            v_flex()
                .max_w(px(760.))
                .mx_auto()
                .px_8()
                .py_6()
                .text_color(glass.text)
                .child(div().text_2xl().font_weight(FontWeight::LIGHT).child("Settings"))
                .child(div().text_xs().text_color(glass.muted).child(format!("Lưu tại {}", self.root.join("settings.jsonc").display())))
                .child(section("WORKBENCH"))
                .child(row(
                    "Color Theme",
                    "workbench.theme",
                    "Giao diện Liquid Glass sáng hoặc tối.",
                    h_flex()
                        .p_0p5()
                        .gap_0p5()
                        .rounded(px(7.))
                        .bg(glass.field)
                        .border_1()
                        .border_color(glass.rim)
                        .child(segment("theme-dark", "Dark", dark, true, cx))
                        .child(segment("theme-light", "Light", !dark, false, cx))
                        .into_any_element(),
                ))
                .child(section("EDITOR"))
                .child(row("Font Size", "editor.fontSize", "Cỡ chữ trong editor.", stepper("set-font", format!("{}", s.font_size()), |w| {
                    let v = (w.settings.font_size() - 1.).max(8.);
                    w.settings.set_font_size(v)
                }, |w| {
                    let v = (w.settings.font_size() + 1.).min(40.);
                    w.settings.set_font_size(v)
                }, cx)))
                .child(row("Tab Size", "editor.tabSize", "Số khoảng trắng của một tab.", stepper("set-tab", s.tab_size().to_string(), |w| {
                    let v = w.settings.tab_size().saturating_sub(1);
                    w.settings.set_tab_size(v)
                }, |w| {
                    let v = w.settings.tab_size() + 1;
                    w.settings.set_tab_size(v)
                }, cx)))
                .child(row("Insert Spaces", "editor.insertSpaces", "Phím Tab chèn khoảng trắng thay cho ký tự tab.", switch("set-spaces", s.insert_spaces(), |w| {
                    let v = !w.settings.insert_spaces();
                    w.settings.set_insert_spaces(v)
                }, cx)))
                .child(row("Word Wrap", "editor.wordWrap", "Tự xuống dòng khi dòng dài hơn khung editor.", switch("set-wrap", s.word_wrap(), |w| {
                    let v = !w.settings.word_wrap();
                    w.settings.set_word_wrap(v)
                }, cx)))
                .child(row(
                    "Xóa khoảng trắng cuối dòng khi lưu",
                    "files.trimTrailingWhitespace",
                    "Tự động loại bỏ khoảng trắng thừa ở cuối dòng khi lưu file.",
                    switch("trim-whitespace", s.trim_trailing_whitespace(), |w| {
                        let v = !w.settings.trim_trailing_whitespace();
                        w.settings.set_trim_trailing_whitespace(v);
                    }, cx),
                ))
                .child(row(
                    "Thêm dòng trống cuối file khi lưu",
                    "files.insertFinalNewline",
                    "Đảm bảo file luôn kết thúc bằng một dòng trống khi lưu.",
                    switch("final-newline", s.insert_final_newline(), |w| {
                        let v = !w.settings.insert_final_newline();
                        w.settings.set_insert_final_newline(v);
                    }, cx),
                )),
        )
    }
}
