//! VS Code extension compatibility, phase 1: the declarative part of extensions.
//!
//! Reads VS Code extensions as they are installed (VS Code's built-ins, `~/.vscode/extensions`,
//! and dng-code's own `~/.dng-code/extensions`): `package.json` metadata (with `package.nls.json`
//! localization) and `contributes` (icon themes, color themes, languages, grammars, snippets,
//! commands). File icon themes are fully supported with VS Code's lookup rules.
//! Running extension code (the `main` entry point, `vscode` API) is not supported yet.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::Value;

/// A theme an extension contributes.
#[derive(Debug, Clone, PartialEq)]
pub struct ThemeContribution {
    pub id: String,
    pub label: String,
    pub path: PathBuf,
    /// Color themes: "vs" (light), "vs-dark", "hc-black", "hc-light".
    pub ui_theme: Option<String>,
}

/// Where an extension was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Source {
    /// Installed for dng-code (`~/.dng-code/extensions`, or `DNG_EXTENSIONS_PATH` while developing):
    /// enabled by default.
    DngCode,
    /// Installed for VS Code (`~/.vscode/extensions`): enabled one by one.
    User,
    /// VS Code's own built-in extensions.
    VsCodeBuiltin,
}

/// One installed extension (VS Code format, or a dng-code Dungeon extension).
#[derive(Debug, Clone)]
pub struct Extension {
    /// `publisher.name`
    pub id: String,
    pub display_name: String,
    pub publisher: String,
    pub version: String,
    pub description: String,
    pub dir: PathBuf,
    pub icon: Option<PathBuf>,
    pub source: Source,
    /// JavaScript entry (`main`), run by the shared Node.js host.
    pub main: Option<PathBuf>,
    /// Dungeon entry (`dungeon`, e.g. `src/main.dng`), built to a native process.
    pub dungeon: Option<PathBuf>,
    /// Prebuilt Dungeon binaries per `dng` target (e.g. "windows-x64" -> <ext>/bin/windows-x64/main.exe).
    pub dungeon_binaries: Vec<(String, PathBuf)>,
    pub activation_events: Vec<String>,
    /// `contributes.commands`: (command id, title).
    pub contributed_commands: Vec<(String, String)>,
    pub icon_themes: Vec<ThemeContribution>,
    pub color_themes: Vec<ThemeContribution>,
    /// Language ids with the file extensions / names they claim (e.g. "rust" -> [".rs"]).
    pub languages: Vec<(String, Vec<String>, Vec<String>)>,
    pub grammars: usize,
    pub snippets: usize,
    pub commands: usize,
    /// Has JavaScript code (`main` / `browser`) that would need the extension host.
    pub has_code: bool,
}

/// dng-code's extension folders: `~/.dng-code/extensions`, plus every folder listed in the
/// `DNG_EXTENSIONS_PATH` environment variable (an extension being developed, or a folder of them).
pub fn dng_code_extension_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        dirs.push(PathBuf::from(home).join(".dng-code").join("extensions"));
    }
    if let Some(extra) = std::env::var_os("DNG_EXTENSIONS_PATH") {
        dirs.extend(std::env::split_paths(&extra));
    }
    dirs
}

/// Where extensions live: (directory, source).
pub fn extension_dirs() -> Vec<(PathBuf, Source)> {
    let mut dirs = Vec::new();
    for d in dng_code_extension_dirs() {
        if d.is_dir() {
            dirs.push((d, Source::DngCode));
        }
    }
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from);
    // VS Code's built-in extensions (newer installs keep them under a commit-hash folder).
    let mut installs: Vec<PathBuf> = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        installs.push(PathBuf::from(local).join("Programs").join("Microsoft VS Code"));
    }
    if let Some(pf) = std::env::var_os("ProgramFiles") {
        installs.push(PathBuf::from(pf).join("Microsoft VS Code"));
    }
    installs.push(PathBuf::from("/Applications/Visual Studio Code.app/Contents/Resources"));
    installs.push(PathBuf::from("/usr/share/code"));
    for install in installs {
        let direct = install.join("resources").join("app").join("extensions");
        let mac = install.join("app").join("extensions");
        for candidate in [direct, mac] {
            if candidate.is_dir() {
                dirs.push((candidate, Source::VsCodeBuiltin));
            }
        }
        if let Ok(read) = std::fs::read_dir(&install) {
            for entry in read.flatten() {
                let nested = entry.path().join("resources").join("app").join("extensions");
                if nested.is_dir() {
                    dirs.push((nested, Source::VsCodeBuiltin));
                }
            }
        }
    }
    if let Some(home) = home {
        let user = home.join(".vscode").join("extensions");
        if user.is_dir() {
            dirs.push((user, Source::User));
        }
    }
    dirs
}

