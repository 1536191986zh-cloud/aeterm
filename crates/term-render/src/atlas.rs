use aeterm_core::FontConfig;
use cosmic_text::{
    Attrs, Buffer, Family, FontSystem, Metrics, Shaping, Style, SwashCache, SwashContent, Weight,
};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use tracing::{debug, info, warn};

pub const ATLAS_SIZE: u32 = 2048;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct GlyphKey {
    ch: char,
    bold: bool,
    italic: bool,
    wide: bool,
    font_size_bits: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct GlyphEntry {
    pub uv_min: [f32; 2],
    pub uv_max: [f32; 2],
    pub offset: [f32; 2],
    pub size: [f32; 2],
    pub is_color: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct CellMetrics {
    pub width: f32,
    pub height: f32,
    pub ascent: f32,
    pub font_size_px: f32,
}

struct ResolvedFonts {
    primary_mono: Option<String>,
    nerd_font: Option<String>,
    cjk_font: Option<String>,
}

pub struct AtlasDirtyUpload<'a> {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub data: &'a [u8],
    pub bytes_per_row: u32,
}

const ASCII_CACHE_LEN: usize = 128 * 4;

pub struct GlyphAtlas {
    font_system: FontSystem,
    swash_cache: SwashCache,
    scratch_buffer: Buffer,
    font_config: FontConfig,
    resolved: ResolvedFonts,
    scale_factor: f32,
    metrics: CellMetrics,
    ascii_cache: [Option<Option<GlyphEntry>>; ASCII_CACHE_LEN],
    cache: HashMap<GlyphKey, Option<GlyphEntry>>,
    pixels: Vec<u8>,
    dirty_rect: Option<[u32; 4]>,
    epoch: u64,
    cursor_x: u32,
    cursor_y: u32,
    row_height: u32,
}

impl GlyphAtlas {
    pub fn new(font_config: FontConfig, scale_factor: f32) -> Self {
        let mut font_system = FontSystem::new();
        load_windows_extra_fonts(&mut font_system);
        let swash_cache = SwashCache::new();
        let scale_factor = scale_factor.max(0.5);
        let resolved = resolve_fonts(&mut font_system, &font_config);
        let metrics = compute_cell_metrics(&mut font_system, &font_config, &resolved, scale_factor);
        let mut scratch_buffer = Buffer::new(
            &mut font_system,
            Metrics::new(metrics.font_size_px, metrics.height),
        );
        scratch_buffer.set_size(Some(metrics.width * 4.0), Some(metrics.height * 2.0));

        Self {
            font_system,
            swash_cache,
            scratch_buffer,
            font_config,
            resolved,
            scale_factor,
            metrics,
            ascii_cache: [None; ASCII_CACHE_LEN],
            cache: HashMap::new(),
            pixels: vec![0u8; (ATLAS_SIZE * ATLAS_SIZE * 4) as usize],
            dirty_rect: None,
            epoch: 1,
            cursor_x: 1,
            cursor_y: 1,
            row_height: 0,
        }
    }

    pub fn metrics(&self) -> CellMetrics {
        self.metrics
    }

    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    pub fn resolved_primary_font(&self) -> Option<&str> {
        self.resolved.primary_mono.as_deref()
    }

    /// Returns sorted, deduplicated monospace font family names available in `fontdb`.
    pub fn available_mono_fonts(&self) -> Vec<String> {
        let mut seen: HashMap<String, String> = HashMap::new();
        for face in self.font_system.db().faces() {
            for (name, _) in &face.families {
                let lower = name.to_ascii_lowercase();
                if face.monospaced || is_known_mono_name(&lower) {
                    seen.entry(lower).or_insert_with(|| name.clone());
                }
            }
        }
        let mut names: Vec<String> = seen.into_values().collect();
        names.sort_by_key(|a| a.to_ascii_lowercase());
        names
    }

    pub fn update_font(&mut self, font_config: FontConfig, scale_factor: f32) -> bool {
        let scale_factor = scale_factor.max(0.5);
        let changed = self.font_config.family != font_config.family
            || self.font_config.fallback_families != font_config.fallback_families
            || (self.font_config.size - font_config.size).abs() > 0.01
            || (self.font_config.line_height - font_config.line_height).abs() > 0.01
            || (self.scale_factor - scale_factor).abs() > 0.01;
        if !changed {
            return false;
        }
        self.font_config = font_config;
        self.scale_factor = scale_factor;
        self.resolved = resolve_fonts(&mut self.font_system, &self.font_config);
        self.metrics = compute_cell_metrics(
            &mut self.font_system,
            &self.font_config,
            &self.resolved,
            scale_factor,
        );
        self.scratch_buffer
            .set_metrics(Metrics::new(self.metrics.font_size_px, self.metrics.height));
        self.scratch_buffer.set_size(
            Some(self.metrics.width * 4.0),
            Some(self.metrics.height * 2.0),
        );
        self.clear();
        true
    }

    pub fn clear(&mut self) {
        self.ascii_cache.fill(None);
        self.cache.clear();
        self.pixels.fill(0);
        self.cursor_x = 1;
        self.cursor_y = 1;
        self.row_height = 0;
        self.dirty_rect = Some([0, 0, ATLAS_SIZE, ATLAS_SIZE]);
        self.epoch = self.epoch.wrapping_add(1);
    }

    pub fn take_dirty_upload(&mut self) -> Option<AtlasDirtyUpload<'_>> {
        let [min_x, min_y, max_x, max_y] = self.dirty_rect.take()?;
        let x = min_x.min(ATLAS_SIZE);
        let y = min_y.min(ATLAS_SIZE);
        let width = max_x.min(ATLAS_SIZE).saturating_sub(x);
        let height = max_y.min(ATLAS_SIZE).saturating_sub(y);
        if width == 0 || height == 0 {
            return None;
        }
        let start = ((y * ATLAS_SIZE + x) * 4) as usize;
        let end = start + (((height - 1) * ATLAS_SIZE + width) * 4) as usize;
        Some(AtlasDirtyUpload {
            x,
            y,
            width,
            height,
            data: &self.pixels[start..end],
            bytes_per_row: ATLAS_SIZE * 4,
        })
    }

    #[inline]
    pub fn get_or_rasterize(
        &mut self,
        ch: char,
        bold: bool,
        italic: bool,
        wide: bool,
    ) -> Option<GlyphEntry> {
        if ch.is_control() || ch == ' ' {
            return None;
        }
        if !wide && (ch as u32) < 128 {
            let slot = (ch as usize) * 4 + (bold as usize) * 2 + (italic as usize);
            if let Some(entry) = self.ascii_cache[slot] {
                return entry;
            }
            let entry = self.rasterize(ch, bold, italic, false);
            self.ascii_cache[slot] = Some(entry);
            return entry;
        }
        let key = GlyphKey {
            ch,
            bold,
            italic,
            wide,
            font_size_bits: self.metrics.font_size_px.to_bits(),
        };
        if let Some(entry) = self.cache.get(&key) {
            return *entry;
        }

        let entry = self.rasterize(ch, bold, italic, wide);
        self.cache.insert(key, entry);
        entry
    }

    fn mark_dirty_rect(&mut self, x: u32, y: u32, w: u32, h: u32) {
        let max_x = (x + w).min(ATLAS_SIZE);
        let max_y = (y + h).min(ATLAS_SIZE);
        self.dirty_rect = match self.dirty_rect {
            Some([ax, ay, bx, by]) => Some([ax.min(x), ay.min(y), bx.max(max_x), by.max(max_y)]),
            None => Some([x, y, max_x, max_y]),
        };
    }

    fn rasterize(&mut self, ch: char, bold: bool, italic: bool, wide: bool) -> Option<GlyphEntry> {
        let weight = if bold { Weight::BOLD } else { Weight::NORMAL };
        let style = if italic { Style::Italic } else { Style::Normal };
        let family = if is_pua_nerd_font(ch) {
            self.resolved
                .nerd_font
                .as_deref()
                .or(self.resolved.primary_mono.as_deref())
                .map(Family::Name)
                .unwrap_or(Family::Monospace)
        } else if wide || is_cjk(ch) {
            self.resolved
                .cjk_font
                .as_deref()
                .or(self.resolved.primary_mono.as_deref())
                .map(Family::Name)
                .unwrap_or(Family::SansSerif)
        } else {
            self.resolved
                .primary_mono
                .as_deref()
                .map(Family::Name)
                .unwrap_or(Family::Monospace)
        };

        let attrs = Attrs::new().family(family).weight(weight).style(style);
        let mut text_buf = [0u8; 4];
        let text = ch.encode_utf8(&mut text_buf);
        self.scratch_buffer
            .set_text(text, &attrs, Shaping::Advanced, None);
        self.scratch_buffer
            .shape_until_scroll(&mut self.font_system, false);

        let run = self.scratch_buffer.layout_runs().next()?;
        let glyph = run.glyphs.first()?;
        let physical = glyph.physical((0.0, 0.0), 1.0);
        let image = self
            .swash_cache
            .get_image_uncached(&mut self.font_system, physical.cache_key)?;

        let gw = image.placement.width;
        let gh = image.placement.height;
        if gw == 0 || gh == 0 {
            return None;
        }

        if self.cursor_x + gw + 2 >= ATLAS_SIZE {
            self.cursor_x = 1;
            self.cursor_y += self.row_height + 2;
            self.row_height = 0;
        }
        if self.cursor_y + gh + 2 >= ATLAS_SIZE {
            warn!("Glyph atlas full, resetting cache");
            self.clear();
        }

        let ax = self.cursor_x;
        let ay = self.cursor_y;
        self.cursor_x += gw + 2;
        self.row_height = self.row_height.max(gh);

        let is_color = matches!(image.content, SwashContent::Color);
        match image.content {
            SwashContent::Mask => {
                for y in 0..gh {
                    for x in 0..gw {
                        let a = image.data[(y * gw + x) as usize];
                        let dst = (((ay + y) * ATLAS_SIZE + (ax + x)) * 4) as usize;
                        self.pixels[dst] = 255;
                        self.pixels[dst + 1] = 255;
                        self.pixels[dst + 2] = 255;
                        self.pixels[dst + 3] = a;
                    }
                }
            }
            SwashContent::SubpixelMask => {
                for y in 0..gh {
                    for x in 0..gw {
                        let src = ((y * gw + x) * 4) as usize;
                        let r = image.data[src] as u16;
                        let g = image.data[src + 1] as u16;
                        let b = image.data[src + 2] as u16;
                        let a = ((r + g + b) / 3) as u8;
                        let dst = (((ay + y) * ATLAS_SIZE + (ax + x)) * 4) as usize;
                        self.pixels[dst] = 255;
                        self.pixels[dst + 1] = 255;
                        self.pixels[dst + 2] = 255;
                        self.pixels[dst + 3] = a;
                    }
                }
            }
            SwashContent::Color => {
                for y in 0..gh {
                    for x in 0..gw {
                        let src = ((y * gw + x) * 4) as usize;
                        let dst = (((ay + y) * ATLAS_SIZE + (ax + x)) * 4) as usize;
                        self.pixels[dst..dst + 4].copy_from_slice(&image.data[src..src + 4]);
                    }
                }
            }
        }
        self.mark_dirty_rect(ax, ay, gw, gh);

        let inv = 1.0 / ATLAS_SIZE as f32;
        let uv_min = [ax as f32 * inv, ay as f32 * inv];
        let uv_max = [(ax + gw) as f32 * inv, (ay + gh) as f32 * inv];

        let mut draw_w = gw as f32;
        let mut draw_h = gh as f32;
        let mut offset_x = physical.x as f32 + image.placement.left as f32;
        let mut offset_y = self.metrics.ascent - image.placement.top as f32;

        // Keep oversized Nerd Font / emoji glyphs cleanly bounded inside cell(s).
        let max_w = if wide {
            self.metrics.width * 2.0
        } else {
            self.metrics.width * 1.15
        };
        let max_h = self.metrics.height;
        if is_pua_nerd_font(ch) || is_color {
            let scale = (max_w / draw_w).min(max_h / draw_h).min(1.0);
            if scale < 1.0 {
                draw_w *= scale;
                draw_h *= scale;
                let cell_w = if wide {
                    self.metrics.width * 2.0
                } else {
                    self.metrics.width
                };
                offset_x = (cell_w - draw_w) * 0.5;
                offset_y = (max_h - draw_h) * 0.5;
            }
        } else if wide && draw_w > max_w {
            let scale = (max_w / draw_w).min(1.0);
            draw_w *= scale;
            draw_h *= scale;
            offset_x = (max_w - draw_w) * 0.5;
            offset_y = (max_h - draw_h) * 0.5;
        } else if wide {
            offset_x = offset_x.max(0.0);
        }

        Some(GlyphEntry {
            uv_min,
            uv_max,
            offset: [offset_x, offset_y],
            size: [draw_w, draw_h],
            is_color,
        })
    }
}

