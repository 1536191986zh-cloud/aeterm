use aeterm_core::FontConfig;
use cosmic_text::{
    Attrs, Buffer, Family, FontSystem, Metrics, Shaping, Style, SwashCache, SwashContent, Weight,
};
use std::collections::HashMap;
use tracing::warn;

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

pub struct GlyphAtlas {
    font_system: FontSystem,
    swash_cache: SwashCache,
    font_config: FontConfig,
    scale_factor: f32,
    metrics: CellMetrics,
    cache: HashMap<GlyphKey, Option<GlyphEntry>>,
    pixels: Vec<u8>,
    dirty: bool,
    cursor_x: u32,
    cursor_y: u32,
    row_height: u32,
}

impl GlyphAtlas {
    pub fn new(font_config: FontConfig, scale_factor: f32) -> Self {
        let mut font_system = FontSystem::new();
        let swash_cache = SwashCache::new();
        let scale_factor = scale_factor.max(0.5);
        let metrics = compute_cell_metrics(&mut font_system, &font_config, scale_factor);

        Self {
            font_system,
            swash_cache,
            font_config,
            scale_factor,
            metrics,
            cache: HashMap::new(),
            pixels: vec![0u8; (ATLAS_SIZE * ATLAS_SIZE * 4) as usize],
            dirty: true,
            cursor_x: 1,
            cursor_y: 1,
            row_height: 0,
        }
    }

    pub fn metrics(&self) -> CellMetrics {
        self.metrics
    }

    pub fn update_font(&mut self, font_config: FontConfig, scale_factor: f32) -> bool {
        let scale_factor = scale_factor.max(0.5);
        let changed = self.font_config.family != font_config.family
            || (self.font_config.size - font_config.size).abs() > 0.01
            || (self.font_config.line_height - font_config.line_height).abs() > 0.01
            || (self.scale_factor - scale_factor).abs() > 0.01;
        if !changed {
            return false;
        }
        self.font_config = font_config;
        self.scale_factor = scale_factor;
        self.metrics = compute_cell_metrics(&mut self.font_system, &self.font_config, scale_factor);
        self.clear();
        true
    }

    pub fn clear(&mut self) {
        self.cache.clear();
        self.pixels.fill(0);
        self.cursor_x = 1;
        self.cursor_y = 1;
        self.row_height = 0;
        self.dirty = true;
    }

    pub fn take_dirty_pixels(&mut self) -> Option<&[u8]> {
        if self.dirty {
            self.dirty = false;
            Some(&self.pixels)
        } else {
            None
        }
    }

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

    fn rasterize(&mut self, ch: char, bold: bool, italic: bool, wide: bool) -> Option<GlyphEntry> {
        let font_px = self.metrics.font_size_px;
        let line_px = self.metrics.height;
        let mut buffer = Buffer::new(&mut self.font_system, Metrics::new(font_px, line_px));
        buffer.set_size(Some(self.metrics.width * 4.0), Some(line_px * 2.0));

        let weight = if bold { Weight::BOLD } else { Weight::NORMAL };
        let style = if italic { Style::Italic } else { Style::Normal };
        let family = if is_pua_nerd_font(ch) {
            // Prefer configured Nerd Font family when available for PUA icons.
            self.font_config
                .fallback_families
                .iter()
                .find(|f| f.to_ascii_lowercase().contains("nerd"))
                .map(|s| Family::Name(s.as_str()))
                .unwrap_or(Family::Monospace)
        } else {
            Family::Name(self.font_config.family.as_str())
        };

        let attrs = Attrs::new().family(family).weight(weight).style(style);
        let mut text_buf = [0u8; 4];
        let text = ch.encode_utf8(&mut text_buf);
        buffer.set_text(text, &attrs, Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.font_system, false);

        let run = buffer.layout_runs().next()?;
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
        self.dirty = true;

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

fn compute_cell_metrics(
    font_system: &mut FontSystem,
    cfg: &FontConfig,
    scale_factor: f32,
) -> CellMetrics {
    let font_size_px = (cfg.size * scale_factor).max(8.0).round();
    let line_height_px = (font_size_px * cfg.line_height.max(1.0)).ceil();

    let mut buffer = Buffer::new(font_system, Metrics::new(font_size_px, line_height_px));
    buffer.set_size(Some(font_size_px * 4.0), Some(line_height_px * 2.0));
    let attrs = Attrs::new().family(Family::Name(cfg.family.as_str()));
    buffer.set_text("M", &attrs, Shaping::Advanced, None);
    buffer.shape_until_scroll(font_system, false);

    let measured_w = buffer
        .layout_runs()
        .next()
        .and_then(|r| r.glyphs.first().map(|g| g.w))
        .unwrap_or(font_size_px * 0.6);

    let width = measured_w.ceil().max(4.0);
    let height = line_height_px.max(8.0);
    let ascent = (line_height_px * 0.78).round();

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
}