/// Load every extension found in `dirs`. dng-code's own and user extensions override VS Code
/// built-ins with the same id, and for duplicate installs the highest version wins.
pub fn discover(dirs: &[(PathBuf, Source)]) -> Vec<Extension> {
    let mut by_id: HashMap<String, Extension> = HashMap::new();
    for (dir, source) in dirs {
        let candidates: Vec<PathBuf> = if dir.join("package.json").is_file() {
            vec![dir.clone()]
        } else {
            std::fs::read_dir(dir).map(|r| r.flatten().map(|e| e.path()).collect()).unwrap_or_default()
        };
        for path in candidates {
            let Some(ext) = load_extension(&path, *source) else { continue };
            let replace = match by_id.get(&ext.id) {
                None => true,
                Some(old) => ext.source < old.source || (old.source == ext.source && version_newer(&ext.version, &old.version)),
            };
            if replace {
                by_id.insert(ext.id.clone(), ext);
            }
        }
    }
    let mut all: Vec<Extension> = by_id.into_values().collect();
    all.sort_by(|a, b| a.source.cmp(&b.source).then_with(|| a.display_name.to_lowercase().cmp(&b.display_name.to_lowercase())));
    all
}

fn version_newer(a: &str, b: &str) -> bool {
    let parse = |v: &str| v.split(|c: char| !c.is_ascii_digit()).filter_map(|p| p.parse::<u64>().ok()).collect::<Vec<_>>();
    parse(a) > parse(b)
}

fn read_json(path: &Path) -> Option<Value> {
    let text = std::fs::read_to_string(path).ok()?;
    let text = text.trim_start_matches('\u{feff}');
    serde_json::from_str(text).ok().or_else(|| serde_json::from_str(&strip_jsonc(text)).ok())
}

/// Remove `//` and `/* */` comments and trailing commas (VS Code theme files are JSONC).
pub fn strip_jsonc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let (mut chars, mut in_str) = (text.chars().peekable(), false);
    while let Some(c) = chars.next() {
        if in_str {
            out.push(c);
            if c == '\\' {
                if let Some(n) = chars.next() {
                    out.push(n);
                }
            } else if c == '"' {
                in_str = false;
            }
            continue;
        }
        match (c, chars.peek()) {
            ('"', _) => {
                in_str = true;
                out.push(c);
            }
            ('/', Some('/')) => {
                for n in chars.by_ref() {
                    if n == '\n' {
                        out.push('\n');
                        break;
                    }
                }
            }
            ('/', Some('*')) => {
                chars.next();
                let mut prev = ' ';
                for n in chars.by_ref() {
                    if prev == '*' && n == '/' {
                        break;
                    }
                    prev = n;
                }
            }
            _ => out.push(c),
        }
    }
    // Trailing commas before } or ].
    let mut cleaned = String::with_capacity(out.len());
    let bytes: Vec<char> = out.chars().collect();
    for (i, &c) in bytes.iter().enumerate() {
        if c == ',' {
            let next = bytes[i + 1..].iter().find(|ch| !ch.is_whitespace());
            if matches!(next, Some('}') | Some(']')) {
                continue;
            }
        }
        cleaned.push(c);
    }
    cleaned
}

/// Resolve `%key%` placeholders through `package.nls.json`.
fn localize(value: &str, nls: &Option<Value>) -> String {
    if let (Some(key), Some(nls)) = (value.strip_prefix('%').and_then(|v| v.strip_suffix('%')), nls) {
        match nls.get(key) {
            Some(Value::String(s)) => return s.clone(),
            Some(Value::Object(o)) => {
                if let Some(Value::String(s)) = o.get("message") {
                    return s.clone();
                }
            }
            _ => {}
        }
    }
    value.to_string()
}

