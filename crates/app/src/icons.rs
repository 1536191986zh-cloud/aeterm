use aeterm_core::ShellKind;
use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Stroke, Vec2};

// Crisp pixel-snapped vector icon primitives for Linear / Raycast / Cursor chrome.
// Eliminates all Unicode symbol tofu boxes across fonts and DPI scales.

pub fn draw_app_logo(painter: &Painter, center: Pos2, accent: Color32) {
    let badge = Rect::from_center_size(center, Vec2::splat(20.0));
    painter.rect_filled(badge, CornerRadius::same(5), Color32::from_rgb(15, 17, 27));
    painter.rect_stroke(
        badge,
        CornerRadius::same(5),
        Stroke::new(
            1.0,
            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 125),
        ),
        egui::StrokeKind::Inside,
    );

    // Compact geometric `A>` monogram matching the desktop app icon.
    let cx = center.x;
    let cy = center.y;
    let white = Color32::from_rgb(238, 242, 255);
    let cyan = Color32::from_rgb(76, 194, 255);

    // `A`
    let a_stroke = Stroke::new(1.5, white);
    let apex = Pos2::new(cx - 3.3, cy - 4.2);
    painter.line_segment([Pos2::new(cx - 6.3, cy + 4.4), apex], a_stroke);
    painter.line_segment([apex, Pos2::new(cx - 0.3, cy + 4.4)], a_stroke);
    painter.line_segment(
        [Pos2::new(cx - 4.9, cy + 1.5), Pos2::new(cx - 1.7, cy + 1.5)],
        Stroke::new(1.3, accent),
    );

    // `>`
    let gt_stroke = Stroke::new(1.45, Color32::from_rgb(112, 146, 255));
    painter.line_segment(
        [Pos2::new(cx + 1.5, cy - 3.4), Pos2::new(cx + 5.2, cy - 0.1)],
        gt_stroke,
    );
    painter.line_segment(
        [Pos2::new(cx + 5.2, cy - 0.1), Pos2::new(cx + 1.5, cy + 3.1)],
        gt_stroke,
    );

    // `_` cursor bar
    painter.line_segment(
        [Pos2::new(cx + 2.0, cy + 4.6), Pos2::new(cx + 6.0, cy + 4.6)],
        Stroke::new(1.4, cyan),
    );
}

pub fn draw_shell_icon(painter: &Painter, center: Pos2, kind: ShellKind, color: Color32) {
    let s = Stroke::new(1.2, color);
    match kind {
        ShellKind::Pwsh | ShellKind::WindowsPowerShell => {
            let r = Rect::from_center_size(center, Vec2::new(12.5, 10.0));
            painter.rect_stroke(r, 2.0, s, egui::StrokeKind::Middle);
            painter.line_segment(
                [
                    Pos2::new(center.x - 3.2, center.y - 2.0),
                    Pos2::new(center.x - 0.8, center.y),
                ],
                s,
            );
            painter.line_segment(
                [
                    Pos2::new(center.x - 0.8, center.y),
                    Pos2::new(center.x - 3.2, center.y + 2.0),
                ],
                s,
            );
            painter.line_segment(
                [
                    Pos2::new(center.x + 0.6, center.y + 2.0),
                    Pos2::new(center.x + 3.4, center.y + 2.0),
                ],
                s,
            );
        }
        ShellKind::Cmd => {
            let r = Rect::from_center_size(center, Vec2::new(12.5, 10.0));
            painter.rect_stroke(r, 1.5, s, egui::StrokeKind::Middle);
            painter.line_segment(
                [Pos2::new(r.min.x, r.min.y + 2.8), Pos2::new(r.max.x, r.min.y + 2.8)],
                Stroke::new(1.0, color.linear_multiply(0.7)),
            );
            painter.line_segment(
                [
                    Pos2::new(center.x - 3.0, center.y + 2.0),
                    Pos2::new(center.x + 1.0, center.y + 2.0),
                ],
                s,
            );
        }
        ShellKind::GitBash => {
            // Simple git branch fork (3 nodes + curved/diagonal stem)
            let p_top = Pos2::new(center.x - 2.6, center.y - 3.2);
            let p_bot = Pos2::new(center.x - 2.6, center.y + 3.2);
            let p_br = Pos2::new(center.x + 2.8, center.y - 1.6);
            painter.line_segment([p_top, p_bot], s);
            painter.line_segment([Pos2::new(center.x - 2.6, center.y + 1.2), p_br], s);
            painter.circle_filled(p_top, 1.6, color);
            painter.circle_filled(p_bot, 1.6, color);
            painter.circle_filled(p_br, 1.6, color);
        }
        ShellKind::Wsl => {
            // Double chevron terminal `>>`
            for dx in [-2.6_f32, 1.8_f32] {
                painter.line_segment(
                    [
                        Pos2::new(center.x + dx - 1.8, center.y - 2.8),
                        Pos2::new(center.x + dx + 1.0, center.y),
                    ],
                    s,
                );
                painter.line_segment(
                    [
                        Pos2::new(center.x + dx + 1.0, center.y),
                        Pos2::new(center.x + dx - 1.8, center.y + 2.8),
                    ],
                    s,
                );
            }
        }
        ShellKind::Custom => {
            painter.circle_stroke(center, 4.8, s);
            painter.circle_filled(center, 1.6, color);
        }
    }
}

