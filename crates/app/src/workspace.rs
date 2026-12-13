//! VS Code-style workbench on GPUI: title bar + menus, activity bar, sidebar (Explorer / Search /
//! Source Control), editor groups with tabs and split, bottom panel, status bar, overlays.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::base::{h_flex, v_flex};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{self as input, Editor, EditorState, InputEvent, InputState, Position, TabSize};
use gpui_kit::component::list::ListItem;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::tree::{TreeItem, TreeState, tree};
use gpui_kit::component::resizable::{h_resizable, resizable_panel, v_resizable};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, Theme, TitleBar, WindowExt as _};
use gpui_kit::assets::IconName as AssetIcon;
use gpui_kit::prelude::*;
use gpui_kit::*;

use dng_app::files::{self, language_for, language_label, scan};
use dng_app::log::{OutputLog, Problem, Severity};
use dng_app::search_model::SearchModel;
use dng_app::settings::AppSettings;
use dng_app::vscode_ext;

use crate::glass::Glass;
use crate::terminal_view::TerminalView;

actions!(
    dng,
    [
        NewFile, OpenFile, OpenFolder, Save, SaveAs, SaveAll, CloseTab, CloseAll, Quit,
        ToggleSidebar, TogglePanel, ToggleTerminal, QuickOpen, CommandPalette, FindInFiles,
        ShowProblems, ShowOutput, OpenSettings, SwitchTheme, SplitRight, SplitDown, CloseSplit,
        CheckUpdates, About, RefreshExplorer, RunCheck, ShowExtensions, GotoLine
    ]
);

pub fn init(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-n", NewFile, None),
        KeyBinding::new("ctrl-o", OpenFile, None),
        KeyBinding::new("ctrl-k ctrl-o", OpenFolder, None),
        // Single-stroke twins (menus can only display one keystroke).
        KeyBinding::new("ctrl-alt-o", OpenFolder, None),
        KeyBinding::new("ctrl-s", Save, None),
        KeyBinding::new("ctrl-shift-s", SaveAs, None),
        KeyBinding::new("ctrl-alt-s", SaveAll, None),
        KeyBinding::new("ctrl-w", CloseTab, None),
        KeyBinding::new("ctrl-k w", CloseAll, None),
        KeyBinding::new("ctrl-alt-w", CloseAll, None),
        KeyBinding::new("ctrl-b", ToggleSidebar, None),
        KeyBinding::new("ctrl-j", TogglePanel, None),
        KeyBinding::new("ctrl-`", ToggleTerminal, None),
        KeyBinding::new("ctrl-p", QuickOpen, None),
        KeyBinding::new("ctrl-shift-p", CommandPalette, None),
        KeyBinding::new("f1", CommandPalette, None),
        KeyBinding::new("ctrl-shift-f", FindInFiles, None),
        KeyBinding::new("ctrl-shift-m", ShowProblems, None),
        KeyBinding::new("ctrl-shift-x", ShowExtensions, None),
        KeyBinding::new("ctrl-,", OpenSettings, None),
        KeyBinding::new("ctrl-\\", SplitRight, None),
        KeyBinding::new("ctrl-g", GotoLine, None),
    ]);
}

#[derive(Clone, Copy, PartialEq)]
pub enum Activity {
    Explorer,
    Search,
    Git,
    Extensions,
}

#[derive(Clone, Copy, PartialEq)]
pub enum PanelTab {
    Terminal,
    Problems,
    Output,
}

#[derive(Clone, Copy, PartialEq)]
pub enum PaletteMode {
    Files,
    Commands,
}

pub struct Tab {
    pub path: Option<PathBuf>,
    pub title: SharedString,
    pub editor: Entity<EditorState>,
    pub saved: SharedString,
    pub dirty: bool,
}

#[derive(Default)]
pub struct Group {
    pub tabs: Vec<Tab>,
    pub active: Option<usize>,
    /// The Settings page is open as a tab in this group (VS Code style)...
    pub settings: bool,
    /// ...and is the tab currently shown.
    pub settings_active: bool,
}

pub struct Workspace {
    pub weak: WeakEntity<Self>,
    pub focus: FocusHandle,
    pub root: PathBuf,
    pub tree: Entity<TreeState>,
    pub groups: Vec<Group>,
    pub active_group: usize,
    pub split_vertical: bool,
    pub activity: Activity,
    pub sidebar_open: bool,
    pub panel_open: bool,
    pub panel_tab: PanelTab,
    pub settings: AppSettings,
    pub output: OutputLog,
    pub problems: Vec<Problem>,
    pub checking: bool,
    pub search: SearchModel,
    pub search_input: Entity<InputState>,
        pub commit_input: Entity<InputState>,
    pub searching: bool,
    pub terminal: Option<Entity<TerminalView>>,
    pub terminal_error: Option<SharedString>,
    pub palette: Option<PaletteMode>,
    pub palette_input: Entity<InputState>,
    pub palette_files: Vec<PathBuf>,
    pub palette_selected: usize,
    pub git_branch: SharedString,
    pub git_status: Vec<(String, String)>,
    pub untitled_seq: usize,
    /// Installed VS Code extensions (declarative compatibility layer).
    pub extensions: Rc<Vec<vscode_ext::Extension>>,
    pub langs: Rc<vscode_ext::LanguageMap>,
    pub icon_theme: Option<Rc<vscode_ext::IconTheme>>,
    pub ext_filter: Entity<InputState>,
    pub ext_rt: crate::ext_runtime::ExtRuntime,
    _subscriptions: Vec<Subscription>,
}

/// Default file icon theme: VS Code's own "Modern Color" icons.
pub const DEFAULT_ICON_THEME: &str = "vscode-modern-color-icons";

/// Icon for a file/folder from the VS Code icon theme, or a Lucide fallback.
pub fn file_icon(theme: Option<&vscode_ext::IconTheme>, langs: &vscode_ext::LanguageMap, name: &str, is_dir: bool, expanded: bool, glass: Glass, light: bool) -> AnyElement {
    let lang = if is_dir { None } else { langs.language_of(name) };
    match theme.and_then(|t| t.icon_for(name, is_dir, expanded, lang, light)) {
        Some(path) => img(path).size(px(16.)).flex_none().into_any_element(),
        None => {
            let icon = match (is_dir, expanded) {
                (true, true) => IconName::FolderOpen,
                (true, false) => IconName::FolderClosed,
                _ => IconName::File,
            };
            Icon::new(icon).small().text_color(if is_dir { glass.accent } else { glass.muted }).into_any_element()
        }
    }
}

pub fn file_name(path: &Path) -> SharedString {
    path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default().into()
}

/// Explorer items for gpui's tree from the UI-free scan.
fn tree_items(nodes: Vec<files::Node>) -> Vec<TreeItem> {
    nodes
        .into_iter()
        .map(|n| {
            let item = TreeItem::new(n.path.to_string_lossy().to_string(), n.name);
            if n.is_dir { item.children(tree_items(n.children)) } else { item }
        })
        .collect()
}

fn git(root: &Path, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new("git").args(args).current_dir(root).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).to_string())
}

fn git_branch(root: &Path) -> SharedString {
    git(root, &["rev-parse", "--abbrev-ref", "HEAD"]).map(|s| s.trim().to_string()).unwrap_or_default().into()
}

impl Workspace {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let root = std::env::current_dir().unwrap_or_default();
        let settings = AppSettings::new(&root);
        crate::glass::apply_theme(settings.theme() != "light", settings.font_size(), window, cx);

        let tree = cx.new(|cx| TreeState::new(cx).items(tree_items(scan(&root, 0))));
        let search_input = cx.new(|cx| InputState::new(window, cx).placeholder("Tìm trong workspace (Enter)"));
                let commit_input = cx.new(|cx| InputState::new(window, cx).placeholder("Commit message"));
        let palette_input = cx.new(|cx| InputState::new(window, cx));
        let ext_filter = cx.new(|cx| InputState::new(window, cx).placeholder("Lọc extension..."));