pub fn load_extension(dir: &Path, source: Source) -> Option<Extension> {
    let pkg = read_json(&dir.join("package.json"))?;
    let name = pkg.get("name")?.as_str()?.to_string();
    let publisher = pkg.get("publisher").and_then(Value::as_str).unwrap_or("vscode").to_string();
    let nls = read_json(&dir.join("package.nls.json"));
    let s = |key: &str| pkg.get(key).and_then(Value::as_str).map(|v| localize(v, &nls)).unwrap_or_default();
    let contributes = pkg.get("contributes").cloned().unwrap_or(Value::Null);
    let list = |key: &str| contributes.get(key).and_then(Value::as_array).cloned().unwrap_or_default();
    let themes = |key: &str| {
        list(key)
            .iter()
            .filter_map(|t| {
                let path = dir.join(t.get("path")?.as_str()?);
                let label = t.get("label").and_then(Value::as_str).map(|l| localize(l, &nls));
                let id = t.get("id").and_then(Value::as_str).map(str::to_string).or_else(|| label.clone())?;
                Some(ThemeContribution {
                    label: label.unwrap_or_else(|| id.clone()),
                    id,
                    path,
                    ui_theme: t.get("uiTheme").and_then(Value::as_str).map(str::to_string),
                })
            })
            .collect::<Vec<_>>()
    };
    let strings = |v: Option<&Value>| v.and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default();
    let languages = list("languages")
        .iter()
        .filter_map(|l| Some((l.get("id")?.as_str()?.to_string(), strings(l.get("extensions")), strings(l.get("filenames")))))
        .collect();
    let display = s("displayName");
    Some(Extension {
        id: format!("{publisher}.{name}"),
        display_name: if display.is_empty() { name.clone() } else { display },
        publisher,
        version: s("version"),
        description: s("description"),
        icon: pkg.get("icon").and_then(Value::as_str).map(|p| dir.join(p)).filter(|p| p.is_file()),
        source,
        main: pkg.get("main").and_then(Value::as_str).map(|p| dir.join(p)),
        dungeon: pkg.get("dungeon").and_then(Value::as_str).map(|p| dir.join(p)),
        dungeon_binaries: pkg
            .get("dungeonBinaries")
            .and_then(Value::as_object)
            .map(|o| o.iter().filter_map(|(t, p)| Some((t.clone(), dir.join(p.as_str()?)))).collect())
            .unwrap_or_default(),
        activation_events: strings(pkg.get("activationEvents")),
        contributed_commands: list("commands")
            .iter()
            .filter_map(|c| {
                let id = c.get("command")?.as_str()?.to_string();
                let title = c.get("title").and_then(Value::as_str).map(|t| localize(t, &nls)).unwrap_or_else(|| id.clone());
                let category = c.get("category").and_then(Value::as_str).map(|t| localize(t, &nls));
                Some((id, match category { Some(cat) => format!("{cat}: {title}"), None => title }))
            })
            .collect(),
        icon_themes: themes("iconThemes"),
        color_themes: themes("themes"),
        languages,
        grammars: list("grammars").len(),
        snippets: list("snippets").len(),
        commands: list("commands").len(),
        has_code: pkg.get("main").is_some() || pkg.get("browser").is_some(),
        dir: dir.to_path_buf(),
    })
}

/// File name / extension -> language id, built from every extension's `contributes.languages`.
#[derive(Default)]
pub struct LanguageMap {
    by_ext: HashMap<String, String>,
    by_name: HashMap<String, String>,
}

impl LanguageMap {
    pub fn new(extensions: &[Extension]) -> Self {
        let mut map = Self::default();
        for ext in extensions {
            for (id, exts, names) in &ext.languages {
                for e in exts {
                    map.by_ext.entry(e.trim_start_matches('.').to_lowercase()).or_insert_with(|| id.clone());
                }
                for n in names {
                    map.by_name.entry(n.to_lowercase()).or_insert_with(|| id.clone());
                }
            }
        }
        map
    }

    pub fn language_of(&self, file_name: &str) -> Option<&str> {
        let lower = file_name.to_lowercase();
        if let Some(id) = self.by_name.get(&lower) {
            return Some(id);
        }
        // Longest compound extension first: "foo.d.ts" tries "d.ts" then "ts".
        let mut rest = lower.as_str();
        while let Some(i) = rest.find('.') {
            rest = &rest[i + 1..];
            if let Some(id) = self.by_ext.get(rest) {
                return Some(id);
            }
        }
        None
    }
}