pub fn draw_folder(painter: &Painter, center: Pos2, color: Color32) {
    let s = Stroke::new(1.15, color);
    let l = center.x - 5.5;
    let r = center.x + 5.5;
    let t = center.y - 3.5;
    let b = center.y + 4.0;
    let pts = [
        Pos2::new(l, b),
        Pos2::new(l, t - 0.8),
        Pos2::new(l + 4.0, t - 0.8),
        Pos2::new(l + 5.4, t + 0.8),
        Pos2::new(r, t + 0.8),
        Pos2::new(r, b),
    ];
    for i in 0..pts.len() {
        painter.line_segment([pts[i], pts[(i + 1) % pts.len()]], s);
    }
}

pub fn draw_appearance(painter: &Painter, center: Pos2, color: Color32) {
    let s = Stroke::new(1.15, color);
    painter.circle_stroke(center, 5.2, s);
    painter.circle_filled(Pos2::new(center.x - 1.8, center.y - 1.6), 1.0, color);
    painter.circle_filled(Pos2::new(center.x + 1.8, center.y - 1.4), 1.0, color);
    painter.circle_filled(Pos2::new(center.x - 1.6, center.y + 1.8), 1.0, color);
}

pub fn draw_typography(painter: &Painter, center: Pos2, color: Color32) {
    let s = Stroke::new(1.25, color);
    let apex = Pos2::new(center.x, center.y - 4.8);
    let bl = Pos2::new(center.x - 4.2, center.y + 4.6);
    let br = Pos2::new(center.x + 4.2, center.y + 4.6);
    painter.line_segment([apex, bl], s);
    painter.line_segment([apex, br], s);
    painter.line_segment(
        [
            Pos2::new(center.x - 2.3, center.y + 1.0),
            Pos2::new(center.x + 2.3, center.y + 1.0),
        ],
        s,
    );
}

pub fn draw_sliders(painter: &Painter, center: Pos2, color: Color32) {
    let s = Stroke::new(1.15, color);
    let y1 = center.y - 2.6;
    let y2 = center.y + 2.6;
    painter.line_segment([Pos2::new(center.x - 5.2, y1), Pos2::new(center.x + 5.2, y1)], s);
    painter.line_segment([Pos2::new(center.x - 5.2, y2), Pos2::new(center.x + 5.2, y2)], s);
    painter.circle_filled(Pos2::new(center.x - 1.8, y1), 2.0, color);
    painter.circle_filled(Pos2::new(center.x + 2.0, y2), 2.0, color);
}

pub fn draw_check(painter: &Painter, center: Pos2, color: Color32) {
    let s = Stroke::new(1.6, color);
    let p1 = Pos2::new(center.x - 3.6, center.y + 0.2);
    let p2 = Pos2::new(center.x - 1.0, center.y + 2.8);
    let p3 = Pos2::new(center.x + 3.8, center.y - 2.6);
    painter.line_segment([p1, p2], s);
    painter.line_segment([p2, p3], s);
}

