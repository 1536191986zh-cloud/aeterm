use crate::atlas::{CellMetrics, GlyphAtlas, ATLAS_SIZE};
use crate::box_drawing::box_drawing_primitives;
use aeterm_core::{
    CursorShapeSnapshot, FontConfig, Rect, RenderSnapshot, SearchMatch, ThemeConfig,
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
    pub focused: bool,
    pub padding_x: f32,
    pub padding_y: f32,
    pub preedit: Option<(&'a str, Option<(usize, usize)>)>,
    pub cursor_style_override: Option<CursorShapeSnapshot>,
    pub cursor_blink_visible: bool,
    pub search_matches: &'a [SearchMatch],
    pub active_search_match: Option<usize>,
    pub hovered_link: Option<(i32, usize, usize)>,
    pub scrollbar_hover: bool,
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
        }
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
        self.atlas.update_font(font_config, scale_factor)
    }

    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        viewport_size: [u32; 2],
        theme: &ThemeConfig,
        opacity: f32,
        panes: &[PaneRenderInput<'_>],
    ) {
        let vw = viewport_size[0].max(1);
        let vh = viewport_size[1].max(1);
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
        let default_bg = theme.background_rgb();
        let cursor_col_rgb = theme.cursor_rgb();
        let bg_alpha = opacity.clamp(0.15, 1.0);
        let fg_default_alpha = 1.0_f32;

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

            // Cell backgrounds first
            let cols = pane.snapshot.cols;
            let rows = pane.snapshot.rows;
            let sel_alpha = if theme.is_light() { 0.85 } else { 0.92 };
            for r in 0..rows {
                let py = origin_y + r as f32 * metrics.height;
                if py > pane.rect.y + pane.rect.height {
                    break;
                }
                for c in 0..cols {
                    let cell = pane.snapshot.cells[r * cols + c];
                    if cell.bg != default_bg || cell.flags.selected {
                        let px = origin_x + c as f32 * metrics.width;
                        let cw = if cell.flags.wide {
                            metrics.width * 2.0
                        } else {
                            metrics.width
                        };
                        self.scratch.push(solid(
                            px,
                            py,
                            cw,
                            metrics.height,
                            rgba(cell.bg, if cell.flags.selected { sel_alpha } else { 0.95 }),
                        ));
                    }
                }
            }

            // Search match highlights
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
                self.scratch.push(solid(px, py, w.max(metrics.width), metrics.height, col));
            }

            // Glyphs, geometric box-drawing, underlines & strikeouts
            for r in 0..rows {
                let py = origin_y + r as f32 * metrics.height;
                if py > pane.rect.y + pane.rect.height {
                    break;
                }
                for c in 0..cols {
                    let cell = pane.snapshot.cells[r * cols + c];
                    if cell.flags.wide_spacer {
                        continue;
                    }
                    let px = origin_x + c as f32 * metrics.width;
                    let cell_w = if cell.flags.wide {
                        metrics.width * 2.0
                    } else {
                        metrics.width
                    };
                    let fg = rgba(cell.fg, fg_default_alpha);

                    if cell.ch != ' ' {
                        if let Some(prims) = box_drawing_primitives(cell.ch) {
                            for prim in prims {
                                self.scratch.push(solid(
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
                            self.scratch.push(QuadInstance {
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
                        self.scratch.push(solid(
                            px,
                            py + metrics.height - 2.0,
                            cell_w,
                            1.0,
                            fg,
                        ));
                    }
                    if cell.flags.strikeout {
                        self.scratch.push(solid(
                            px,
                            py + metrics.height * 0.52,
                            cell_w,
                            1.0,
                            fg,
                        ));
                    }
                }
            }

            // Cursor
            let cur = pane.snapshot.cursor;
            if cur.visible {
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

                // Active Chinese IME preedit overlay anchored at the cursor.
                if let Some((preedit, _)) = pane.preedit {
                    if !preedit.is_empty() && pane.focused {
                        let mut x = cx;
                        for ch in preedit.chars() {
                            let is_wide = ch as u32 > 0x7F;
                            let adv = if is_wide {
                                metrics.width * 2.0
                            } else {
                                metrics.width
                            };
                            self.scratch.push(solid(
                                x,
                                cy,
                                adv,
                                metrics.height,
                                rgba(default_bg, 0.96),
                            ));
                            if let Some(entry) = self.atlas.get_or_rasterize(ch, false, false, is_wide) {
                                self.scratch.push(QuadInstance {
                                    pos: [x + entry.offset[0], cy + entry.offset[1]],
                                    size: entry.size,
                                    uv_min: entry.uv_min,
                                    uv_max: entry.uv_max,
                                    color: rgba(theme.foreground_rgb(), 1.0),
                                    mode: if entry.is_color { 2 } else { 1 },
                                });
                            }
                            self.scratch.push(solid(
                                x,
                                cy + metrics.height - 2.0,
                                adv,
                                1.5,
                                rgba(cursor_col_rgb, 1.0),
                            ));
                            x += adv;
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

            // Sleek overlay scrollbar when scrollback history exists.
            if pane.snapshot.history_size > 0 {
                let total = (pane.snapshot.history_size + pane.snapshot.rows) as f32;
                let track_h = (pane.rect.height - 12.0).max(16.0);
                let thumb_h = ((pane.snapshot.rows as f32 / total) * track_h)
                    .clamp(28.0, track_h);
                let ratio = pane.snapshot.display_offset as f32
                    / pane.snapshot.history_size.max(1) as f32;
                let thumb_y = pane.rect.y + 6.0 + (1.0 - ratio) * (track_h - thumb_h);
                let bar_w = if pane.scrollbar_hover {
                    7.0
                } else if pane.snapshot.display_offset > 0 {
                    5.0
                } else {
                    4.0
                };
                let bar_x = pane.rect.x + pane.rect.width - bar_w - 4.0;
                if pane.scrollbar_hover {
                    let track_col = if theme.is_light() {
                        [0.0, 0.0, 0.0, 0.06]
                    } else {
                        [1.0, 1.0, 1.0, 0.08]
                    };
                    self.scratch.push(solid(
                        bar_x - 2.0,
                        pane.rect.y + 4.0,
                        bar_w + 4.0,
                        (pane.rect.height - 8.0).max(16.0),
                        track_col,
                    ));
                }
                let bar_alpha = if pane.scrollbar_hover {
                    0.62
                } else if pane.snapshot.display_offset > 0 {
                    0.42
                } else {
                    0.18
                };
                let bar_col = if theme.is_light() {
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

        if let Some(pixels) = self.atlas.take_dirty_pixels() {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.atlas_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                pixels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(ATLAS_SIZE * 4),
                    rows_per_image: Some(ATLAS_SIZE),
                },
                wgpu::Extent3d {
                    width: ATLAS_SIZE,
                    height: ATLAS_SIZE,
                    depth_or_array_layers: 1,
                },
            );
        }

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

fn rgba(rgb: [u8; 3], a: f32) -> [f32; 4] {
    [
        rgb[0] as f32 / 255.0,
        rgb[1] as f32 / 255.0,
        rgb[2] as f32 / 255.0,
        a,
    ]
}