#[derive(Default, Clone)]
struct Associations {
    file: Option<String>,
    folder: Option<String>,
    folder_expanded: Option<String>,
    file_extensions: HashMap<String, String>,
    file_names: HashMap<String, String>,
    folder_names: HashMap<String, String>,
    folder_names_expanded: HashMap<String, String>,
    language_ids: HashMap<String, String>,
}

impl Associations {
    fn parse(v: &Value) -> Self {
        let map = |key: &str| {
            v.get(key)
                .and_then(Value::as_object)
                .map(|o| o.iter().filter_map(|(k, v)| Some((k.to_lowercase(), v.as_str()?.to_string()))).collect())
                .unwrap_or_default()
        };
        let one = |key: &str| v.get(key).and_then(Value::as_str).map(str::to_string);
        Self {
            file: one("file"),
            folder: one("folder"),
            folder_expanded: one("folderExpanded"),
            file_extensions: map("fileExtensions"),
            file_names: map("fileNames"),
            folder_names: map("folderNames"),
            folder_names_expanded: map("folderNamesExpanded"),
            language_ids: map("languageIds"),
        }
    }
}

/// A VS Code file icon theme (`contributes.iconThemes`) with SVG/PNG icons.
pub struct IconTheme {
    pub id: String,
    defs: HashMap<String, PathBuf>,
    base: Associations,
    light: Associations,
}