pub fn draw_arrow_down(painter: &Painter, center: Pos2, color: Color32) {
    let s = Stroke::new(1.25, color);
    painter.line_segment(
        [Pos2::new(center.x, center.y - 4.0), Pos2::new(center.x, center.y + 3.5)],
        s,
    );
    painter.line_segment(
        [Pos2::new(center.x - 3.2, center.y + 0.6), Pos2::new(center.x, center.y + 3.8)],
        s,
    );
    painter.line_segment(
        [Pos2::new(center.x + 3.2, center.y + 0.6), Pos2::new(center.x, center.y + 3.8)],
        s,
    );
}

pub fn draw_minimize(painter: &Painter, center: Pos2, color: Color32) {
    let y = center.y.round() + 0.5;
    painter.line_segment(
        [Pos2::new(center.x - 4.5, y), Pos2::new(center.x + 4.5, y)],
        Stroke::new(1.0, color),
    );
}

pub fn draw_maximize(painter: &Painter, center: Pos2, color: Color32) {
    let r = Rect::from_center_size(Pos2::new(center.x.round(), center.y.round()), egui::vec2(8.5, 8.5));
    painter.rect_stroke(r, 1.5, Stroke::new(1.0, color), egui::StrokeKind::Middle);
}

pub fn draw_restore(painter: &Painter, center: Pos2, color: Color32) {
    let s = Stroke::new(1.0, color);
    let front = Rect::from_center_size(
        Pos2::new(center.x.round() - 1.0, center.y.round() + 1.0),
        egui::vec2(7.0, 7.0),
    );
    painter.rect_stroke(front, 1.0, s, egui::StrokeKind::Middle);
    let bx = front.max.x + 2.0;
    let by = front.min.y - 2.0;
    painter.line_segment([Pos2::new(front.min.x + 2.0, by), Pos2::new(bx, by)], s);
    painter.line_segment([Pos2::new(bx, by), Pos2::new(bx, front.max.y - 2.0)], s);
    painter.line_segment(
        [Pos2::new(front.min.x + 2.0, by), Pos2::new(front.min.x + 2.0, front.min.y)],
        s,
    );
    painter.line_segment(
        [Pos2::new(front.max.x, front.max.y - 2.0), Pos2::new(bx, front.max.y - 2.0)],
        s,
    );
}

pub fn draw_close(painter: &Painter, center: Pos2, color: Color32, half: f32) {
    let s = Stroke::new(1.2, color);
    painter.line_segment(
        [
            Pos2::new(center.x - half, center.y - half),
            Pos2::new(center.x + half, center.y + half),
        ],
        s,
    );
    painter.line_segment(
        [
            Pos2::new(center.x + half, center.y - half),
            Pos2::new(center.x - half, center.y + half),
        ],
        s,
    );
}

pub fn draw_plus(painter: &Painter, center: Pos2, color: Color32, half: f32) {
    let s = Stroke::new(1.25, color);
    let cx = center.x.round();
    let cy = center.y.round();
    painter.line_segment([Pos2::new(cx - half, cy), Pos2::new(cx + half, cy)], s);
    painter.line_segment([Pos2::new(cx, cy - half), Pos2::new(cx, cy + half)], s);
}

pub fn draw_chevron_down(painter: &Painter, center: Pos2, color: Color32) {
    let s = Stroke::new(1.2, color);
    let l = Pos2::new(center.x - 3.3, center.y - 1.4);
    let m = Pos2::new(center.x, center.y + 1.8);
    let r = Pos2::new(center.x + 3.3, center.y - 1.4);
    painter.line_segment([l, m], s);
    painter.line_segment([m, r], s);
}

pub fn draw_chevron_up(painter: &Painter, center: Pos2, color: Color32) {
    let s = Stroke::new(1.2, color);
    let l = Pos2::new(center.x - 3.3, center.y + 1.6);
    let m = Pos2::new(center.x, center.y - 1.6);
    let r = Pos2::new(center.x + 3.3, center.y + 1.6);
    painter.line_segment([l, m], s);
    painter.line_segment([m, r], s);
}

pub fn draw_chevron_right(painter: &Painter, center: Pos2, color: Color32) {
    let s = Stroke::new(1.2, color);
    let t = Pos2::new(center.x - 1.4, center.y - 3.3);
    let m = Pos2::new(center.x + 1.8, center.y);
    let b = Pos2::new(center.x - 1.4, center.y + 3.3);
    painter.line_segment([t, m], s);
    painter.line_segment([m, b], s);
}

