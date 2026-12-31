use crate::atlas::{CellMetrics, GlyphAtlas, ATLAS_SIZE};
use crate::box_drawing::box_drawing_primitives;
use aeterm_core::{
    CursorShapeSnapshot, FontConfig, Rect, RenderSnapshot, ResolvedThemePalette, SearchMatch,
};
use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniforms {
    viewport: [f32; 2],
    _pad: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct QuadInstance {
    pos: [f32; 2],
    size: [f32; 2],
    uv_min: [f32; 2],
    uv_max: [f32; 2],
    color: [f32; 4],
    mode: u32,
}

pub struct PaneRenderInput<'a> {
    pub rect: Rect,
    pub snapshot: &'a RenderSnapshot,
    pub snapshot_generation: u64,
    pub focused: bool,
    pub padding_x: f32,
    pub padding_y: f32,
    pub preedit: Option<(&'a str, Option<(usize, usize)>)>,
    pub cursor_style_override: Option<CursorShapeSnapshot>,
    pub cursor_blink_visible: bool,
    pub search_matches: &'a [SearchMatch],
    pub search_version: u64,
    pub active_search_match: Option<usize>,
    pub hovered_link: Option<(i32, usize, usize)>,
    pub scrollbar_hover: bool,
    pub scrollbar_active: bool,
    pub scale_factor: f32,
}

#[derive(Clone, PartialEq, Eq)]
struct LastPreparedKey {
    viewport_size: [u32; 2],
    palette: ResolvedThemePalette,
    opacity_bits: u32,
    atlas_epoch: u64,
    rect_bits: [u32; 4],
    pad_bits: [u32; 2],
    scale_bits: u32,
    snapshot_generation: u64,
    focused: bool,
    cursor_style_override: Option<CursorShapeSnapshot>,
    cursor_blink_visible: bool,
    preedit_text: String,
    preedit_cursor: Option<(usize, usize)>,
    search_version: u64,
    active_search_match: Option<usize>,
    hovered_link: Option<(i32, usize, usize)>,
    scrollbar_hover: bool,
    scrollbar_active: bool,
}

impl LastPreparedKey {
    fn from_single_pane(
        viewport_size: [u32; 2],
        palette: &ResolvedThemePalette,
        opacity: f32,
        atlas_epoch: u64,
        pane: &PaneRenderInput<'_>,
    ) -> Self {
        let (preedit_text, preedit_cursor) = pane
            .preedit
            .filter(|(s, _)| !s.is_empty())
            .map(|(s, c)| (s.to_owned(), c))
            .unwrap_or_default();
        Self {
            viewport_size,
            palette: *palette,
            opacity_bits: opacity.to_bits(),
            atlas_epoch,
            rect_bits: [
                pane.rect.x.to_bits(),
                pane.rect.y.to_bits(),
                pane.rect.width.to_bits(),
                pane.rect.height.to_bits(),
            ],
            pad_bits: [pane.padding_x.to_bits(), pane.padding_y.to_bits()],
            scale_bits: pane.scale_factor.to_bits(),
            snapshot_generation: pane.snapshot_generation,
            focused: pane.focused,
            cursor_style_override: pane.cursor_style_override,
            cursor_blink_visible: pane.cursor_blink_visible,
            preedit_text,
            preedit_cursor,
            search_version: pane.search_version,
            active_search_match: pane.active_search_match,
            hovered_link: pane.hovered_link,
            scrollbar_hover: pane.scrollbar_hover,
            scrollbar_active: pane.scrollbar_active,
        }
    }

    fn matches_single_pane(
        &self,
        viewport_size: [u32; 2],
        palette: &ResolvedThemePalette,
        opacity: f32,
        atlas_epoch: u64,
        pane: &PaneRenderInput<'_>,
    ) -> bool {
        let (pre_s, pre_c) = pane
            .preedit
            .filter(|(s, _)| !s.is_empty())
            .unwrap_or(("", None));
        self.viewport_size == viewport_size
            && self.palette == *palette
            && self.opacity_bits == opacity.to_bits()
            && self.atlas_epoch == atlas_epoch
            && self.rect_bits
                == [
                    pane.rect.x.to_bits(),
                    pane.rect.y.to_bits(),
                    pane.rect.width.to_bits(),
                    pane.rect.height.to_bits(),
                ]
            && self.pad_bits == [pane.padding_x.to_bits(), pane.padding_y.to_bits()]
            && self.scale_bits == pane.scale_factor.to_bits()
            && self.snapshot_generation == pane.snapshot_generation
            && self.focused == pane.focused
            && self.cursor_style_override == pane.cursor_style_override
            && self.cursor_blink_visible == pane.cursor_blink_visible
            && self.preedit_text == pre_s
            && self.preedit_cursor == pre_c
            && self.search_version == pane.search_version
            && self.active_search_match == pane.active_search_match
            && self.hovered_link == pane.hovered_link
            && self.scrollbar_hover == pane.scrollbar_hover
            && self.scrollbar_active == pane.scrollbar_active
    }
}

struct PaneBatch {
    scissor: [u32; 4],
    range: std::ops::Range<u32>,
}

pub struct TerminalRenderer {
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    uniform_buf: wgpu::Buffer,
    atlas_tex: wgpu::Texture,
    instance_buf: wgpu::Buffer,
    instance_capacity: usize,
    atlas: GlyphAtlas,
    batches: Vec<PaneBatch>,
    scratch: Vec<QuadInstance>,
    bg_scratch: Vec<QuadInstance>,
    fg_scratch: Vec<QuadInstance>,
    last_prepared: Option<LastPreparedKey>,
    prepare_cache_hits: u64,
}

impl TerminalRenderer {
    pub fn new(
        device: &wgpu::Device,
        target_format: wgpu::TextureFormat,
        font_config: FontConfig,
        scale_factor: f32,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("aeterm-term-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });

        let uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("aeterm-term-uniforms"),
            contents: bytemuck::bytes_of(&Uniforms {
                viewport: [1280.0, 720.0],
                _pad: [0.0, 0.0],
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let atlas_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("aeterm-glyph-atlas"),
            size: wgpu::Extent3d {
                width: ATLAS_SIZE,
                height: ATLAS_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let atlas_view = atlas_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let atlas_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("aeterm-atlas-sampler"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });

        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("aeterm-term-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("aeterm-term-bg"),
            layout: &bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&atlas_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&atlas_sampler),
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("aeterm-term-pl"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });

        let instance_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<QuadInstance>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 0,
                    format: wgpu::VertexFormat::Float32x2,
                },
                wgpu::VertexAttribute {
                    offset: 8,
                    shader_location: 1,
                    format: wgpu::VertexFormat::Float32x2,
                },
                wgpu::VertexAttribute {
                    offset: 16,
                    shader_location: 2,
                    format: wgpu::VertexFormat::Float32x2,
                },
                wgpu::VertexAttribute {
                    offset: 24,
                    shader_location: 3,
                    format: wgpu::VertexFormat::Float32x2,
                },
                wgpu::VertexAttribute {
                    offset: 32,
                    shader_location: 4,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 48,
                    shader_location: 5,
                    format: wgpu::VertexFormat::Uint32,
                },
            ],
        };

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("aeterm-term-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[Some(instance_layout)],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let instance_capacity = 4096;
        let instance_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("aeterm-term-instances"),
            size: (instance_capacity * std::mem::size_of::<QuadInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let atlas = GlyphAtlas::new(font_config, scale_factor);

        Self {
            pipeline,
            bind_group,
            uniform_buf,
            atlas_tex,
            instance_buf,
            instance_capacity,
            atlas,
            batches: Vec::new(),
            scratch: Vec::with_capacity(4096),
            bg_scratch: Vec::with_capacity(1024),
            fg_scratch: Vec::with_capacity(4096),
            last_prepared: None,
            prepare_cache_hits: 0,
        }
    }

    pub fn prepare_cache_hits(&self) -> u64 {
        self.prepare_cache_hits
    }

    pub fn metrics(&self) -> CellMetrics {
        self.atlas.metrics()
    }

    pub fn resolved_primary_font(&self) -> Option<&str> {
        self.atlas.resolved_primary_font()
    }

    pub fn available_mono_fonts(&self) -> Vec<String> {
        self.atlas.available_mono_fonts()
    }

    pub fn update_font(&mut self, font_config: FontConfig, scale_factor: f32) -> bool {
        let changed = self.atlas.update_font(font_config, scale_factor);
        if changed {
            self.last_prepared = None;
        }
        changed
    }

    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        viewport_size: [u32; 2],
        palette: &ResolvedThemePalette,
        opacity: f32,
        panes: &[PaneRenderInput<'_>],
    ) {
        let vw = viewport_size[0].max(1);
        let vh = viewport_size[1].max(1);
        let atlas_epoch = self.atlas.epoch();

        // Single-pane cache fast-path: if nothing affecting terminal quads changed and no
        // atlas update is pending, reuse the already-uploaded uniform and instance buffers.
        if panes.len() == 1 && !self.batches.is_empty() {
            if let Some(ref key) = self.last_prepared {
                if key.matches_single_pane([vw, vh], palette, opacity, atlas_epoch, &panes[0]) {
                    self.flush_dirty_atlas(queue);
                    self.prepare_cache_hits += 1;
                    return;
                }
            }
        }

        queue.write_buffer(
            &self.uniform_buf,
            0,
            bytemuck::bytes_of(&Uniforms {
                viewport: [vw as f32, vh as f32],
                _pad: [0.0, 0.0],
            }),
        );

        self.scratch.clear();
        self.batches.clear();

        let metrics = self.atlas.metrics();
        let default_bg = palette.background;
        let cursor_col_rgb = palette.cursor;
        let bg_alpha = opacity.clamp(0.15, 1.0);
        let fg_default_alpha = 1.0_f32;
        let sel_alpha = if palette.is_light { 0.85 } else { 0.92 };

        for pane in panes {
            let sx = (pane.rect.x.max(0.0).floor() as u32).min(vw);
            let sy = (pane.rect.y.max(0.0).floor() as u32).min(vh);
            let sw = (pane.rect.width.max(0.0).ceil() as u32).min(vw.saturating_sub(sx));
            let sh = (pane.rect.height.max(0.0).ceil() as u32).min(vh.saturating_sub(sy));
            if sw == 0 || sh == 0 {
                continue;
            }

            let start = self.scratch.len() as u32;
            let origin_x = pane.rect.x + pane.padding_x;
            let origin_y = pane.rect.y + pane.padding_y;

            // Pane background
            self.scratch.push(solid(
                pane.rect.x,
                pane.rect.y,
                pane.rect.width,
                pane.rect.height,
                rgba(default_bg, bg_alpha),
            ));

            // Single-pass cell bucketing: bg quads go to bg_scratch, glyphs/decorations to fg_scratch.
            self.bg_scratch.clear();
            self.fg_scratch.clear();
            let cols = pane.snapshot.cols;
            let rows = pane.snapshot.rows;
            let max_py = pane.rect.y + pane.rect.height;
            for r in 0..rows {
                let py = origin_y + r as f32 * metrics.height;
                if py > max_py {
                    break;
                }
                let row_slice = &pane.snapshot.cells[r * cols..(r + 1) * cols];
                for (c, &cell) in row_slice.iter().enumerate() {
                    let px = origin_x + c as f32 * metrics.width;
                    let cell_w = if cell.flags.wide {
                        metrics.width * 2.0
                    } else {
                        metrics.width
                    };

                    if cell.bg != default_bg || cell.flags.selected {
                        self.bg_scratch.push(solid(
                            px,
                            py,
                            cell_w,
                            metrics.height,
                            rgba(cell.bg, if cell.flags.selected { sel_alpha } else { 0.95 }),
                        ));
                    }

                    if cell.flags.wide_spacer {
                        continue;
                    }
                    let fg = rgba(cell.fg, fg_default_alpha);

                    if cell.ch != ' ' {
                        if let Some(prims) = box_drawing_primitives(cell.ch) {
                            for prim in prims {
                                self.fg_scratch.push(solid(
                                    px + prim.x * cell_w,
                                    py + prim.y * metrics.height,
                                    (prim.w * cell_w).max(1.0),
                                    (prim.h * metrics.height).max(1.0),
                                    fg,
                                ));
                            }
                        } else if let Some(entry) = self.atlas.get_or_rasterize(
                            cell.ch,
                            cell.flags.bold,
                            cell.flags.italic,
                            cell.flags.wide,
                        ) {
                            self.fg_scratch.push(QuadInstance {
                                pos: [px + entry.offset[0], py + entry.offset[1]],
                                size: entry.size,
                                uv_min: entry.uv_min,
                                uv_max: entry.uv_max,
                                color: fg,
                                mode: if entry.is_color { 2 } else { 1 },
                            });
                        }
                    }

                    if cell.flags.underline {
                        self.fg_scratch.push(solid(
                            px,
                            py + metrics.height - 2.0,
                            cell_w,
                            1.0,
                            fg,
                        ));
                    }
                    if cell.flags.strikeout {
                        self.fg_scratch.push(solid(
                            px,
                            py + metrics.height * 0.52,
                            cell_w,
                            1.0,
                            fg,
                        ));
                    }
                }
            }

            // Search match highlights sit above cell backgrounds and below glyphs.
            let display_offset = pane.snapshot.display_offset as i32;
            for (idx, m) in pane.search_matches.iter().enumerate() {
                let vis_row = m.line + display_offset;
                if vis_row < 0 || vis_row >= rows as i32 {
                    continue;
                }
                let py = origin_y + vis_row as f32 * metrics.height;
                let px = origin_x + m.start_col as f32 * metrics.width;
                let w = (m.end_col.saturating_sub(m.start_col) as f32) * metrics.width;
                let is_active = pane.active_search_match == Some(idx);
                let col = if is_active {
                    [0.98, 0.62, 0.16, 0.68]
                } else {
                    [0.96, 0.80, 0.25, 0.30]
                };
                self.bg_scratch
                    .push(solid(px, py, w.max(metrics.width), metrics.height, col));
            }

            self.scratch.extend_from_slice(&self.bg_scratch);
            self.scratch.extend_from_slice(&self.fg_scratch);

            // Cursor
            let active_preedit = pane
                .focused
                .then_some(pane.preedit)
                .flatten()
                .filter(|(s, _)| !s.is_empty());

            let cur = pane.snapshot.cursor;
            if cur.visible && active_preedit.is_none() {
                let cx = origin_x + cur.col as f32 * metrics.width;
                let cy = origin_y + cur.line as f32 * metrics.height;
                let effective_shape = pane.cursor_style_override.unwrap_or(cur.shape);
                let cur_color = rgba(cursor_col_rgb, if pane.focused { 0.88 } else { 0.35 });
                if pane.focused && pane.cursor_blink_visible {
                    match effective_shape {
                        CursorShapeSnapshot::Block => {
                            self.scratch.push(solid(
                                cx,
                                cy,
                                metrics.width,
                                metrics.height,
                                rgba(cursor_col_rgb, 0.62),
                            ));
                        }
                        CursorShapeSnapshot::Beam => {
                            self.scratch
                                .push(solid(cx, cy, 2.0, metrics.height, cur_color));
                        }
                        CursorShapeSnapshot::Underline => {
                            self.scratch.push(solid(
                                cx,
                                cy + metrics.height - 2.0,
                                metrics.width,
                                2.0,
                                cur_color,
                            ));
                        }
                        CursorShapeSnapshot::HollowBlock => {
                            self.push_rect_outline(cx, cy, metrics.width, metrics.height, 1.0, cur_color);
                        }
                    }
                } else if !pane.focused {
                    self.push_rect_outline(cx, cy, metrics.width, metrics.height, 1.0, cur_color);
                }
            }

            // Active Chinese IME preedit overlay anchored at the cursor.
            // Kept outside `cur.visible` so TUI apps that hide the hardware cursor still show preedit.
            if let Some((preedit, cursor_range)) = active_preedit {
                if cur.line < pane.snapshot.rows && pane.snapshot.cols > 0 {
                    let layout = layout_preedit_cells(
                        preedit,
                        cursor_range,
                        cur.col.min(pane.snapshot.cols.saturating_sub(1)),
                        cur.line,
                        pane.snapshot.cols,
                        pane.snapshot.rows,
                    );
                    for cell in &layout.cells {
                        let x = origin_x + cell.col as f32 * metrics.width;
                        let y = origin_y + cell.row as f32 * metrics.height;
                        let adv = cell.width_cols as f32 * metrics.width;
                        self.scratch
                            .push(solid(x, y, adv, metrics.height, rgba(default_bg, 0.98)));
                        if cell.is_selected {
                            self.scratch.push(solid(
                                x,
                                y,
                                adv,
                                metrics.height,
                                rgba(cursor_col_rgb, 0.28),
                            ));
                        }
                        if let Some(entry) =
                            self.atlas
                                .get_or_rasterize(cell.ch, false, false, cell.width_cols >= 2)
                        {
                            self.scratch.push(QuadInstance {
                                pos: [x + entry.offset[0], y + entry.offset[1]],
                                size: entry.size,
                                uv_min: entry.uv_min,
                                uv_max: entry.uv_max,
                                color: rgba(palette.foreground, 1.0),
                                mode: if entry.is_color { 2 } else { 1 },
                            });
                        }
                        let (underline_h, underline_a) = if cell.is_selected {
                            (2.5, 1.0)
                        } else {
                            (1.5, 0.72)
                        };
                        self.scratch.push(solid(
                            x,
                            y + metrics.height - underline_h,
                            adv,
                            underline_h,
                            rgba(cursor_col_rgb, underline_a),
                        ));
                    }
                    if let Some((c_col, c_row)) = layout.caret {
                        if c_row < pane.snapshot.rows {
                            let caret_x = origin_x + c_col as f32 * metrics.width;
                            let caret_y = origin_y + c_row as f32 * metrics.height;
                            let max_x = (pane.rect.x + pane.rect.width - 2.0).max(origin_x);
                            self.scratch.push(solid(
                                caret_x.min(max_x),
                                caret_y,
                                2.0,
                                metrics.height,
                                rgba(cursor_col_rgb, 1.0),
                            ));
                        }
                    }
                }
            }

            // Hovered link underline (Ctrl+Hover on URL or local path)
            if let Some((link_line, start_col, end_col)) = pane.hovered_link {
                let vis_row = link_line + display_offset;
                if vis_row >= 0 && vis_row < rows as i32 && end_col > start_col {
                    let py = origin_y + vis_row as f32 * metrics.height;
                    let px = origin_x + start_col as f32 * metrics.width;
                    let w = (end_col - start_col) as f32 * metrics.width;
                    self.scratch.push(solid(
                        px,
                        py + metrics.height - 2.0,
                        w,
                        1.5,
                        rgba(cursor_col_rgb, 0.95),
                    ));
                }
            }

            // Sleek DPI-scaled overlay scrollbar shifted inward from the borderless resize edge.
            if pane.snapshot.history_size > 0 {
                let scale = pane.scale_factor.max(1.0);
                let margin_y = 6.0 * scale;
                let margin_right = 7.0 * scale;
                let total = (pane.snapshot.history_size + pane.snapshot.rows) as f32;
                let track_h = (pane.rect.height - 2.0 * margin_y).max(16.0 * scale);
                let thumb_h = ((pane.snapshot.rows as f32 / total) * track_h)
                    .clamp(28.0 * scale, track_h);
                let ratio = pane.snapshot.display_offset as f32
                    / pane.snapshot.history_size.max(1) as f32;
                let thumb_y = pane.rect.y + margin_y + (1.0 - ratio) * (track_h - thumb_h);
                let active_or_scrolled = pane.scrollbar_active || pane.snapshot.display_offset > 0;
                let bar_w = if pane.scrollbar_hover {
                    8.0 * scale
                } else if active_or_scrolled {
                    6.0 * scale
                } else {
                    5.0 * scale
                };
                let bar_x = pane.rect.x + pane.rect.width - bar_w - margin_right;
                if pane.scrollbar_hover {
                    let track_col = if palette.is_light {
                        [0.0, 0.0, 0.0, 0.06]
                    } else {
                        [1.0, 1.0, 1.0, 0.08]
                    };
                    self.scratch.push(solid(
                        bar_x - 2.0 * scale,
                        pane.rect.y + 4.0 * scale,
                        bar_w + 4.0 * scale,
                        (pane.rect.height - 8.0 * scale).max(16.0 * scale),
                        track_col,
                    ));
                }
                let bar_alpha = if pane.scrollbar_hover {
                    0.68
                } else if active_or_scrolled {
                    0.48
                } else {
                    0.28
                };
                let bar_col = if palette.is_light {
                    [0.0, 0.0, 0.0, bar_alpha]
                } else {
                    [1.0, 1.0, 1.0, bar_alpha]
                };
                self.scratch.push(solid(bar_x, thumb_y, bar_w, thumb_h, bar_col));
            }

            let end = self.scratch.len() as u32;
            if end > start {
                self.batches.push(PaneBatch {
                    scissor: [sx, sy, sw, sh],
                    range: start..end,
                });
            }
        }

        self.flush_dirty_atlas(queue);

        if self.scratch.len() > self.instance_capacity {
            self.instance_capacity = self.scratch.len().next_power_of_two();
            self.instance_buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("aeterm-term-instances"),
                size: (self.instance_capacity * std::mem::size_of::<QuadInstance>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if !self.scratch.is_empty() {
            queue.write_buffer(&self.instance_buf, 0, bytemuck::cast_slice(&self.scratch));
        }

        // Atlas may have cleared and bumped epoch during rasterization; record post-prepare epoch.
        let post_epoch = self.atlas.epoch();
        if panes.len() == 1 && !self.batches.is_empty() {
            self.last_prepared = Some(LastPreparedKey::from_single_pane(
                [vw, vh],
                palette,
                opacity,
                post_epoch,
                &panes[0],
            ));
        } else {
            self.last_prepared = None;
        }
    }

    fn flush_dirty_atlas(&mut self, queue: &wgpu::Queue) {
        if let Some(u) = self.atlas.take_dirty_upload() {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.atlas_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: u.x,
                        y: u.y,
                        z: 0,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                u.data,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(u.bytes_per_row),
                    rows_per_image: Some(u.height),
                },
                wgpu::Extent3d {
                    width: u.width,
                    height: u.height,
                    depth_or_array_layers: 1,
                },
            );
        }
    }

    pub fn render<'a>(&'a self, rpass: &mut wgpu::RenderPass<'a>) {
        if self.batches.is_empty() {
            return;
        }
        rpass.set_pipeline(&self.pipeline);
        rpass.set_bind_group(0, &self.bind_group, &[]);
        rpass.set_vertex_buffer(0, self.instance_buf.slice(..));
        for batch in &self.batches {
            rpass.set_scissor_rect(
                batch.scissor[0],
                batch.scissor[1],
                batch.scissor[2],
                batch.scissor[3],
            );
            rpass.draw(0..6, batch.range.clone());
        }
    }

    fn push_rect_outline(&mut self, x: f32, y: f32, w: f32, h: f32, t: f32, color: [f32; 4]) {
        self.scratch.push(solid(x, y, w, t, color));
        self.scratch.push(solid(x, y + h - t, w, t, color));
        self.scratch.push(solid(x, y, t, h, color));
        self.scratch.push(solid(x + w - t, y, t, h, color));
    }
}

fn solid(x: f32, y: f32, w: f32, h: f32, color: [f32; 4]) -> QuadInstance {
    QuadInstance {
        pos: [x, y],
        size: [w, h],
        uv_min: [0.0, 0.0],
        uv_max: [0.0, 0.0],
        color,
        mode: 0,
    }
}

/// Returns the terminal cell width (0, 1, or 2) of a Unicode scalar value.
pub fn char_display_width(ch: char) -> usize {
    if ch.is_control() {
        return 0;
    }
    let cp = ch as u32;
    if matches!(
        cp,
        0x0300..=0x036F
            | 0x1AB0..=0x1AFF
            | 0x1DC0..=0x1DFF
            | 0x200B..=0x200F
            | 0x20D0..=0x20FF
            | 0xFE00..=0xFE0F
            | 0xFE20..=0xFE2F
            | 0xFEFF
    ) {
        return 0;
    }
    if matches!(
        cp,
        0x1100..=0x115F
            | 0x2329..=0x232A
            | 0x2E80..=0x303E
            | 0x3040..=0xA4CF
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE10..=0xFE19
            | 0xFE30..=0xFE6F
            | 0xFF01..=0xFF60
            | 0xFFE0..=0xFFE6
            | 0x1F300..=0x1FAFF
            | 0x20000..=0x3FFFD
    ) {
        return 2;
    }
    1
}

/// Returns total terminal display column width for an IME preedit string.
pub fn preedit_display_cols(text: &str) -> usize {
    text.chars().map(char_display_width).sum()
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PreeditCell {
    col: usize,
    row: usize,
    width_cols: usize,
    ch: char,
    is_selected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PreeditLayout {
    cells: Vec<PreeditCell>,
    caret: Option<(usize, usize)>,
}

fn layout_preedit_cells(
    preedit: &str,
    cursor_range: Option<(usize, usize)>,
    start_col: usize,
    start_row: usize,
    cols: usize,
    rows: usize,
) -> PreeditLayout {
    if preedit.is_empty() || cols == 0 || rows == 0 || start_row >= rows {
        return PreeditLayout {
            cells: Vec::new(),
            caret: None,
        };
    }

    let sel = cursor_range.map(|(raw_start, raw_end)| {
        let s = raw_start.min(raw_end).min(preedit.len());
        let e = raw_start.max(raw_end).min(preedit.len());
        (s, e)
    });
    let caret_target = sel.and_then(|(s, e)| (s == e).then_some(s));

    let mut cells = Vec::new();
    let mut caret = None;
    let mut col = start_col.min(cols.saturating_sub(1));
    let mut row = start_row;

    for (byte_start, ch) in preedit.char_indices() {
        let byte_end = byte_start + ch.len_utf8();
        let raw_w = char_display_width(ch);
        if raw_w == 0 {
            if caret.is_none() && caret_target.is_some_and(|t| byte_start >= t) && row < rows {
                caret = Some((col.min(cols), row));
            }
            continue;
        }
        let w = raw_w.min(cols);
        if col + w > cols && col > 0 {
            col = 0;
            row += 1;
        }
        if row >= rows {
            break;
        }
        if caret.is_none() && caret_target.is_some_and(|t| byte_start >= t) {
            caret = Some((col, row));
        }
        let is_selected = sel.is_some_and(|(s, e)| s < e && byte_start < e && byte_end > s);
        cells.push(PreeditCell {
            col,
            row,
            width_cols: w,
            ch,
            is_selected,
        });
        col += w;
    }

    if caret.is_none() && caret_target.is_some() && row < rows {
        caret = Some((col.min(cols), row));
    }

    PreeditLayout { cells, caret }
}

fn rgba(rgb: [u8; 3], a: f32) -> [f32; 4] {
    [
        rgb[0] as f32 / 255.0,
        rgb[1] as f32 / 255.0,
        rgb[2] as f32 / 255.0,
        a,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_char_and_preedit_display_widths() {
        assert_eq!(char_display_width('a'), 1);
        assert_eq!(char_display_width('\n'), 0);
        assert_eq!(char_display_width('\u{200B}'), 0);
        assert_eq!(char_display_width('\u{0301}'), 0);
        assert_eq!(char_display_width('é'), 1);
        assert_eq!(char_display_width('—'), 1);
        assert_eq!(char_display_width('中'), 2);
        assert_eq!(char_display_width('，'), 2);
        assert_eq!(char_display_width('！'), 2);
        assert_eq!(char_display_width('😀'), 2);
        assert_eq!(char_display_width('\u{303F}'), 1);
        assert_eq!(preedit_display_cols("ni好，a"), 7);
    }

    #[test]
    fn layouts_preedit_caret_in_middle_and_end() {
        let mid = layout_preedit_cells("你好ab", Some(("你好".len(), "你好".len())), 2, 1, 20, 5);
        assert_eq!(mid.cells.len(), 4);
        assert_eq!((mid.cells[0].col, mid.cells[0].width_cols), (2, 2));
        assert_eq!((mid.cells[1].col, mid.cells[1].width_cols), (4, 2));
        assert_eq!((mid.cells[2].col, mid.cells[2].width_cols), (6, 1));
        assert_eq!((mid.cells[3].col, mid.cells[3].width_cols), (7, 1));
        assert_eq!(mid.caret, Some((6, 1)));
        assert!(mid.cells.iter().all(|c| !c.is_selected));

        let end = layout_preedit_cells("你好", Some((6, 6)), 16, 0, 20, 5);
        assert_eq!(end.caret, Some((20, 0)));

        let wrapped_end = layout_preedit_cells("你好", Some((6, 6)), 18, 0, 20, 5);
        assert_eq!(wrapped_end.caret, Some((2, 1)));
    }

    #[test]
    fn layouts_preedit_clause_selection_highlight() {
        let text = "中文test";
        let layout = layout_preedit_cells(text, Some((3, 6)), 0, 0, 20, 5);
        assert_eq!(layout.caret, None);
        assert!(!layout.cells[0].is_selected);
        assert!(layout.cells[1].is_selected);
        assert!(!layout.cells[2].is_selected);
    }

    #[test]
    fn layouts_preedit_wraps_wide_char_and_clamps_bottom() {
        let wrapped = layout_preedit_cells("a中b", None, 4, 0, 6, 2);
        assert_eq!(wrapped.cells[0].col, 4);
        assert_eq!(wrapped.cells[0].row, 0);
        // Wide char does not fit at col 5 of width 6, so it wraps to row 1 col 0.
        assert_eq!((wrapped.cells[1].col, wrapped.cells[1].row), (0, 1));
        assert_eq!((wrapped.cells[2].col, wrapped.cells[2].row), (2, 1));

        let clamped = layout_preedit_cells("a中b", Some((100, 100)), 4, 1, 6, 2);
        assert_eq!(clamped.cells.len(), 1);
        assert_eq!(clamped.cells[0].ch, 'a');
        assert_eq!(clamped.caret, None);
    }

    #[test]
    fn layouts_preedit_handles_out_of_bounds_or_mid_char_offsets_safely() {
        let reversed = layout_preedit_cells("你好", Some((99, 1)), 0, 0, 20, 5);
        assert_eq!(reversed.caret, None);
        assert!(reversed.cells[0].is_selected);
        assert!(reversed.cells[1].is_selected);
    }
}