fn is_pua_nerd_font(ch: char) -> bool {
    let c = ch as u32;
    (0xE000..=0xF8FF).contains(&c)
        || (0xF0000..=0xFFFFD).contains(&c)
        || (0x100000..=0x10FFFD).contains(&c)
}

fn is_cjk(ch: char) -> bool {
    let c = ch as u32;
    (0x2E80..=0x9FFF).contains(&c)
        || (0xF900..=0xFAFF).contains(&c)
        || (0xFF00..=0xFFEF).contains(&c)
        || (0x20000..=0x2FA1F).contains(&c)
}

fn is_known_mono_name(name_lower: &str) -> bool {
    name_lower.contains("mono")
        || name_lower.contains("consolas")
        || name_lower.contains("courier")
        || name_lower.contains("cascadia")
        || name_lower.contains("nerd font")
}

/// Discovers `Cascadia Mono` / `Cascadia Code` inside Windows Terminal's AppX package
/// (via HKCU AppModel registry) and user-installed fonts under `%LOCALAPPDATA%\Microsoft\Windows\Fonts`.
fn load_windows_extra_fonts(font_system: &mut FontSystem) {
    let db = font_system.db_mut();

    for root in find_windows_terminal_package_roots() {
        for file in [
            "CascadiaMono.ttf",
            "CascadiaMonoItalic.ttf",
            "CascadiaCode.ttf",
            "CascadiaCodeItalic.ttf",
        ] {
            let path = root.join(file);
            if path.is_file() {
                if let Err(err) = db.load_font_file(&path) {
                    debug!(path = %path.display(), %err, "Failed to load WT font");
                } else {
                    info!(path = %path.display(), "Loaded Windows Terminal font");
                }
            }
        }
    }

    if let Some(local_appdata) = std::env::var_os("LOCALAPPDATA") {
        let user_fonts = PathBuf::from(local_appdata)
            .join("Microsoft")
            .join("Windows")
            .join("Fonts");
        if let Ok(entries) = std::fs::read_dir(user_fonts) {
            for entry in entries.flatten() {
                let path = entry.path();
                if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                    if matches!(ext.to_ascii_lowercase().as_str(), "ttf" | "otf" | "ttc") {
                        let _ = db.load_font_file(&path);
                    }
                }
            }
        }
    }
}

