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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralConfig {
    pub default_shell: Option<String>,
    pub scrollback_lines: usize,
    pub restore_snapshot: bool,
    pub show_sidebar: bool,
    pub sidebar_width: f32,
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            default_shell: None,
            scrollback_lines: 10_000,
            restore_snapshot: true,
            show_sidebar: true,
            sidebar_width: 228.0,
        }
    }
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
            size: 14.0,
            line_height: 1.25,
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
    pub divider_px: f32,
    pub theme: ThemeConfig,
}

impl Default for AppearanceConfig {
    fn default() -> Self {
        Self {
            backdrop: BackdropMode::MicaAlt,
            background_opacity: 0.78,
            padding_x: 10.0,
            padding_y: 8.0,
            divider_px: 4.0,
            theme: ThemeConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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
        Self {
            name: "aeterm-dark".into(),
            background: "#12151C".into(),
            foreground: "#E6EAF2".into(),
            cursor: "#7AA2F7".into(),
            selection_bg: "#2D3C5C".into(),
            ansi: [
                "#1E222B".into(), // black
                "#F7768E".into(), // red
                "#9ECE6A".into(), // green
                "#E0AF68".into(), // yellow
                "#7AA2F7".into(), // blue
                "#BB9AF7".into(), // magenta
                "#7DCFFF".into(), // cyan
                "#C0CAF5".into(), // white
                "#565F89".into(), // bright black
                "#FF899D".into(), // bright red
                "#B9F27C".into(), // bright green
                "#F0C674".into(), // bright yellow
                "#89B4FA".into(), // bright blue
                "#CBA6F7".into(), // bright magenta
                "#94E2D5".into(), // bright cyan
                "#F5F7FF".into(), // bright white
            ],
        }
    }
}

impl ThemeConfig {
    pub fn background_rgb(&self) -> [u8; 3] {
        parse_hex_rgb(&self.background).unwrap_or([0x12, 0x15, 0x1C])
    }

    pub fn foreground_rgb(&self) -> [u8; 3] {
        parse_hex_rgb(&self.foreground).unwrap_or([0xE6, 0xEA, 0xF2])
    }

    pub fn cursor_rgb(&self) -> [u8; 3] {
        parse_hex_rgb(&self.cursor).unwrap_or([0x7A, 0xA2, 0xF7])
    }

    pub fn selection_bg_rgb(&self) -> [u8; 3] {
        parse_hex_rgb(&self.selection_bg).unwrap_or([0x2D, 0x3C, 0x5C])
    }

    pub fn ansi_rgb(&self, index: usize) -> [u8; 3] {
        self.ansi
            .get(index)
            .and_then(|s| parse_hex_rgb(s))
            .unwrap_or([0xC0, 0xCA, 0xF5])
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct KeybindingsConfig {
    pub new_tab: String,
    pub close_pane: String,
    pub split_horizontal: String,
    pub split_vertical: String,
    pub copy: String,
    pub paste: String,
    pub toggle_sidebar: String,
}

impl Default for KeybindingsConfig {
    fn default() -> Self {
        Self {
            new_tab: "Ctrl+Shift+T".into(),
            close_pane: "Ctrl+Shift+W".into(),
            split_horizontal: "Alt+Shift+D".into(),
            split_vertical: "Alt+Shift+-".into(),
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

    let dir = ProjectDirs::from("io", "aeterm", "aeterm")
        .map(|d| d.config_dir().to_path_buf())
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
        assert_eq!(parsed.appearance.backdrop, BackdropMode::MicaAlt);
        assert_eq!(parse_hex_rgb("#7AA2F7"), Some([0x7A, 0xA2, 0xF7]));
    }
}