impl IconTheme {
    pub fn load(id: &str, path: &Path) -> Result<Self, String> {
        let json = read_json(path).ok_or_else(|| format!("Không đọc được icon theme {}", path.display()))?;
        let root = path.parent().unwrap_or(Path::new("."));
        let defs = json
            .get("iconDefinitions")
            .and_then(Value::as_object)
            .map(|o| {
                o.iter()
                    .filter_map(|(k, v)| {
                        // Font-glyph icons (fontCharacter) are not supported; SVG/PNG paths are.
                        let p = v.get("iconPath")?.as_str()?;
                        Some((k.clone(), root.join(p)))
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok(Self {
            id: id.to_string(),
            defs,
            base: Associations::parse(&json),
            light: json.get("light").map(Associations::parse).unwrap_or_default(),
        })
    }

    /// VS Code's lookup: folder names, then file names, then extensions (longest first),
    /// then language id, then the default file/folder icon. Light-theme overrides win.
    pub fn icon_for(&self, name: &str, is_dir: bool, expanded: bool, language_id: Option<&str>, light: bool) -> Option<PathBuf> {
        let lower = name.to_lowercase();
        let layers: Vec<&Associations> = if light { vec![&self.light, &self.base] } else { vec![&self.base] };
        let key = if is_dir {
            layers.iter().find_map(|a| {
                if expanded {
                    a.folder_names_expanded.get(&lower).or_else(|| a.folder_names.get(&lower))
                } else {
                    a.folder_names.get(&lower)
                }
            })
            .or_else(|| layers.iter().find_map(|a| if expanded { a.folder_expanded.as_ref().or(a.folder.as_ref()) } else { a.folder.as_ref() }))
        } else {
            layers
                .iter()
                .find_map(|a| a.file_names.get(&lower))
                .or_else(|| {
                    let mut rest = lower.as_str();
                    let mut found = None;
                    while let Some(i) = rest.find('.') {
                        rest = &rest[i + 1..];
                        if let Some(k) = layers.iter().find_map(|a| a.file_extensions.get(rest)) {
                            found = Some(k);
                            break;
                        }
                    }
                    found
                })
                .or_else(|| language_id.and_then(|l| layers.iter().find_map(|a| a.language_ids.get(l))))
                .or_else(|| layers.iter().find_map(|a| a.file.as_ref()))
        }?;
        self.defs.get(key).cloned()
    }
}

/// Find an icon theme by id among `extensions`.
pub fn find_icon_theme<'a>(extensions: &'a [Extension], id: &str) -> Option<&'a ThemeContribution> {
    extensions.iter().flat_map(|e| &e.icon_themes).find(|t| t.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("dng-vsx-{}-{:?}", std::process::id(), std::thread::current().id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ext = dir.join("acme.icons-1.2.0");
        std::fs::create_dir_all(ext.join("icons")).unwrap();
        std::fs::write(
            ext.join("package.json"),
            r#"{ "name": "icons", "publisher": "acme", "version": "1.2.0", "displayName": "%dn%",
                "contributes": {
                  "iconThemes": [{ "id": "acme-icons", "label": "Acme", "path": "./icons/theme.json" }],
                  "languages": [{ "id": "rust", "extensions": [".rs"] }, { "id": "dockerfile", "filenames": ["Dockerfile"] }],
                  "themes": [{ "label": "Acme Dark", "uiTheme": "vs-dark", "path": "./dark.json" }]
                } }"#,
        )
        .unwrap();
        std::fs::write(ext.join("package.nls.json"), r#"{ "dn": "Acme Icons" }"#).unwrap();
        std::fs::write(
            ext.join("icons/theme.json"),
            r#"{ "iconDefinitions": { "_file": {"iconPath": "./file.svg"}, "_folder": {"iconPath": "./folder.svg"},
                   "_open": {"iconPath": "./open.svg"}, "_rust": {"iconPath": "./rust.svg"}, "_dts": {"iconPath": "./dts.svg"},
                   "_git": {"iconPath": "./git.svg"}, "_docker": {"iconPath": "./docker.svg"}, "_light": {"iconPath": "./light.svg"} },
                 "file": "_file", "folder": "_folder", "folderExpanded": "_open",
                 "fileExtensions": { "d.ts": "_dts" }, "fileNames": { "dockerfile": "_docker" },
                 "folderNames": { ".git": "_git" }, "languageIds": { "rust": "_rust" },
                 "light": { "languageIds": { "rust": "_light" } } }"#,
        )
        .unwrap();
        dir
    }

    #[test]
    fn discovers_extension_and_resolves_icons_like_vscode() {
        let dir = fixture();
        let exts = discover(&[(dir.clone(), Source::User)]);
        assert_eq!(exts.len(), 1);
        let e = &exts[0];
        assert_eq!((e.id.as_str(), e.display_name.as_str(), e.color_themes.len()), ("acme.icons", "Acme Icons", 1));
        let langs = LanguageMap::new(&exts);
        assert_eq!(langs.language_of("main.rs"), Some("rust"));
        assert_eq!(langs.language_of("Dockerfile"), Some("dockerfile"));

        let t = find_icon_theme(&exts, "acme-icons").unwrap();
        let theme = IconTheme::load(&t.id, &t.path).unwrap();
        let name = |p: Option<PathBuf>| p.unwrap().file_name().unwrap().to_string_lossy().to_string();
        assert_eq!(name(theme.icon_for("main.rs", false, false, Some("rust"), false)), "rust.svg");
        assert_eq!(name(theme.icon_for("main.rs", false, false, Some("rust"), true)), "light.svg");
        assert_eq!(name(theme.icon_for("index.d.ts", false, false, None, false)), "dts.svg");
        assert_eq!(name(theme.icon_for("Dockerfile", false, false, None, false)), "docker.svg");
        assert_eq!(name(theme.icon_for("notes.txt", false, false, None, false)), "file.svg");
        assert_eq!(name(theme.icon_for(".git", true, false, None, false)), "git.svg");
        assert_eq!(name(theme.icon_for("src", true, true, None, false)), "open.svg");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn jsonc_comments_and_trailing_commas() {
        let v: Value = serde_json::from_str(&strip_jsonc("{ // c\n \"a\": \"x//y\", /* b */ \"b\": [1,2,], }")).unwrap();
        assert_eq!(v["a"], "x//y");
        assert_eq!(v["b"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn newer_version_wins() {
        assert!(version_newer("1.10.0", "1.9.3"));
        assert!(!version_newer("1.0.0", "1.0.0"));
    }
}

#[cfg(test)]
mod machine {
    use super::*;

    /// Reads this machine's real VS Code installs; run with `--ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_extensions() {
        let exts = discover(&extension_dirs());
        let themes: Vec<_> = exts.iter().flat_map(|e| e.icon_themes.iter().map(|t| t.id.clone())).collect();
        println!("extensions={} icon_themes={:?}", exts.len(), themes);
        let t = find_icon_theme(&exts, "vscode-modern-color-icons").expect("modern icons");
        let theme = IconTheme::load(&t.id, &t.path).unwrap();
        let langs = LanguageMap::new(&exts);
        for f in ["main.rs", "Cargo.toml", "package.json", "README.md", "index.d.ts", ".gitignore", "Dockerfile"] {
            println!("{f} -> {:?}", theme.icon_for(f, false, false, langs.language_of(f), false).map(|p| p.file_name().unwrap().to_owned()));
        }
    }
}