        // Scan VS Code extensions off the UI thread, then load the chosen file icon theme.
        let scan_task = cx.background_spawn(async { vscode_ext::discover(&vscode_ext::extension_dirs()) });
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let exts = scan_task.await;
            this.update(cx, |this, cx| {
                this.langs = Rc::new(vscode_ext::LanguageMap::new(&exts));
                this.extensions = Rc::new(exts);
                let id = this.settings.icon_theme().unwrap_or(DEFAULT_ICON_THEME).to_string();
                this.set_icon_theme(&id, false, cx);
                // Extensions: register contributed commands, start `onStartupFinished` ones.
                this.refresh_ext_commands();
                this.fire_trigger(dng_app::exthost::Trigger::Startup, cx);
                this.ext_editor_event("didChangeActive", cx);
            })
            .ok();
        })
        .detach();

        let subs = vec![
            cx.subscribe_in(&search_input, window, |this, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    this.run_search(cx);
                }
            }),
            cx.subscribe_in(&palette_input, window, |this, _, ev: &InputEvent, window, cx| match ev {
                InputEvent::Change => {
                    this.palette_selected = 0;
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => this.palette_confirm(window, cx),
                _ => {}
            }),
        ];

        let mut this = Self {
            weak: cx.entity().downgrade(),
            focus: cx.focus_handle(),
            git_branch: git_branch(&root),
            git_status: Vec::new(),
            terminal: None,
            terminal_error: None,
            root,
            tree,
            groups: vec![Group::default()],
            active_group: 0,
            split_vertical: false,
            activity: Activity::Explorer,
            sidebar_open: true,
            panel_open: false,
            panel_tab: PanelTab::Terminal,
            settings,
            output: OutputLog::default(),
            problems: Vec::new(),
            checking: false,
            search: SearchModel::new(),
            search_input,
                        commit_input,
            searching: false,
            palette: None,
            palette_input,
            palette_files: Vec::new(),
            palette_selected: 0,
            untitled_seq: 0,
            extensions: Rc::new(Vec::new()),
            langs: Rc::new(vscode_ext::LanguageMap::default()),
            icon_theme: None,
            ext_filter,
            ext_rt: Default::default(),
            _subscriptions: subs,
        };
        this.output.info(format!("Workspace: {}", this.root.display()));
        this.init_ext_runtime(window, cx);
        if let Some(path) = std::env::var_os("DNG_OPEN") {
            this.open_path(PathBuf::from(path), window, cx);
        }
        if this.active_tab().is_none() {
            window.focus(&this.focus, cx);
        }
        if let Ok(script) = std::env::var("DNG_SCRIPT") {
            for step in script.split(';') {
                this.run_script_step(step.trim(), window, cx);
            }
        }
        this
    }

    /// Test hook: drive the UI from `DNG_SCRIPT` (`;`-separated) so screenshots never need input.
    fn run_script_step(&mut self, step: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (cmd, arg) = step.split_once(':').unwrap_or((step, ""));
        match cmd {
            "terminal" => self.show_panel(PanelTab::Terminal, window, cx),
            "problems" => self.show_panel(PanelTab::Problems, window, cx),
            "output" => self.show_panel(PanelTab::Output, window, cx),
            "settings" => self.open_settings(&OpenSettings, window, cx),
            "files" => self.open_palette(PaletteMode::Files, window, cx),
            "commands" => self.open_palette(PaletteMode::Commands, window, cx),
            "extensions" => {
                self.activity = Activity::Extensions;
            }
            "git" => {
                self.activity = Activity::Git;
                self.refresh_git();
            }
            "search" => {
                self.activity = Activity::Search;
                self.search_input.update(cx, |i, cx| i.set_value(arg.to_string(), window, cx));
                self.run_search(cx);
            }
            "open" => {
                self.open_path(self.root.join(arg), window, cx);
            }
            "split" => self.split(false, window, cx),
            "light" => self.switch_theme_to(false, window, cx),
            "type" => {
                if let Some(t) = self.active_tab() {
                    let e = t.editor.clone();
                    let text = arg.to_string();
                    e.update(cx, |e, cx| e.replace(text, window, cx));
                }
            }
            "term" => {
                if let Some(t) = self.ensure_terminal(cx) {
                    t.read(cx).run(arg);
                }
            }
            _ => {}
        }
    }

    /// Use the VS Code icon theme `id` (from any installed extension); `save` persists the choice.
    pub fn set_icon_theme(&mut self, id: &str, save: bool, cx: &mut Context<Self>) {
        match vscode_ext::find_icon_theme(&self.extensions, id).map(|t| vscode_ext::IconTheme::load(&t.id, &t.path)) {
            Some(Ok(theme)) => {
                self.icon_theme = Some(Rc::new(theme));
                if save {
                    self.settings.set_value("workbench.iconTheme".into(), dng_config::SettingsValue::String(id.into()));
                }
                self.output.info(format!("Icon theme: {id}"));
            }
            Some(Err(e)) => self.output.error(e),
            None => self.output.warn(format!("Không tìm thấy icon theme {id}")),
        }
        cx.notify();
    }

    pub fn glass(&self, cx: &App) -> Glass {
        Glass::new(cx.theme().mode.is_dark())
    }

    // ---------- tabs & files ----------

    pub fn active_tab(&self) -> Option<&Tab> {
        let g = self.groups.get(self.active_group)?;
        if g.settings_active {
            return None;
        }
        g.active.and_then(|i| g.tabs.get(i))
    }

    fn new_editor(&self, text: &str, language: &str, window: &mut Window, cx: &mut Context<Self>) -> Entity<EditorState> {
        let tab = TabSize { tab_size: self.settings.tab_size(), hard_tabs: !self.settings.insert_spaces() };
        let wrap = self.settings.word_wrap();
        let text = text.to_string();
        let language = language.to_string();
        let editor = cx.new(move |cx| {
            EditorState::new(window, cx).language(language).tab_size(tab).soft_wrap(wrap).default_value(text)
        });
        // Lives as long as the editor entity.
        cx.subscribe(&editor, |this: &mut Self, editor, ev: &InputEvent, cx| match ev {
            InputEvent::Change => {
                let value = editor.read(cx).value();
                for tab in this.groups.iter_mut().flat_map(|g| g.tabs.iter_mut()).filter(|t| t.editor == editor) {
                    tab.dirty = value != tab.saved;
                }
                cx.notify();
            }
            InputEvent::Focus => {
                if let Some((g, _)) = this.find_tab(&editor) {
                    this.active_group = g;
                }
                cx.notify();
            }
            _ => {}
        })
        .detach();
        editor
    }

    fn push_tab(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        let editor = tab.editor.clone();
        let g = &mut self.groups[self.active_group];
        g.tabs.push(tab);
        g.active = Some(g.tabs.len() - 1);
        g.settings_active = false;
        editor.update(cx, |e, cx| e.focus(window, cx));
        self.ext_editor_event("didOpen", cx);
        cx.notify();
    }

    /// Open a file (or a folder as workspace). Unreadable files are reported, never opened empty.
    pub fn open_path(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if path.is_dir() {
            self.set_root(path, window, cx);
            return false;
        }
        let g = &mut self.groups[self.active_group];
        if let Some(ix) = g.tabs.iter().position(|t| t.path.as_deref() == Some(path.as_path())) {
            g.active = Some(ix);
            g.settings_active = false;
            let editor = g.tabs[ix].editor.clone();
            editor.update(cx, |e, cx| e.focus(window, cx));
            cx.notify();
            return true;
        }
        match std::fs::read_to_string(&path) {
            Ok(text) => {
                let editor = self.new_editor(&text, language_for(&path), window, cx);
                self.output.info(format!("Mở {}", path.display()));
                // Highlight the opened file in the Explorer when its row is visible.
                let id: SharedString = path.to_string_lossy().to_string().into();
                self.tree.update(cx, |t, cx| {
                    if let Some(ix) = t.index_of(&id) {
                        t.set_selected_index(Some(ix), cx);
                    }
                });
                let tab = Tab { title: file_name(&path), path: Some(path), editor, saved: text.into(), dirty: false };
                self.push_tab(tab, window, cx);
                true
            }
            Err(err) => {
                self.report(format!("Không mở được {}: {err}", path.display()), window, cx);
                false
            }
        }
    }

    /// Open `path` and move the caret to 1-based `line`/`column`.
    pub fn open_at(&mut self, path: PathBuf, line: usize, column: usize, window: &mut Window, cx: &mut Context<Self>) {
        if !self.open_path(path, window, cx) {
            return;
        }
        if let Some(tab) = self.active_tab() {
            let pos = Position::new(line.saturating_sub(1) as u32, column.saturating_sub(1) as u32);
            tab.editor.clone().update(cx, |e, cx| e.set_cursor_position(pos, window, cx));
        }
    }

    pub fn set_root(&mut self, root: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let mut recent = self.settings.string_list("workbench.recentFolders");
        recent.retain(|p| p != &root.to_string_lossy().to_string());
        recent.insert(0, root.to_string_lossy().to_string());
        recent.truncate(10);
        self.settings.set_string_list("workbench.recentFolders", recent);
        let _ = self.settings.save();

        self.root = root;
        self.settings = AppSettings::new(&self.root);
        // The new workspace's settings.jsonc applies right away (without rewriting it).
        crate::glass::apply_theme(self.settings.theme() != "light", self.settings.font_size(), window, cx);
        self.apply_editor_settings(window, cx);
        // The next terminal opens in the new folder.
        self.terminal = None;
        self.git_branch = git_branch(&self.root);
        self.problems.clear();
        self.refresh_explorer(&RefreshExplorer, window, cx);
        self.output.info(format!("Mở thư mục {}", self.root.display()));
    }

    fn refresh_explorer(&mut self, _: &RefreshExplorer, _: &mut Window, cx: &mut Context<Self>) {
        let items = tree_items(scan(&self.root, 0));
        self.tree.update(cx, |t, cx| t.set_items(items, cx));
        self.palette_files.clear();
        cx.notify();
    }

    fn new_file(&mut self, _: &NewFile, window: &mut Window, cx: &mut Context<Self>) {
        self.untitled_seq += 1;
        let editor = self.new_editor("", "text", window, cx);
        let tab = Tab { path: None, title: format!("Untitled-{}", self.untitled_seq).into(), editor, saved: "".into(), dirty: false };
        self.push_tab(tab, window, cx);
    }

    fn open_file(&mut self, _: &OpenFile, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: true, prompt: None });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                this.update_in(cx, |this, window, cx| {
                    for p in paths {
                        this.open_path(p, window, cx);
                    }
                })
                .ok();
            }
        })
        .detach();
    }

    fn open_folder(&mut self, _: &OpenFolder, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: None });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(mut paths))) = rx.await {
                if let Some(p) = paths.pop() {
                    this.update_in(cx, |this, window, cx| this.set_root(p, window, cx)).ok();
                }
            }
        })
        .detach();
    }

    /// Write tab `(g, i)` to `path`; returns success.
    fn write_tab(&mut self, g: usize, i: usize, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(tab) = self.groups.get_mut(g).and_then(|g| g.tabs.get_mut(i)) else { return false };
        let mut value = tab.editor.read(cx).value();
        let settings = &self.settings;
        let prepared = dng_app::save_hooks::prepare_for_save(
            &value,
            settings.trim_trailing_whitespace(),
            settings.insert_final_newline(),
        );
        if prepared != value {
            value = prepared.into();
            tab.editor.update(cx, |e, cx| e.set_value(value.clone(), window, cx));
        }
        match std::fs::write(&path, value.as_bytes()) {
            Ok(()) => {
                if tab.path.as_deref() != Some(path.as_path()) {
                    let lang = language_for(&path);
                    tab.editor.update(cx, |e, cx| e.set_highlighter(lang, cx));
                }
                tab.title = file_name(&path);
                tab.path = Some(path.clone());
                tab.saved = value;
                tab.dirty = false;
                self.output.info(format!("Đã lưu {}", path.display()));
                self.ext_editor_event("didSave", cx);
                cx.notify();
                true
            }
            Err(err) => {
                self.output.error(format!("Không lưu được {}: {err}", path.display()));
                cx.notify();
                false
            }
        }
    }

    fn find_tab(&self, editor: &Entity<EditorState>) -> Option<(usize, usize)> {
        self.groups.iter().enumerate().find_map(|(g, grp)| grp.tabs.iter().position(|t| &t.editor == editor).map(|i| (g, i)))
    }

    /// Save tab `(g, i)`, asking for a path if it is untitled (or `force_prompt`).
    /// `then_close` closes it after a successful save.
    fn save_tab(&mut self, g: usize, i: usize, force_prompt: bool, then_close: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.groups.get(g).and_then(|g| g.tabs.get(i)) else { return };
        if let (Some(path), false) = (&tab.path, force_prompt) {
            let path = path.clone();
            if self.write_tab(g, i, path, window, cx) && then_close {
                self.remove_tab(g, i, cx);
            }
            return;
        }
        let dir = tab.path.as_ref().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_else(|| self.root.clone());
        let name = tab.title.to_string();
        let editor = tab.editor.clone();
        let rx = cx.prompt_for_new_path(&dir, Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(path))) = rx.await {
                this.update_in(cx, |this, window, cx| {
                    // The tab may have moved while the dialog was open: find it by editor.
                    let Some((g, i)) = this.find_tab(&editor) else { return };
                    if this.write_tab(g, i, path, window, cx) && then_close {
                        this.remove_tab(g, i, cx);
                    }
                })
                .ok();
            }
        })
        .detach();
    }

    fn save(&mut self, _: &Save, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(i) = self.groups[self.active_group].active {
            self.save_tab(self.active_group, i, false, false, window, cx);
        }
    }

    fn save_as(&mut self, _: &SaveAs, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(i) = self.groups[self.active_group].active {
            self.save_tab(self.active_group, i, true, false, window, cx);
        }
    }

    fn save_all(&mut self, _: &SaveAll, window: &mut Window, cx: &mut Context<Self>) {
        let dirty: Vec<(usize, usize, PathBuf)> = self
            .groups
            .iter()
            .enumerate()
            .flat_map(|(g, grp)| {
                grp.tabs.iter().enumerate().filter(|(_, t)| t.dirty).filter_map(move |(i, t)| t.path.clone().map(|p| (g, i, p)))
            })
            .collect();
        for (g, i, p) in dirty {
            self.write_tab(g, i, p, window, cx);
        }
    }

    fn goto_line(&mut self, _: &GotoLine, window: &mut Window, cx: &mut Context<Self>) {
        self.prompt_name("Đi tới dòng", "", |this, text, window, cx| {
            if let Some((line, col)) = dng_app::goto::parse_goto(&text, 0) {
                if let Some(tab) = this.active_tab() {
                    let pos = Position::new((line.saturating_sub(1)) as u32, (col.saturating_sub(1)) as u32);
                    tab.editor.clone().update(cx, |e, cx| e.set_cursor_position(pos, window, cx));
                }
            }
        }, window, cx);
    }

    fn remove_tab(&mut self, g: usize, i: usize, cx: &mut Context<Self>) {
        let Some(group) = self.groups.get_mut(g) else { return };
        if i >= group.tabs.len() {
            return;
        }
        group.tabs.remove(i);
        group.active = match group.active {
            _ if group.tabs.is_empty() => None,
            Some(a) if a > i => Some(a - 1),
            Some(a) => Some(a.min(group.tabs.len() - 1)),
            None => None,
        };
        // An emptied extra group collapses the split.
        if group.tabs.is_empty() && self.groups.len() > 1 {
            self.groups.remove(g);
            self.active_group = 0;
        }
        cx.notify();
    }

    /// Close a tab; unsaved ones ask Save / Don't Save / Cancel.
    pub fn close_tab_at(&mut self, g: usize, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.groups.get(g).and_then(|grp| grp.tabs.get(i)) else { return };
        if !tab.dirty {
            self.remove_tab(g, i, cx);
            return;
        }
        let editor = tab.editor.clone();
        let msg = format!("Lưu thay đổi trong \"{}\"?", tab.title);
        let answer = window.prompt(PromptLevel::Warning, &msg, Some("Thay đổi sẽ mất nếu không lưu."), &["Lưu", "Không lưu", "Hủy"], cx);
        cx.spawn_in(window, async move |this, cx| {
            let Ok(answer) = answer.await else { return };
            this.update_in(cx, |this, window, cx| {
                let Some((g, i)) = this.find_tab(&editor) else { return };
                match answer {
                    0 => this.save_tab(g, i, false, true, window, cx),
                    1 => this.remove_tab(g, i, cx),
                    _ => {}
                }
            })
            .ok();
        })
        .detach();
    }

    fn close_tab(&mut self, _: &CloseTab, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(i) = self.groups[self.active_group].active {
            self.close_tab_at(self.active_group, i, window, cx);
        }
    }

    fn close_all(&mut self, _: &CloseAll, _: &mut Window, cx: &mut Context<Self>) {
        // Unsaved tabs stay open so nothing is lost.
        for g in &mut self.groups {
            g.tabs.retain(|t| t.dirty);
            g.active = (!g.tabs.is_empty()).then_some(0);
        }
        self.groups.retain(|g| !g.tabs.is_empty());
        if self.groups.is_empty() {
            self.groups.push(Group::default());
        }
        self.active_group = 0;
        if self.groups.iter().any(|g| !g.tabs.is_empty()) {
            self.output.warn("Còn tab chưa lưu nên chưa đóng.");
        }
        cx.notify();
    }

    fn quit(&mut self, _: &Quit, window: &mut Window, cx: &mut Context<Self>) {
        let dirty = self.groups.iter().flat_map(|g| &g.tabs).filter(|t| t.dirty).count();
        if dirty == 0 {
            cx.quit();
            return;
        }
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("Có {dirty} file chưa lưu. Thoát?"),
            None,
            &["Lưu tất cả và thoát", "Thoát không lưu", "Hủy"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| match answer.await {
            Ok(0) => {
                this.update_in(cx, |this, window, cx| {
                    this.save_all(&SaveAll, window, cx);
                    // Untitled tabs can't be saved without a path: stay open if any remain dirty.
                    if this.groups.iter().flat_map(|g| &g.tabs).all(|t| !t.dirty) {
                        cx.quit();
                    }
                })
                .ok();
            }
            Ok(1) => {
                this.update(cx, |_, cx| cx.quit()).ok();
            }
            _ => {}
        })
        .detach();
    }

    // ---------- layout toggles ----------

    fn toggle_sidebar(&mut self, _: &ToggleSidebar, _: &mut Window, cx: &mut Context<Self>) {
        self.sidebar_open = !self.sidebar_open;
        cx.notify();
    }

    fn toggle_panel(&mut self, _: &TogglePanel, _: &mut Window, cx: &mut Context<Self>) {
        self.panel_open = !self.panel_open;
        cx.notify();
    }

    pub fn show_panel(&mut self, tab: PanelTab, window: &mut Window, cx: &mut Context<Self>) {
        self.panel_open = true;
        self.panel_tab = tab;
        if tab == PanelTab::Terminal {
            if let Some(t) = self.ensure_terminal(cx) {
                let focus = t.read(cx).focus_handle(cx);
                window.focus(&focus, cx);
            }
        }
        cx.notify();
    }

    /// The integrated terminal, started on first use (or after the shell exited).
    pub fn ensure_terminal(&mut self, cx: &mut Context<Self>) -> Option<Entity<TerminalView>> {
        if self.terminal.as_ref().is_some_and(|t| t.read(cx).exited()) {
            self.terminal = None;
        }
        if self.terminal.is_none() {
            match TerminalView::spawn(&self.root, cx) {
                Ok(t) => {
                    self.terminal = Some(t);
                    self.terminal_error = None;
                }
                Err(e) => {
                    self.output.error(e.clone());
                    self.terminal_error = Some(e.into());
                }
            }
        }
        self.terminal.clone()
    }

    fn toggle_terminal(&mut self, _: &ToggleTerminal, window: &mut Window, cx: &mut Context<Self>) {
        if self.panel_open && self.panel_tab == PanelTab::Terminal {
            self.panel_open = false;
            cx.notify();
        } else {
            self.show_panel(PanelTab::Terminal, window, cx);
        }
    }

    fn find_in_files(&mut self, _: &FindInFiles, window: &mut Window, cx: &mut Context<Self>) {
        self.activity = Activity::Search;
        self.sidebar_open = true;
        self.search_input.update(cx, |i, cx| i.focus(window, cx));
        cx.notify();
    }

    fn show_problems(&mut self, _: &ShowProblems, window: &mut Window, cx: &mut Context<Self>) {
        self.show_panel(PanelTab::Problems, window, cx);
    }

    fn show_output(&mut self, _: &ShowOutput, window: &mut Window, cx: &mut Context<Self>) {
        self.show_panel(PanelTab::Output, window, cx);
    }

    /// Open Settings as a tab in the editor area, like VS Code.
    pub fn open_settings(&mut self, _: &OpenSettings, window: &mut Window, cx: &mut Context<Self>) {
        let g = &mut self.groups[self.active_group];
        g.settings = true;
        g.settings_active = true;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    pub fn switch_theme(&mut self, _: &SwitchTheme, window: &mut Window, cx: &mut Context<Self>) {
        let dark = cx.theme().mode.is_dark();
        self.switch_theme_to(!dark, window, cx);
    }

    fn switch_theme_to(&mut self, dark: bool, window: &mut Window, cx: &mut Context<Self>) {
        crate::glass::apply_theme(dark, self.settings.font_size(), window, cx);
        self.settings.set_theme(if dark { "dark" } else { "light" });
        cx.notify();
    }

    /// Re-apply editor settings to every open editor.
    pub fn apply_editor_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        Theme::global_mut(cx).mono_font_size = px(self.settings.font_size());
        let tab = TabSize { tab_size: self.settings.tab_size(), hard_tabs: !self.settings.insert_spaces() };
        let wrap = self.settings.word_wrap();
        let editors: Vec<_> = self.groups.iter().flat_map(|g| g.tabs.iter().map(|t| t.editor.clone())).collect();
        for editor in editors {
            editor.update(cx, |e, cx| {
                e.set_tab_size(tab.clone(), cx);
                e.set_soft_wrap(wrap, window, cx);
            });
        }
        window.refresh();
        cx.notify();
    }

    fn split(&mut self, vertical: bool, window: &mut Window, cx: &mut Context<Self>) {
        // The new group opens the active file too (its own editor; edits are not mirrored).
        let path = self.active_tab().and_then(|t| t.path.clone());
        if self.groups.len() == 1 {
            self.groups.push(Group::default());
        }
        self.split_vertical = vertical;
        self.active_group = 1;
        if let Some(p) = path {
            self.open_path(p, window, cx);
        }
        cx.notify();
    }

    fn split_right(&mut self, _: &SplitRight, window: &mut Window, cx: &mut Context<Self>) {
        self.split(false, window, cx);
    }

    fn split_down(&mut self, _: &SplitDown, window: &mut Window, cx: &mut Context<Self>) {
        self.split(true, window, cx);
    }

    fn close_split(&mut self, _: &CloseSplit, _: &mut Window, cx: &mut Context<Self>) {
        if self.groups.len() > 1 {
            // Move the second group's tabs into the first instead of dropping unsaved work.
            let g = self.groups.remove(1);
            self.groups[0].tabs.extend(g.tabs);
            if self.groups[0].active.is_none() && !self.groups[0].tabs.is_empty() {
                self.groups[0].active = Some(0);
            }
            self.active_group = 0;
            cx.notify();
        }
    }

    fn about(&mut self, _: &About, window: &mut Window, cx: &mut Context<Self>) {
        let detail = format!(
            "Phiên bản {}\nGiao diện GPUI (Zed) + gpui-kit, phong cách Liquid Glass.",
            dng_app::update::current_version()
        );
        let _ = window.prompt(PromptLevel::Info, "dng-code", Some(&detail), &["OK"], cx);
    }

    fn check_updates(&mut self, _: &CheckUpdates, window: &mut Window, cx: &mut Context<Self>) {
        self.output.info("Đang kiểm tra cập nhật...");
        let task = cx.background_spawn(async {
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().ok()?;
            Some(rt.block_on(dng_app::update::check_for_update()))
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |this, window, cx| {
                let msg = match result {
                    Some(Some(rel)) => format!("Có bản mới {}: {}", rel.version, rel.url),
                    Some(None) => "Bạn đang dùng bản mới nhất.".to_string(),
                    None => "Không kiểm tra được cập nhật.".to_string(),
                };
                this.output.info(msg.clone());
                window.push_notification(msg, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    // ---------- search / problems / git ----------

    pub fn run_search(&mut self, cx: &mut Context<Self>) {
        let pattern = self.search_input.read(cx).value().to_string();
        if pattern.trim().is_empty() {
            return;
        }
        self.search.set_pattern(pattern);
        let query = self.search.query().clone();
        let root = self.root.clone();
        self.searching = true;
        cx.notify();
        let task = cx.background_spawn(async move { dng_search::Search::new().run(&query, &root).map_err(|e| e.to_string()) });
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let result = task.await;
            this.update(cx, |this, cx| {
                this.searching = false;
                this.search.set_result(result);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn run_check(&mut self, _: &RunCheck, window: &mut Window, cx: &mut Context<Self>) {
        if self.checking {
            return;
        }
        self.checking = true;
        self.show_panel(PanelTab::Problems, window, cx);
        let root = self.root.clone();
        let task = cx.background_spawn(async move {
            std::process::Command::new("cargo")
                .args(["check", "--workspace", "--message-format=short"])
                .current_dir(&root)
                .output()
                .map(|o| dng_app::log::parse_cargo_short(&String::from_utf8_lossy(&o.stderr), &root))
        });
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let result = task.await;
            this.update(cx, |this, cx| {
                this.checking = false;
                match result {
                    Ok(problems) => {
                        this.output.info(format!("cargo check: {} vấn đề", problems.len()));
                        this.problems = problems;
                    }
                    Err(err) => this.output.error(format!("Không chạy được cargo check: {err}")),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

            pub fn do_commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
                let msg = self.commit_input.read(cx).value().to_string();
                match dng_app::git_ops::commit(&self.root, &msg) {
                    Ok(hash) => {
                        self.commit_input.update(cx, |i, cx| i.set_value(String::new(), window, cx));
                        self.output.info(format!("Đã commit {hash}"));
                        self.refresh_git();
                        cx.notify();
                    }
                    Err(e) => {
                        self.output.error(e.clone());
                        window.push_notification(e, cx);
                    }
                }
            }

    pub fn refresh_git(&mut self) {
            self.git_status = dng_app::git_ops::status_xy(&self.root).unwrap_or_default();
    }

    // ---------- explorer file operations ----------

    /// Ask for a name in a dialog, then run `apply(name)`.
    pub fn prompt_name(
        &mut self,
        title: &str,
        initial: &str,
        apply: impl Fn(&mut Self, String, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Pre-select the name without its extension (like VS Code) so typing replaces it.
        let stem_end = match initial.rfind('.') {
            Some(i) if i > 0 => i,
            _ => initial.len(),
        };
        let initial = initial.to_string();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(initial));
        input.update(cx, |i, cx| {
            i.focus(window, cx);
            i.set_selected_range(0..stem_end, cx);
        });
        let this = self.weak.clone();
        let apply = std::rc::Rc::new(apply);
        let title: SharedString = title.to_string().into();
        // Enter and the OK button both submit.
        let submit: std::rc::Rc<dyn Fn(&mut Window, &mut App)> = {
            let input = input.clone();
            std::rc::Rc::new(move |window, cx| {
                let name = input.read(cx).value().to_string();
                let apply = apply.clone();
                this.update(cx, |this, cx| apply(this, name, window, cx)).ok();
            })
        };
        window.open_dialog(cx, move |dialog, window, cx| {
            let (on_enter, on_ok) = (submit.clone(), submit.clone());
            dialog
                .title(title.clone())
                .w(px(420.))
                .child(crate::glass::field(&input, Glass::new(cx.theme().mode.is_dark()), window, cx))
                .on_ok(move |_, window, cx| {
                    on_enter(window, cx);
                    true
                })
                .footer(
                    h_flex()
                        .gap_2()
                        .justify_end()
                        .child(Button::new("dlg-cancel").label("Hủy").small().on_click(|_, window, cx| window.close_dialog(cx)))
                        .child(Button::new("dlg-ok").label("OK").small().primary().on_click(move |_, window, cx| {
                            on_ok(window, cx);
                            window.close_dialog(cx);
                        })),
                )
        });
    }

    pub fn new_file_in(&mut self, dir: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.prompt_name("Tên file mới", "", move |this, name, window, cx| match files::create_file(&dir, &name) {
            Ok(p) => {
                this.refresh_explorer(&RefreshExplorer, window, cx);
                this.open_path(p, window, cx);
            }
            Err(e) => this.report(format!("Không tạo được file: {e}"), window, cx),
        }, window, cx);
    }

    pub fn new_folder_in(&mut self, dir: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.prompt_name("Tên thư mục mới", "", move |this, name, window, cx| match files::create_dir(&dir, &name) {
            Ok(_) => this.refresh_explorer(&RefreshExplorer, window, cx),
            Err(e) => this.report(format!("Không tạo được thư mục: {e}"), window, cx),
        }, window, cx);
    }

    pub fn rename_path(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let name = file_name(&path).to_string();
        self.prompt_name("Đổi tên", &name, move |this, new_name, window, cx| match files::rename(&path, &new_name) {
            Ok(new_path) => {
                // Keep open tabs pointing at the renamed file/folder.
                for tab in this.groups.iter_mut().flat_map(|g| g.tabs.iter_mut()) {
                    if let Some(rel) = tab.path.as_ref().and_then(|p| p.strip_prefix(&path).ok()) {
                        let np = if rel.as_os_str().is_empty() { new_path.clone() } else { new_path.join(rel) };
                        tab.title = file_name(&np);
                        tab.path = Some(np);
                    }
                }
                this.refresh_explorer(&RefreshExplorer, window, cx);
            }
            Err(e) => this.report(format!("Không đổi tên được: {e}"), window, cx),
        }, window, cx);
    }

    pub fn delete_path(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let answer = window.prompt(PromptLevel::Warning, &format!("Xóa \"{}\"?", file_name(&path)), Some("Không thể hoàn tác."), &["Xóa", "Hủy"], cx);
        cx.spawn_in(window, async move |this, cx| {
            if answer.await == Ok(0) {
                this.update_in(cx, |this, window, cx| match files::delete(&path) {
                    Ok(()) => this.refresh_explorer(&RefreshExplorer, window, cx),
                    Err(e) => this.report(format!("Không xóa được: {e}"), window, cx),
                })
                .ok();
            }
        })
        .detach();
    }

    fn explorer_menu(weak: WeakEntity<Self>, path: PathBuf, menu: PopupMenu) -> PopupMenu {
        let dir = if path.is_dir() { path.clone() } else { path.parent().map(Path::to_path_buf).unwrap_or_default() };
        let item = |label: &'static str, f: std::rc::Rc<dyn Fn(&mut Self, &mut Window, &mut Context<Self>)>| {
            let weak = weak.clone();
            PopupMenuItem::new(label).on_click(move |_, window, cx| {
                let f = f.clone();
                weak.update(cx, |this, cx| f(this, window, cx)).ok();
            })
        };
        let (d1, d2, p1, p2, p3) = (dir.clone(), dir, path.clone(), path.clone(), path);
        menu.item(item("New File...", std::rc::Rc::new(move |this, w, cx| this.new_file_in(d1.clone(), w, cx))))
            .item(item("New Folder...", std::rc::Rc::new(move |this, w, cx| this.new_folder_in(d2.clone(), w, cx))))
            .separator()
            .item(item("Rename...", std::rc::Rc::new(move |this, w, cx| this.rename_path(p1.clone(), w, cx))))
            .item(item("Delete", std::rc::Rc::new(move |this, w, cx| this.delete_path(p2.clone(), w, cx))))
            .separator()
            .item(item("Copy Path", std::rc::Rc::new(move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(p3.to_string_lossy().to_string()));
            })))
    }

    pub fn report(&mut self, msg: String, window: &mut Window, cx: &mut Context<Self>) {
        self.output.error(msg.clone());
        window.push_notification(msg, cx);
        cx.notify();
    }

    // ---------- rendering: chrome ----------

    fn render_menus(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let editor_focus = self.active_tab().map(|t| t.editor.read(cx).focus_handle(cx));
        let menu = |id: &'static str, label: &'static str, build: fn(PopupMenu) -> PopupMenu, focus: Option<FocusHandle>| {
            Button::new(id).label(label).ghost().compact().xsmall().dropdown_menu(move |m, _, _| {
                // Edit actions go to the active editor even though the menu took focus.
                let m = match &focus {
                    Some(f) => m.action_context(f.clone()),
                    None => m,
                }
                .min_w(px(280.))
                .max_w(px(360.));
                build(m)
            })
        };
        h_flex()
            .gap_0p5()
            .child(menu("m-file", "File", |m| {
                m.menu("New File", Box::new(NewFile))
                    .menu("Open File...", Box::new(OpenFile))
                    .menu("Open Folder...", Box::new(OpenFolder))
                    .separator()
                    .menu("Save", Box::new(Save))
                    .menu("Save As...", Box::new(SaveAs))
                    .menu("Save All", Box::new(SaveAll))
                    .separator()
                    .menu("Close Editor", Box::new(CloseTab))
                    .menu("Close All Editors", Box::new(CloseAll))
                    .separator()
                    .menu("Exit", Box::new(Quit))
            }, None))
            .child(menu("m-edit", "Edit", |m| {
                m.menu("Undo", Box::new(input::Undo))
                    .menu("Redo", Box::new(input::Redo))
                    .separator()
                    .menu("Cut", Box::new(input::Cut))
                    .menu("Copy", Box::new(input::Copy))
                    .menu("Paste", Box::new(input::Paste))
                    .menu("Select All", Box::new(input::SelectAll))
                    .separator()
                    .menu("Find", Box::new(input::Search))
                    .menu("Replace", Box::new(input::Replace))
                    .menu("Find in Files", Box::new(FindInFiles))
            }, editor_focus))
            .child(menu("m-view", "View", |m| {
                m.menu("Command Palette...", Box::new(CommandPalette))
                    .menu("Quick Open...", Box::new(QuickOpen))
                    .separator()
                    .menu("Toggle Side Bar", Box::new(ToggleSidebar))
                    .menu("Toggle Panel", Box::new(TogglePanel))
                    .menu("Terminal", Box::new(ToggleTerminal))
                    .menu("Problems", Box::new(ShowProblems))
                    .menu("Output", Box::new(ShowOutput))
                    .separator()
                    .menu("Split Editor Right", Box::new(SplitRight))
                    .menu("Split Editor Down", Box::new(SplitDown))
                    .menu("Close Editor Group", Box::new(CloseSplit))
                    .separator()
                    .menu("Toggle Dark/Light Theme", Box::new(SwitchTheme))
                    .menu("Settings", Box::new(OpenSettings))
            }, None))
            .child(menu("m-help", "Help", |m| {
                m.menu("Check for Updates...", Box::new(CheckUpdates)).menu("About", Box::new(About))
            }, None))
    }

    fn render_title_bar(&self, glass: Glass, cx: &mut Context<Self>) -> impl IntoElement {
        let title = match self.active_tab() {
            Some(tab) => format!("{} — {}", tab.title, file_name(&self.root)),
            None if self.groups[self.active_group].settings_active => format!("Settings — {}", file_name(&self.root)),
            None => file_name(&self.root).to_string(),
        };
        TitleBar::new().bg(glass.chrome).border_color(glass.rim).child(
            h_flex()
                .w_full()
                .child(div().w(px(260.)).child(self.render_menus(cx)))
                .child(
                    div().flex_1().flex().justify_center().child(
                        h_flex()
                            .id("title-search")
                            .gap_2()
                            .px_3()
                            .py_0p5()
                            .w(px(420.))
                            .justify_center()
                            .rounded_md()
                            .bg(glass.hover)
                            .border_1()
                            .border_color(glass.rim)
                            .text_xs()
                            .text_color(glass.muted)
                            .cursor_pointer()
                            .child(Icon::new(IconName::Search).xsmall())
                            .child(title)
                            .on_click(cx.listener(|this, _, window, cx| this.open_palette(PaletteMode::Files, window, cx))),
                    ),
                )
                .child(div().w(px(260.))),
        )
    }

    fn render_activity_bar(&self, glass: Glass, cx: &mut Context<Self>) -> impl IntoElement {
        let item = |id: &'static str, icon: AssetIcon, activity: Activity, tip: &'static str, this: &Self, cx: &mut Context<Self>| {
            let active = this.activity == activity && this.sidebar_open;
            div()
                .id(id)
                .relative()
                .w_full()
                .h(px(48.))
                .flex()
                .items_center()
                .justify_center()
                .text_color(if active { glass.text } else { glass.muted })
                .hover(|s| s.text_color(glass.text))
                .when(active, |d| d.child(div().absolute().left_0().top(px(10.)).w(px(2.)).h(px(28.)).rounded_full().bg(glass.accent)))
                .child(Icon::new(icon).size(px(22.)))
                .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(tip).build(window, cx))
                .on_click(cx.listener(move |this, _, window, cx| {
                    if this.activity == activity {
                        this.sidebar_open = !this.sidebar_open;
                    } else {
                        this.activity = activity;
                        this.sidebar_open = true;
                    }
                    if activity == Activity::Git {
                        this.refresh_git();
                    }
                    if activity == Activity::Search {
                        this.search_input.update(cx, |i, cx| i.focus(window, cx));
                    }
                    cx.notify();
                }))
        };
        v_flex()
            .w(px(48.))
            .h_full()
            .bg(glass.chrome)
            .border_r_1()
            .border_color(glass.rim)
            .child(item("act-explorer", AssetIcon::Files, Activity::Explorer, "Explorer (Ctrl+B)", self, cx))
            .child(item("act-search", AssetIcon::Search, Activity::Search, "Search (Ctrl+Shift+F)", self, cx))
            .child(item("act-git", AssetIcon::GitBranch, Activity::Git, "Source Control", self, cx))
            .child(item("act-ext", AssetIcon::Blocks, Activity::Extensions, "Extensions (Ctrl+Shift+X)", self, cx))
            .child(div().flex_1())
            .child(
                div()
                    .id("act-settings")
                    .h(px(48.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(glass.muted)
                    .hover(|s| s.text_color(glass.text))
                    .child(Icon::new(IconName::Settings).size(px(22.)))
                    .on_click(cx.listener(|this, _, window, cx| this.open_settings(&OpenSettings, window, cx))),
            )
    }

    fn render_explorer(&self, glass: Glass) -> AnyElement {
        let view = self.weak.clone();
        let menu_view = self.weak.clone();
        let active_path = self.active_tab().and_then(|t| t.path.clone()).map(|p| p.to_string_lossy().to_string());
        let (theme, langs, light) = (self.icon_theme.clone(), self.langs.clone(), !glass_is_dark(glass));
        tree(&self.tree, move |ix, entry, _selected, _window, _cx| {
            let item = entry.item();
            let is_folder = entry.is_folder() || Path::new(item.id.as_ref()).is_dir();
            let icon = file_icon(theme.as_deref(), &langs, &item.label, is_folder, entry.is_expanded(), glass, light);
            let chevron = match (entry.is_folder(), entry.is_expanded()) {
                (false, _) => div().w(px(16.)),
                (true, true) => div().w(px(16.)).child(Icon::new(IconName::ChevronDown).xsmall()),
                (true, false) => div().w(px(16.)).child(Icon::new(IconName::ChevronRight).xsmall()),
            };
            let path = PathBuf::from(item.id.to_string());
            let is_active = active_path.as_deref() == Some(item.id.as_ref());
            let view = view.clone();
            ListItem::new(ix)
                .selected(is_active)
                .py_0p5()
                .pl(px(8. + entry.depth() as f32 * 12.))
                .child(
                    h_flex()
                        .gap_1()
                        .text_sm()
                        .child(chevron)
                        .child(icon)
                        .child(item.label.clone()),
                )
                .on_click(move |_, window, cx| {
                    if !is_folder {
                        let path = path.clone();
                        view.update(cx, |this, cx| this.open_path(path, window, cx)).ok();
                    }
                })
        })
        .context_menu(move |_ix, entry, menu, _window, _cx| {
            Self::explorer_menu(menu_view.clone(), PathBuf::from(entry.item().id.to_string()), menu)
        })
        .into_any_element()
    }

    fn render_sidebar(&self, glass: Glass, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (header, body): (&str, AnyElement) = match self.activity {
            Activity::Explorer => ("EXPLORER", self.render_explorer(glass)),
            Activity::Search => ("SEARCH", self.render_search(glass, window, cx).into_any_element()),
            Activity::Git => ("SOURCE CONTROL", self.render_git(glass, window, cx).into_any_element()),
            Activity::Extensions => ("EXTENSIONS", self.render_extensions(glass, window, cx).into_any_element()),
        };
        let root = self.root.clone();
        let root2 = self.root.clone();
        let header_actions = (self.activity == Activity::Explorer).then(|| {
            h_flex()
                .gap_0p5()
                .child(
                    Button::new("ex-newfile")
                        .icon(IconName::Plus)
                        .ghost()
                        .xsmall()
                        .tooltip("New File")
                        .on_click(cx.listener(move |this, _, window, cx| this.new_file_in(root.clone(), window, cx))),
                )
                .child(
                    Button::new("ex-newdir")
                        .icon(IconName::FolderClosed)
                        .ghost()
                        .xsmall()
                        .tooltip("New Folder")
                        .on_click(cx.listener(move |this, _, window, cx| this.new_folder_in(root2.clone(), window, cx))),
                )
                .child(
                    Button::new("ex-refresh")
                        .icon(IconName::RefreshCw)
                        .ghost()
                        .xsmall()
                        .tooltip("Refresh")
                        .on_click(cx.listener(|this, _, window, cx| this.refresh_explorer(&RefreshExplorer, window, cx))),
                )
        });
        v_flex()
            .size_full()
            .bg(glass.panel)
            .border_r_1()
            .border_color(glass.rim)
            .child(
                h_flex()
                    .px_4()
                    .h(px(34.))
                    .justify_between()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(glass.muted)
                    .child(header)
                    .children(header_actions),
            )
            .child(div().flex_1().overflow_hidden().child(body))
    }

    fn render_tabs(&self, g: usize, glass: Glass, cx: &mut Context<Self>) -> impl IntoElement {
        let group = &self.groups[g];
        let focused_group = g == self.active_group;
        h_flex()
            .id(("tabs", g))
            .h(px(38.))
            .px_2()
            .gap_1()
            .overflow_x_scroll()
            .bg(glass.chrome)
            .border_b_1()
            .border_color(glass.rim)
            .children(group.tabs.iter().enumerate().map(|(ix, tab)| {
                let active = group.active == Some(ix) && !group.settings_active;
                h_flex()
                    .id(("tab", g * 10_000 + ix))
                    .flex_none()
                    .gap_2()
                    .px_3()
                    .h(px(28.))
                    .rounded_lg()
                    .text_sm()
                    .text_color(if active { glass.text } else { glass.muted })
                    .when(active && focused_group, |d| d.bg(glass.accent_tint).border_1().border_color(glass.rim_strong))
                    .when(active && !focused_group, |d| d.bg(glass.hover).border_1().border_color(glass.rim))
                    .when(!active, |d| d.hover(|s| s.bg(glass.hover)))
                    .child(file_icon(self.icon_theme.as_deref(), &self.langs, &tab.title, false, false, glass, !glass_is_dark(glass)))
                    .child(tab.title.clone())
                    .child(
                        div()
                            .id(("tab-close", g * 10_000 + ix))
                            .w(px(16.))
                            .flex()
                            .justify_center()
                            .rounded_sm()
                            .hover(|s| s.bg(glass.hover))
                            .child(if tab.dirty {
                                div().size(px(8.)).rounded_full().bg(glass.text).into_any_element()
                            } else {
                                Icon::new(IconName::Close).xsmall().into_any_element()
                            })
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.close_tab_at(g, ix, window, cx);
                            })),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.active_group = g;
                        this.groups[g].active = Some(ix);
                        this.groups[g].settings_active = false;
                        let editor = this.groups[g].tabs[ix].editor.clone();
                        editor.update(cx, |e, cx| e.focus(window, cx));
                        this.ext_editor_event("didChangeActive", cx);
                        cx.notify();
                    }))
            }))
            .when(group.settings, |d| {
                let active = group.settings_active;
                d.child(
                    h_flex()
                        .id(("tab-settings", g))
                        .flex_none()
                        .gap_2()
                        .px_3()
                        .h(px(28.))
                        .rounded_lg()
                        .text_sm()
                        .text_color(if active { glass.text } else { glass.muted })
                        .when(active, |d| d.bg(glass.accent_tint).border_1().border_color(glass.rim_strong))
                        .when(!active, |d| d.hover(|s| s.bg(glass.hover)))
                        .child(Icon::new(IconName::Settings).xsmall())
                        .child("Settings")
                        .child(
                            div()
                                .id(("tab-settings-close", g))
                                .w(px(16.))
                                .flex()
                                .justify_center()
                                .rounded_sm()
                                .hover(|s| s.bg(glass.hover))
                                .child(Icon::new(IconName::Close).xsmall())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.groups[g].settings = false;
                                    this.groups[g].settings_active = false;
                                    cx.notify();
                                })),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.active_group = g;
                            this.groups[g].settings_active = true;
                            cx.notify();
                        })),
                )
            })
    }

    fn render_breadcrumb(&self, tab: &Tab, glass: Glass) -> impl IntoElement {
        let parts: Vec<String> = match &tab.path {
            Some(p) => p.strip_prefix(&self.root).unwrap_or(p).components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect(),
            None => vec![tab.title.to_string()],
        };
        let last = parts.len().saturating_sub(1);
        h_flex()
            .h(px(24.))
            .px_4()
            .gap_1()
            .text_xs()
            .text_color(glass.muted)
            .children(parts.into_iter().enumerate().flat_map(move |(i, p)| {
                let sep = (i > 0).then(|| Icon::new(IconName::ChevronRight).xsmall().into_any_element());
                let label = div().when(i == last, |d| d.text_color(glass.text)).child(p).into_any_element();
                sep.into_iter().chain(std::iter::once(label))
            }))
    }

    fn render_group(&self, g: usize, glass: Glass, cx: &mut Context<Self>) -> AnyElement {
        let group = &self.groups[g];
        let body = match group.active.and_then(|i| group.tabs.get(i)).filter(|_| !group.settings_active) {
            _ if group.settings_active => self.render_settings_page(glass, cx).into_any_element(),
            Some(tab) => v_flex()
                .size_full()
                .child(self.render_breadcrumb(tab, glass))
                .child(div().flex_1().overflow_hidden().child(Editor::new(&tab.editor).h_full().bordered(false)))
                .into_any_element(),
            None => self.render_welcome(glass).into_any_element(),
        };
        v_flex()
            .flex_1()
            .size_full()
            .overflow_hidden()
            .when(!group.tabs.is_empty() || group.settings, |d| d.child(self.render_tabs(g, glass, cx)))
            .child(div().flex_1().overflow_hidden().child(body))
            .into_any_element()
    }

    fn render_welcome(&self, glass: Glass) -> impl IntoElement {
        let row = |keys: &'static str, label: &'static str| {
            h_flex()
                .gap_4()
                .child(div().w(px(180.)).text_right().text_color(glass.muted).child(label))
                .child(div().px_2().rounded_md().border_1().border_color(glass.rim_strong).bg(glass.hover).text_xs().child(keys))
        };
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap_6()
            .child(div().text_3xl().font_weight(FontWeight::LIGHT).text_color(glass.text).child("dng-code"))
            .child(
                v_flex()
                    .gap_2()
                    .text_sm()
                    .child(row("Ctrl+P", "Mở nhanh file"))
                    .child(row("Ctrl+Shift+P", "Command Palette"))
                    .child(row("Ctrl+N", "File mới"))
                    .child(row("Ctrl+O", "Mở file"))
                    .child(row("Ctrl+K Ctrl+O", "Mở thư mục"))
                    .child(row("Ctrl+`", "Terminal"))
                    .child(row("Ctrl+Shift+F", "Tìm trong workspace")),
            )
    }

    fn render_status_bar(&self, glass: Glass, cx: &mut Context<Self>) -> impl IntoElement {
        let right = self.active_tab().map(|tab| {
            let pos = tab.editor.read(cx).cursor_position();
            let lang = tab.path.as_deref().map_or("Plain Text", language_label);
            (format!("Ln {}, Col {}", pos.line + 1, pos.character + 1), lang)
        });
        let errors = self.problems.iter().filter(|p| p.severity == Severity::Error).count();
        let warnings = self.problems.len() - errors;
        let item = |id: &'static str| {
            div().id(id).flex().items_center().gap_1().px_1().rounded_sm().cursor_pointer().hover(|s| s.bg(hsla(0., 0., 1., 0.15)))
        };
        let spaces = format!("{}: {}", if self.settings.insert_spaces() { "Spaces" } else { "Tab Size" }, self.settings.tab_size());
        h_flex()
            .h(px(24.))
            .px_2()
            .gap_2()
            .text_xs()
            .bg(glass.status)
            .text_color(gpui_kit::white())
            .when(!self.git_branch.is_empty(), |d| {
                d.child(item("sb-branch").child(Icon::new(IconName::Github).xsmall()).child(self.git_branch.clone()).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.activity = Activity::Git;
                        this.sidebar_open = true;
                        this.refresh_git();
                        cx.notify();
                    },
                )))
            })
            .child(
                item("sb-problems")
                    .child(Icon::new(IconName::CircleX).xsmall())
                    .child(errors.to_string())
                    .child(Icon::new(IconName::TriangleAlert).xsmall())
                    .child(warnings.to_string())
                    .on_click(cx.listener(|this, _, window, cx| this.show_panel(PanelTab::Problems, window, cx))),
            )
            .when(self.checking, |d| d.child("cargo check..."))
            .child(div().flex_1())
            .children(self.ext_rt.status.iter().enumerate().map(|(i, s)| {
                let command = s.command.clone();
                item_owned(i, &s.text, &s.tooltip).on_click(cx.listener(move |this, _, _, cx| {
                    if !command.is_empty() {
                        this.run_ext_command(&command, cx);
                    }
                }))
            }))
            .when_some(right, |d, (pos, lang)| {
                d.child(item("sb-pos").child(pos))
                    .child(item("sb-tab").child(spaces).on_click(cx.listener(|this, _, window, cx| this.open_settings(&OpenSettings, window, cx))))
                    .child(item("sb-enc").child("UTF-8"))
                    .child(item("sb-lang").child(lang))
            })
            .child(item("sb-sidebar").child(Icon::new(IconName::PanelLeft).xsmall()).on_click(cx.listener(|this, _, window, cx| this.toggle_sidebar(&ToggleSidebar, window, cx))))
            .child(item("sb-panel").child(Icon::new(IconName::PanelBottom).xsmall()).on_click(cx.listener(|this, _, window, cx| this.toggle_panel(&TogglePanel, window, cx))))
    }
}