pub fn draw_folder_plus(painter: &Painter, center: Pos2, color: Color32) {
    let s = Stroke::new(1.15, color);
    let l = center.x - 5.5;
    let r = center.x + 5.5;
    let t = center.y - 3.5;
    let b = center.y + 4.0;
    let pts = [
        Pos2::new(l, b),
        Pos2::new(l, t - 0.8),
        Pos2::new(l + 4.0, t - 0.8),
        Pos2::new(l + 5.4, t + 0.8),
        Pos2::new(r, t + 0.8),
        Pos2::new(r, b),
    ];
    for i in 0..pts.len() {
        painter.line_segment([pts[i], pts[(i + 1) % pts.len()]], s);
    }
    let pc = Pos2::new(center.x + 0.2, center.y + 0.9);
    painter.line_segment([Pos2::new(pc.x - 2.0, pc.y), Pos2::new(pc.x + 2.0, pc.y)], s);
    painter.line_segment([Pos2::new(pc.x, pc.y - 2.0), Pos2::new(pc.x, pc.y + 2.0)], s);
}

pub fn draw_sidebar_toggle(painter: &Painter, center: Pos2, color: Color32, open: bool) {
    let s = Stroke::new(1.15, color);
    let r = Rect::from_center_size(center, egui::vec2(13.0, 10.5));
    painter.rect_stroke(r, 2.0, s, egui::StrokeKind::Middle);
    let div_x = r.min.x + 4.5;
    painter.line_segment([Pos2::new(div_x, r.min.y), Pos2::new(div_x, r.max.y)], s);
    if open {
        let fill_rect = Rect::from_min_max(
            Pos2::new(r.min.x + 1.0, r.min.y + 1.0),
            Pos2::new(div_x - 0.5, r.max.y - 1.0),
        );
        painter.rect_filled(fill_rect, 1.0, color.linear_multiply(0.55));
    }
}

pub fn draw_search(painter: &Painter, center: Pos2, color: Color32) {
    let s = Stroke::new(1.2, color);
    let c = Pos2::new(center.x - 1.1, center.y - 1.1);
    painter.circle_stroke(c, 3.8, s);
    painter.line_segment(
        [Pos2::new(c.x + 2.7, c.y + 2.7), Pos2::new(center.x + 4.9, center.y + 4.9)],
        s,
    );
}

pub fn draw_settings(painter: &Painter, center: Pos2, color: Color32) {
    let s = Stroke::new(1.15, color);
    painter.circle_stroke(center, 2.3, s);
    for i in 0..8 {
        let angle = (i as f32) * std::f32::consts::FRAC_PI_4;
        let dir = egui::vec2(angle.cos(), angle.sin());
        painter.line_segment([center + dir * 3.8, center + dir * 5.7], s);
    }
}

pub fn draw_palette(painter: &Painter, center: Pos2, color: Color32) {
    let s = Stroke::new(1.2, color);
    painter.line_segment(
        [
            Pos2::new(center.x - 4.2, center.y - 3.2),
            Pos2::new(center.x - 1.0, center.y),
        ],
        s,
    );
    painter.line_segment(
        [
            Pos2::new(center.x - 1.0, center.y),
            Pos2::new(center.x - 4.2, center.y + 3.2),
        ],
        s,
    );
    painter.line_segment(
        [
            Pos2::new(center.x + 0.4, center.y + 3.2),
            Pos2::new(center.x + 4.6, center.y + 3.2),
        ],
        s,
    );
}

pub fn draw_play(painter: &Painter, center: Pos2, color: Color32, size: f32) {
    let pts = vec![
        Pos2::new(center.x - size * 0.42, center.y - size * 0.55),
        Pos2::new(center.x + size * 0.58, center.y),
        Pos2::new(center.x - size * 0.42, center.y + size * 0.55),
    ];
    painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
}

pub fn draw_power_off(painter: &Painter, center: Pos2, color: Color32) {
    let s = Stroke::new(1.2, color);
    painter.circle_stroke(center, 4.4, s);
    painter.line_segment(
        [
            Pos2::new(center.x, center.y - 5.4),
            Pos2::new(center.x, center.y - 0.6),
        ],
        s,
    );
}
