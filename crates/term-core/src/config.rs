use anyhow::{Context, Result};
use directories::ProjectDirs;
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tracing::{info, warn};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BackdropMode {
    Mica,
    #[default]
    MicaAlt,
    Acrylic,
    None,
}

impl BackdropMode {
    pub fn next(self) -> Self {
        match self {
            BackdropMode::MicaAlt => BackdropMode::Mica,
            BackdropMode::Mica => BackdropMode::Acrylic,
            BackdropMode::Acrylic => BackdropMode::None,
            BackdropMode::None => BackdropMode::MicaAlt,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            BackdropMode::MicaAlt => "Mica Alt",
            BackdropMode::Mica => "Mica",
            BackdropMode::Acrylic => "Acrylic",
            BackdropMode::None => "Solid",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LanguageConfig {
    #[default]
    Auto,
    ZhCn,
    EnUs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiLocale {
    ZhCn,
    EnUs,
}

impl LanguageConfig {
    pub fn resolve_with_system(self, system_is_zh: bool) -> UiLocale {
        match self {
            LanguageConfig::Auto => {
                if system_is_zh {
                    UiLocale::ZhCn
                } else {
                    UiLocale::EnUs
                }
            }
            LanguageConfig::ZhCn => UiLocale::ZhCn,
            LanguageConfig::EnUs => UiLocale::EnUs,
        }
    }

    pub fn resolve(self) -> UiLocale {
        self.resolve_with_system(system_prefers_zh_cn())
    }
}

fn system_prefers_zh_cn() -> bool {
    #[cfg(windows)]
    {
        // Primary language ID 0x04 corresponds to LANG_CHINESE.
        let lang_id = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
        (lang_id & 0x03FF) == 0x04
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralConfig {
    pub default_shell: Option<String>,
    pub scrollback_lines: usize,
    pub wheel_scroll_lines: usize,
    pub restore_snapshot: bool,
    pub show_sidebar: bool,
    pub sidebar_width: f32,
    pub copy_on_select: bool,
    pub language: LanguageConfig,
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            default_shell: None,
            scrollback_lines: 10_000,
            wheel_scroll_lines: 3,
            restore_snapshot: true,
            show_sidebar: true,
            sidebar_width: 236.0,
            copy_on_select: false,
            language: LanguageConfig::Auto,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CursorStyleConfig {
    #[default]
    Beam,
    Block,
    Underline,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct FontConfig {
    pub family: String,
    pub fallback_families: Vec<String>,
    pub size: f32,
    pub line_height: f32,
}

impl Default for FontConfig {
    fn default() -> Self {
        Self {
            family: "Cascadia Mono".into(),
            fallback_families: vec![
                "CaskaydiaCove Nerd Font Mono".into(),
                "JetBrainsMono Nerd Font Mono".into(),
                "Consolas".into(),
                "Microsoft YaHei UI".into(),
                "Microsoft YaHei".into(),
                "Segoe UI Emoji".into(),
            ],
            size: 15.0,
            line_height: 1.18,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearanceConfig {
    pub backdrop: BackdropMode,
    pub background_opacity: f32,
    pub padding_x: f32,
    pub padding_y: f32,
    pub cursor_style: CursorStyleConfig,
    pub cursor_blink: bool,
    pub theme: ThemeConfig,
}

impl Default for AppearanceConfig {
    fn default() -> Self {
        Self {
            backdrop: BackdropMode::MicaAlt,
            background_opacity: 0.98,
            padding_x: 18.0,
            padding_y: 14.0,
            cursor_style: CursorStyleConfig::Beam,
            cursor_blink: true,
            theme: ThemeConfig::obsidian(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ThemeConfig {
    pub name: String,
    pub background: String,
    pub foreground: String,
    pub cursor: String,
    pub selection_bg: String,
    pub ansi: [String; 16],
}

impl Default for ThemeConfig {
    fn default() -> Self {
        Self::obsidian()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedThemePalette {
    pub background: [u8; 3],
    pub foreground: [u8; 3],
    pub cursor: [u8; 3],
    pub selection_bg: [u8; 3],
    pub ansi: [[u8; 3]; 16],
    pub is_light: bool,
}

impl ThemeConfig {
    /// Linear / Raycast / Cursor inspired cool obsidian theme with crisp semantic contrast.
    pub fn obsidian() -> Self {
        Self {
            name: "Obsidian".into(),
            background: "#121318".into(),
            foreground: "#E6E8EF".into(),
            cursor: "#7C8CFF".into(),
            selection_bg: "#2C3B66".into(),
            ansi: [
                "#1E2028".into(), // black
                "#F07178".into(), // red
                "#7ED6A5".into(), // green
                "#E8C574".into(), // yellow
                "#7AA2F7".into(), // blue
                "#BB9AF7".into(), // magenta
                "#73DACA".into(), // cyan
                "#C8CEDE".into(), // white
                "#5A6078".into(), // bright black
                "#FF8A93".into(), // bright red
                "#9CE8BD".into(), // bright green
                "#F7DA94".into(), // bright yellow
                "#9BB8FF".into(), // bright blue
                "#D2B7FF".into(), // bright magenta
                "#95EFE0".into(), // bright cyan
                "#F4F6FB".into(), // bright white
            ],
        }
    }

    /// Refined dark charcoal theme matching Windows Terminal daily driver aesthetics.
    pub fn windows_charcoal() -> Self {
        Self {
            name: "Windows Charcoal".into(),
            background: "#181818".into(),
            foreground: "#E5E5E5".into(),
            cursor: "#E5E5E5".into(),
            selection_bg: "#264F78".into(),
            ansi: [
                "#242424".into(), // black
                "#D77777".into(), // red
                "#8FBC8F".into(), // green
                "#D6BD7A".into(), // yellow
                "#8AADD4".into(), // blue
                "#B6A0CC".into(), // magenta
                "#85B8B5".into(), // cyan
                "#D4D4D4".into(), // white
                "#808080".into(), // bright black
                "#EFA0A0".into(), // bright red
                "#A9D5A0".into(), // bright green
                "#E8D39A".into(), // bright yellow
                "#A9C7EB".into(), // bright blue
                "#CDB8E2".into(), // bright magenta
                "#A4D3CF".into(), // bright cyan
                "#FFFFFF".into(), // bright white
            ],
        }
    }

    /// Official Windows Terminal default color scheme: Campbell.
    pub fn campbell() -> Self {
        Self {
            name: "Campbell".into(),
            background: "#0C0C0C".into(),
            foreground: "#CCCCCC".into(),
            cursor: "#FFFFFF".into(),
            selection_bg: "#264F78".into(),
            ansi: [
                "#0C0C0C".into(), // black
                "#C50F1F".into(), // red
                "#13A10E".into(), // green
                "#C19C00".into(), // yellow
                "#0037DA".into(), // blue
                "#881798".into(), // magenta
                "#3A96DD".into(), // cyan
                "#CCCCCC".into(), // white
                "#767676".into(), // bright black
                "#E74856".into(), // bright red
                "#16C60C".into(), // bright green
                "#F9F1A5".into(), // bright yellow
                "#3B78FF".into(), // bright blue
                "#B4009E".into(), // bright magenta
                "#61D6D6".into(), // bright cyan
                "#F2F2F2".into(), // bright white
            ],
        }
    }

    /// Windows Terminal built-in One Half Dark scheme.
    pub fn one_half_dark() -> Self {
        Self {
            name: "One Half Dark".into(),
            background: "#282C34".into(),
            foreground: "#DCDFE4".into(),
            cursor: "#61AFEF".into(),
            selection_bg: "#3E4451".into(),
            ansi: [
                "#282C34".into(), // black
                "#E06C75".into(), // red
                "#98C379".into(), // green
                "#E5C07B".into(), // yellow
                "#61AFEF".into(), // blue
                "#C678DD".into(), // magenta
                "#56B6C2".into(), // cyan
                "#DCDFE4".into(), // white
                "#5A6374".into(), // bright black
                "#E06C75".into(), // bright red
                "#98C379".into(), // bright green
                "#E5C07B".into(), // bright yellow
                "#61AFEF".into(), // bright blue
                "#C678DD".into(), // bright magenta
                "#56B6C2".into(), // bright cyan
                "#FFFFFF".into(), // bright white
            ],
        }
    }

    /// Windows 11 Fluent Light theme with high-contrast ANSI palette.
    pub fn windows_light() -> Self {
        Self {
            name: "Windows Light".into(),
            background: "#FAFAFA".into(),
            foreground: "#1F1F1F".into(),
            cursor: "#005FB8".into(),
            selection_bg: "#CCE4F7".into(),
            ansi: [
                "#1F1F1F".into(), // black
                "#C50F1F".into(), // red
                "#107C10".into(), // green
                "#9D5D00".into(), // yellow
                "#005FB8".into(), // blue
                "#881798".into(), // magenta
                "#007C8C".into(), // cyan
                "#767676".into(), // white
                "#5C5C5C".into(), // bright black
                "#E74856".into(), // bright red
                "#13A10E".into(), // bright green
                "#C19C00".into(), // bright yellow
                "#0F6CBD".into(), // bright blue
                "#B4009E".into(), // bright magenta
                "#038387".into(), // bright cyan
                "#4A4A4A".into(), // bright white
            ],
        }
    }

    pub fn builtin_themes() -> Vec<ThemeConfig> {
        vec![
            Self::obsidian(),
            Self::windows_charcoal(),
            Self::campbell(),
            Self::one_half_dark(),
            Self::windows_light(),
        ]
    }

    pub fn by_name(name: &str) -> Option<ThemeConfig> {
        Self::builtin_themes()
            .into_iter()
            .find(|t| t.name.eq_ignore_ascii_case(name))
    }

    pub fn is_light(&self) -> bool {
        let [r, g, b] = self.background_rgb();
        let lum = (0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32) / 255.0;
        lum > 0.5
    }

    pub fn background_rgb(&self) -> [u8; 3] {
        parse_hex_rgb(&self.background).unwrap_or([0x18, 0x18, 0x18])
    }

    pub fn foreground_rgb(&self) -> [u8; 3] {
        parse_hex_rgb(&self.foreground).unwrap_or([0xE5, 0xE5, 0xE5])
    }

    pub fn cursor_rgb(&self) -> [u8; 3] {
        parse_hex_rgb(&self.cursor).unwrap_or([0xE5, 0xE5, 0xE5])
    }

    pub fn selection_bg_rgb(&self) -> [u8; 3] {
        parse_hex_rgb(&self.selection_bg).unwrap_or([0x37, 0x37, 0x37])
    }

    pub fn ansi_rgb(&self, index: usize) -> [u8; 3] {
        self.ansi
            .get(index)
            .and_then(|s| parse_hex_rgb(s))
            .unwrap_or([0xD4, 0xD4, 0xD4])
    }

    /// Precomputes all RGB values once per theme change so hot render paths avoid hex parsing.
    pub fn resolved_palette(&self) -> ResolvedThemePalette {
        let background = self.background_rgb();
        let lum = (0.299 * background[0] as f32
            + 0.587 * background[1] as f32
            + 0.114 * background[2] as f32)
            / 255.0;
        let mut ansi = [[0xD4, 0xD4, 0xD4]; 16];
        for (i, slot) in ansi.iter_mut().enumerate() {
            *slot = self.ansi_rgb(i);
        }
        ResolvedThemePalette {
            background,
            foreground: self.foreground_rgb(),
            cursor: self.cursor_rgb(),
            selection_bg: self.selection_bg_rgb(),
            ansi,
            is_light: lum > 0.5,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct KeybindingsConfig {
    pub new_tab: String,
    #[serde(alias = "close_pane")]
    pub close_tab: String,
    pub copy: String,
    pub paste: String,
    pub toggle_sidebar: String,
}

impl Default for KeybindingsConfig {
    fn default() -> Self {
        Self {
            new_tab: "Ctrl+Shift+T".into(),
            close_tab: "Ctrl+Shift+W".into(),
            copy: "Ctrl+Shift+C".into(),
            paste: "Ctrl+Shift+V".into(),
            toggle_sidebar: "Ctrl+B".into(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub general: GeneralConfig,
    pub font: FontConfig,
    pub appearance: AppearanceConfig,
    pub keybindings: KeybindingsConfig,
}

impl AppConfig {
    pub fn load_from_path(path: &Path) -> Result<Self> {
        let raw = std::fs::read_to_string(path)
            .with_context(|| format!("failed to read config {}", path.display()))?;
        let cfg: AppConfig = toml::from_str(&raw)
            .with_context(|| format!("failed to parse TOML config {}", path.display()))?;
        Ok(cfg)
    }

    pub fn save_to_path(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let body = toml::to_string_pretty(self)?;
        std::fs::write(path, body)?;
        Ok(())
    }
}

pub fn parse_hex_rgb(input: &str) -> Option<[u8; 3]> {
    let hex = input.trim().strip_prefix('#').unwrap_or(input.trim());
    if hex.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some([r, g, b])
}

/// Resolves config directory with portable mode taking priority over `%APPDATA%\aeterm`.
pub fn resolve_config_dir() -> (PathBuf, PathBuf) {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for candidate in ["config.toml", "aeterm.toml"] {
                let p = dir.join(candidate);
                if p.is_file() {
                    return (dir.to_path_buf(), p);
                }
            }
        }
    }

    let dir = std::env::var_os("APPDATA")
        .map(|base| PathBuf::from(base).join("aeterm"))
        .or_else(|| ProjectDirs::from("io", "aeterm", "aeterm").map(|d| d.config_dir().to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));
    let file = dir.join("config.toml");
    (dir, file)
}

pub struct ConfigManager {
    pub config_dir: PathBuf,
    pub config_path: PathBuf,
    _watcher: Option<RecommendedWatcher>,
}

impl ConfigManager {
    pub fn load_or_create() -> (Self, AppConfig) {
        let (config_dir, config_path) = resolve_config_dir();
        let cfg = if config_path.is_file() {
            match AppConfig::load_from_path(&config_path) {
                Ok(c) => c,
                Err(err) => {
                    warn!(path = %config_path.display(), %err, "Using default config");
                    AppConfig::default()
                }
            }
        } else {
            let def = AppConfig::default();
            if let Err(err) = def.save_to_path(&config_path) {
                warn!(path = %config_path.display(), %err, "Failed to write default config");
            } else {
                info!(path = %config_path.display(), "Created default config.toml");
            }
            def
        };
        (
            Self {
                config_dir,
                config_path,
                _watcher: None,
            },
            cfg,
        )
    }

    pub fn snapshot_path(&self) -> PathBuf {
        self.config_dir.join("state").join("snapshot.json")
    }

    pub fn start_watching(&mut self, on_reload: Arc<dyn Fn(AppConfig) + Send + Sync + 'static>) {
        let watch_dir = self.config_dir.clone();
        let target_file = self.config_path.clone();
        let mut last_reload = Instant::now() - Duration::from_secs(1);

        let watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
            let Ok(event) = res else {
                return;
            };
            let touches_config = event.paths.iter().any(|p| {
                p.file_name() == target_file.file_name()
            });
            if !touches_config {
                return;
            }
            let now = Instant::now();
            if now.duration_since(last_reload) < Duration::from_millis(150) {
                return;
            }
            last_reload = now;
            if let Ok(cfg) = AppConfig::load_from_path(&target_file) {
                info!(path = %target_file.display(), "Reloaded config.toml");
                on_reload(cfg);
            }
        });

        match watcher {
            Ok(mut w) => {
                let _ = std::fs::create_dir_all(&watch_dir);
                if let Err(err) = w.watch(&watch_dir, RecursiveMode::NonRecursive) {
                    warn!(dir = %watch_dir.display(), %err, "Failed to watch config directory");
                } else {
                    self._watcher = Some(w);
                }
            }
            Err(err) => {
                warn!(%err, "Failed to create config file watcher");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toml_round_trip_and_hex_parse() {
        let cfg = AppConfig::default();
        let text = toml::to_string_pretty(&cfg).expect("serialize");
        let parsed: AppConfig = toml::from_str(&text).expect("deserialize");
        assert_eq!(parsed.font.size, cfg.font.size);
        assert!(!parsed.general.copy_on_select);
        assert_eq!(parsed.appearance.backdrop, BackdropMode::MicaAlt);
        assert_eq!(parsed.appearance.cursor_style, CursorStyleConfig::Beam);
        assert!(parsed.appearance.cursor_blink);
        assert_eq!(ThemeConfig::windows_charcoal().selection_bg, "#264F78");
        assert_eq!(parse_hex_rgb("#7AA2F7"), Some([0x7A, 0xA2, 0xF7]));

        let legacy: AppConfig = toml::from_str(
            r#"
[general]
scrollback_lines = 5000

[appearance]
divider_px = 2.0

[keybindings]
close_pane = "Ctrl+W"
split_horizontal = "Alt+Shift+D"
split_vertical = "Alt+Shift+-"
"#,
        )
        .expect("deserialize legacy config");
        assert_eq!(legacy.general.scrollback_lines, 5000);
        assert!(!legacy.general.copy_on_select);
        assert_eq!(legacy.general.language, LanguageConfig::Auto);
        assert_eq!(legacy.keybindings.close_tab, "Ctrl+W");

        let zh: AppConfig =
            toml::from_str("[general]\nlanguage = \"zh_cn\"\n").expect("parse zh_cn");
        assert_eq!(zh.general.language, LanguageConfig::ZhCn);
        let en: AppConfig =
            toml::from_str("[general]\nlanguage = \"en_us\"\n").expect("parse en_us");
        assert_eq!(en.general.language, LanguageConfig::EnUs);
    }

    #[test]
    fn language_config_resolves_with_system_hint() {
        assert_eq!(LanguageConfig::Auto.resolve_with_system(true), UiLocale::ZhCn);
        assert_eq!(LanguageConfig::Auto.resolve_with_system(false), UiLocale::EnUs);
        assert_eq!(LanguageConfig::ZhCn.resolve_with_system(false), UiLocale::ZhCn);
        assert_eq!(LanguageConfig::EnUs.resolve_with_system(true), UiLocale::EnUs);
    }

    #[test]
    fn builtin_themes_and_luminance() {
        let themes = ThemeConfig::builtin_themes();
        assert_eq!(themes.len(), 5);
        assert_eq!(ThemeConfig::default().name, "Obsidian");
        assert!(!ThemeConfig::obsidian().is_light());
        assert!(!ThemeConfig::windows_charcoal().is_light());
        assert!(!ThemeConfig::campbell().is_light());
        assert!(!ThemeConfig::one_half_dark().is_light());
        assert!(ThemeConfig::windows_light().is_light());
        assert_eq!(
            ThemeConfig::by_name("campbell").map(|t| t.name),
            Some("Campbell".into())
        );
    }
}