impl Focusable for Workspace {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let glass = self.glass(cx);
        let editors = if self.groups.len() == 1 {
            self.render_group(0, glass, cx)
        } else {
            let a = self.render_group(0, glass, cx);
            let b = self.render_group(1, glass, cx);
            // Draggable divider between the two groups.
            let group = if self.split_vertical { v_resizable("editor-split") } else { h_resizable("editor-split") };
            group.child(resizable_panel().child(a)).child(resizable_panel().child(b)).into_any_element()
        };
        v_flex()
            .id("workspace")
            .key_context("Workspace")
            .track_focus(&self.focus)
            .size_full()
            .relative()
            .bg(glass.base)
            .text_color(glass.text)
            .on_action(cx.listener(Self::new_file))
            .on_action(cx.listener(Self::open_file))
            .on_action(cx.listener(Self::open_folder))
            .on_action(cx.listener(Self::save))
            .on_action(cx.listener(Self::save_as))
            .on_action(cx.listener(Self::save_all))
                .on_action(cx.listener(Self::goto_line))
            .on_action(cx.listener(Self::close_tab))
            .on_action(cx.listener(Self::close_all))
            .on_action(cx.listener(Self::quit))
            .on_action(cx.listener(Self::toggle_sidebar))
            .on_action(cx.listener(Self::toggle_panel))
            .on_action(cx.listener(Self::toggle_terminal))
            .on_action(cx.listener(|this, _: &QuickOpen, window, cx| this.open_palette(PaletteMode::Files, window, cx)))
            .on_action(cx.listener(|this, _: &CommandPalette, window, cx| this.open_palette(PaletteMode::Commands, window, cx)))
            .on_action(cx.listener(Self::find_in_files))
            .on_action(cx.listener(Self::show_problems))
            .on_action(cx.listener(Self::show_output))
            .on_action(cx.listener(Self::open_settings))
            .on_action(cx.listener(Self::switch_theme))
            .on_action(cx.listener(Self::split_right))
            .on_action(cx.listener(Self::split_down))
            .on_action(cx.listener(Self::close_split))
            .on_action(cx.listener(Self::about))
            .on_action(cx.listener(Self::check_updates))
            .on_action(cx.listener(Self::refresh_explorer))
            .on_action(cx.listener(Self::run_check))
            .on_action(cx.listener(|this, _: &ShowExtensions, _, cx| {
                this.activity = Activity::Extensions;
                this.sidebar_open = true;
                cx.notify();
            }))
            .child(self.render_title_bar(glass, cx))
            .child(
                h_flex()
                    .flex_1()
                    .overflow_hidden()
                    .child(self.render_activity_bar(glass, cx))
                    .child(
                        // Sidebar and bottom panel are resizable by dragging their edge.
                        h_resizable("main")
                            .child(
                                resizable_panel()
                                    .visible(self.sidebar_open)
                                    .size(px(272.))
                                    .size_range(px(180.)..px(480.))
                                    .child(self.render_sidebar(glass, window, cx)),
                            )
                            .child(
                                resizable_panel().child(if self.panel_open {
                                    // Added only while open: a panel created hidden would start at its minimum size.
                                    v_resizable("editor-panel")
                                        .child(resizable_panel().child(div().size_full().bg(glass.editor).child(editors)))
                                        .child(
                                            resizable_panel()
                                                .size(px(280.))
                                                .size_range(px(120.)..px(600.))
                                                .child(self.render_panel(glass, window, cx)),
                                        )
                                        .into_any_element()
                                } else {
                                    div().size_full().bg(glass.editor).child(editors).into_any_element()
                                }),
                            ),
                    ),
            )
            .child(self.render_status_bar(glass, cx))
            .when(self.palette.is_some(), |d| d.child(self.render_palette(glass, window, cx)))
    }
}

/// Whether `glass` is the dark palette (its text is light).
pub fn glass_is_dark(glass: Glass) -> bool {
    glass.text.l > 0.5
}

/// A clickable status bar cell contributed by an extension.
fn item_owned(i: usize, text: &str, tooltip: &str) -> Stateful<Div> {
    let tip: SharedString = tooltip.to_string().into();
    div()
        .id(("sb-ext", i))
        .flex()
        .items_center()
        .px_1()
        .rounded_sm()
        .cursor_pointer()
        .hover(|s| s.bg(hsla(0., 0., 1., 0.15)))
        .child(text.to_string())
        .when(!tip.is_empty(), |d| d.tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(window, cx)))
}