fn find_windows_terminal_package_roots() -> Vec<PathBuf> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_READ, REG_EXPAND_SZ, REG_SZ,
    };

    let subkey_path: Vec<u16> = OsStr::new(
        r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages",
    )
    .encode_wide()
    .chain(std::iter::once(0))
    .collect();

    let mut parent: HKEY = std::ptr::null_mut();
    let res = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey_path.as_ptr(), 0, KEY_READ, &mut parent) };
    if res != ERROR_SUCCESS {
        return Vec::new();
    }

    let mut roots = Vec::new();
    let value_name: Vec<u16> = OsStr::new("PackageRootFolder")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let mut index = 0u32;
    loop {
        let mut name_buf = [0u16; 512];
        let mut name_len = name_buf.len() as u32;
        let er = unsafe {
            RegEnumKeyExW(
                parent,
                index,
                name_buf.as_mut_ptr(),
                &mut name_len,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        index += 1;
        if er != ERROR_SUCCESS {
            break;
        }
        let key_name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
        if !key_name.starts_with("Microsoft.WindowsTerminal") {
            continue;
        }
        let mut child_wide = name_buf[..name_len as usize].to_vec();
        child_wide.push(0);
        let mut child: HKEY = std::ptr::null_mut();
        if unsafe { RegOpenKeyExW(parent, child_wide.as_ptr(), 0, KEY_READ, &mut child) }
            != ERROR_SUCCESS
        {
            continue;
        }
        let mut reg_type = 0u32;
        let mut data = [0u8; 2048];
        let mut data_len = data.len() as u32;
        let qr = unsafe {
            RegQueryValueExW(
                child,
                value_name.as_ptr(),
                std::ptr::null_mut(),
                &mut reg_type,
                data.as_mut_ptr(),
                &mut data_len,
            )
        };
        unsafe {
            RegCloseKey(child);
        }
        if qr == ERROR_SUCCESS && (reg_type == REG_SZ || reg_type == REG_EXPAND_SZ) {
            let u16_len = (data_len as usize) / 2;
            let mut u16s = Vec::with_capacity(u16_len);
            for chunk in data[..u16_len * 2].chunks_exact(2) {
                u16s.push(u16::from_le_bytes([chunk[0], chunk[1]]));
            }
            let s = String::from_utf16_lossy(&u16s);
            let trimmed = s.trim_end_matches('\0').trim();
            if !trimmed.is_empty() {
                roots.push(PathBuf::from(trimmed));
            }
        }
    }

    unsafe {
        RegCloseKey(parent);
    }
    roots
}

fn resolve_fonts(font_system: &mut FontSystem, cfg: &FontConfig) -> ResolvedFonts {
    // Map lowercase family name -> canonical family name stored in fontdb.
    let mut families: HashMap<String, String> = HashMap::new();
    let mut mono_families: HashSet<String> = HashSet::new();

    for face in font_system.db().faces() {
        for (name, _) in &face.families {
            let lower = name.to_ascii_lowercase();
            families.entry(lower.clone()).or_insert_with(|| name.clone());
            if face.monospaced || is_known_mono_name(&lower) {
                mono_families.insert(lower);
            }
        }
    }

    let lookup = |candidate: &str| -> Option<String> {
        families.get(&candidate.to_ascii_lowercase()).cloned()
    };

    let builtin_mono = [
        "Cascadia Mono",
        "Cascadia Code",
        "JetBrainsMono Nerd Font Mono",
        "JetBrains Mono",
        "Consolas",
        "Courier New",
    ];

    let primary_mono = lookup(&cfg.family)
        .or_else(|| {
            cfg.fallback_families.iter().find_map(|f| {
                let lower = f.to_ascii_lowercase();
                if mono_families.contains(&lower) {
                    families.get(&lower).cloned()
                } else {
                    None
                }
            })
        })
        .or_else(|| builtin_mono.iter().find_map(|c| lookup(c)));

    if let Some(ref mono) = primary_mono {
        font_system.db_mut().set_monospace_family(mono);
    }

    let nerd_font = cfg.fallback_families.iter().find_map(|f| {
        let lower = f.to_ascii_lowercase();
        if lower.contains("nerd") || lower.contains("symbols") {
            families.get(&lower).cloned()
        } else {
            None
        }
    });

    let builtin_cjk = [
        "Microsoft YaHei UI",
        "Microsoft YaHei",
        "SimHei",
        "DengXian",
        "SimSun",
    ];
    let cjk_font = cfg
        .fallback_families
        .iter()
        .find_map(|f| {
            let lower = f.to_ascii_lowercase();
            if lower.contains("yahei")
                || lower.contains("hei")
                || lower.contains("song")
                || lower.contains("sun")
                || lower.contains("noto sans cjk")
                || lower.contains("sarasa")
                || lower.contains("dengxian")
            {
                families.get(&lower).cloned()
            } else {
                None
            }
        })
        .or_else(|| builtin_cjk.iter().find_map(|c| lookup(c)));

    ResolvedFonts {
        primary_mono,
        nerd_font,
        cjk_font,
    }
}

fn compute_cell_metrics(
    font_system: &mut FontSystem,
    cfg: &FontConfig,
    resolved: &ResolvedFonts,
    scale_factor: f32,
) -> CellMetrics {
    let font_size_px = (cfg.size * scale_factor).max(8.0).round();
    let line_height_px = (font_size_px * cfg.line_height.max(1.0))
        .round()
        .max(font_size_px + 2.0);

    let mut buffer = Buffer::new(font_system, Metrics::new(font_size_px, line_height_px));
    buffer.set_size(Some(font_size_px * 4.0), Some(line_height_px * 2.0));
    let family = resolved
        .primary_mono
        .as_deref()
        .map(Family::Name)
        .unwrap_or(Family::Monospace);
    let attrs = Attrs::new().family(family);
    buffer.set_text("0", &attrs, Shaping::Advanced, None);
    buffer.shape_until_scroll(font_system, false);

    let (measured_w, run_line_y) = buffer
        .layout_runs()
        .next()
        .map(|r| (r.glyphs.first().map(|g| g.w), r.line_y))
        .unwrap_or((None, line_height_px * 0.78));

    let width = measured_w.unwrap_or(font_size_px * 0.55).round().max(4.0);
    let height = line_height_px.max(8.0);
    let ascent = run_line_y.round().clamp(font_size_px * 0.6, height - 1.0);

    info!(
        primary = ?resolved.primary_mono,
        cjk = ?resolved.cjk_font,
        nerd = ?resolved.nerd_font,
        cell_w = width,
        cell_h = height,
        ascent,
        "Resolved terminal fonts"
    );

    CellMetrics {
        width,
        height,
        ascent,
        font_size_px,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_reasonable_cell_metrics() {
        let mut atlas = GlyphAtlas::new(FontConfig::default(), 1.0);
        let m = atlas.metrics();
        assert!(m.width >= 4.0 && m.width <= 32.0);
        assert!(m.height >= 10.0 && m.height <= 48.0);
        let _ = atlas.get_or_rasterize('A', false, false, false);
    }

    #[test]
    fn resolves_true_monospace_and_compact_cell_width() {
        let mut atlas = GlyphAtlas::new(FontConfig::default(), 1.0);
        let m = atlas.metrics();
        assert!(
            m.width <= 11.0,
            "Expected true monospace cell width <= 11.0 at 15px, got {} (resolved {:?})",
            m.width,
            atlas.resolved.primary_mono
        );
        assert!(
            !atlas.available_mono_fonts().is_empty(),
            "Expected at least one monospace font"
        );
        assert!(
            atlas.get_or_rasterize('A', false, false, false).is_some(),
            "Expected ASCII 'A' to rasterize"
        );
        assert!(
            atlas.get_or_rasterize('中', false, false, true).is_some(),
            "Expected CJK '中' to rasterize"
        );
    }

    #[test]
    fn dirty_rect_upload_is_tight_and_clear_bumps_epoch() {
        let mut atlas = GlyphAtlas::new(FontConfig::default(), 1.0);
        assert!(atlas.take_dirty_upload().is_none());
        let epoch0 = atlas.epoch();

        assert!(atlas.get_or_rasterize('A', false, false, false).is_some());
        let upload = atlas.take_dirty_upload().expect("dirty rect after glyph");
        assert!(upload.width > 0 && upload.width <= 32);
        assert!(upload.height > 0 && upload.height <= 48);
        assert_eq!(upload.bytes_per_row, ATLAS_SIZE * 4);
        assert!(
            upload.data.len() < (ATLAS_SIZE * ATLAS_SIZE * 4) as usize / 2,
            "single glyph dirty upload should be much smaller than full atlas, got {} bytes",
            upload.data.len()
        );
        // Second lookup is cached (ASCII fast path) and produces no dirty upload.
        assert!(atlas.get_or_rasterize('A', false, false, false).is_some());
        assert!(atlas.take_dirty_upload().is_none());

        atlas.clear();
        assert!(atlas.epoch() > epoch0);
        let full = atlas.take_dirty_upload().expect("full dirty after clear");
        assert_eq!((full.x, full.y, full.width, full.height), (0, 0, ATLAS_SIZE, ATLAS_SIZE));
    }
}
