use egui::{Color32, Painter, Pos2, Rect, Stroke};

// Crisp pixel-snapped vector icon primitives for Windows 11 Fluent chrome.
// Eliminates all Unicode symbol tofu boxes across fonts and DPI scales.

pub fn draw_minimize(painter: &Painter, center: Pos2, color: Color32) {
    let y = center.y.round() + 0.5;
    painter.line_segment(
        [Pos2::new(center.x - 5.0, y), Pos2::new(center.x + 5.0, y)],
        Stroke::new(1.0, color),
    );
}

pub fn draw_maximize(painter: &Painter, center: Pos2, color: Color32) {
    let r = Rect::from_center_size(Pos2::new(center.x.round(), center.y.round()), egui::vec2(9.0, 9.0));
    painter.rect_stroke(r, 1.0, Stroke::new(1.0, color), egui::StrokeKind::Middle);
}

pub fn draw_restore(painter: &Painter, center: Pos2, color: Color32) {
    let s = Stroke::new(1.0, color);
    let front = Rect::from_center_size(
        Pos2::new(center.x.round() - 1.0, center.y.round() + 1.0),
        egui::vec2(7.5, 7.5),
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
    let s = Stroke::new(1.15, color);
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
    let s = Stroke::new(1.25, color);
    let l = Pos2::new(center.x - 3.6, center.y - 1.6);
    let m = Pos2::new(center.x, center.y + 2.0);
    let r = Pos2::new(center.x + 3.6, center.y - 1.6);
    painter.line_segment([l, m], s);
    painter.line_segment([m, r], s);
}

pub fn draw_chevron_up(painter: &Painter, center: Pos2, color: Color32) {
    let s = Stroke::new(1.25, color);
    let l = Pos2::new(center.x - 3.6, center.y + 1.8);
    let m = Pos2::new(center.x, center.y - 1.8);
    let r = Pos2::new(center.x + 3.6, center.y + 1.8);
    painter.line_segment([l, m], s);
    painter.line_segment([m, r], s);
}

pub fn draw_sidebar_toggle(painter: &Painter, center: Pos2, color: Color32, open: bool) {
    let s = Stroke::new(1.2, color);
    let r = Rect::from_center_size(center, egui::vec2(13.0, 11.0));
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
    let c = Pos2::new(center.x - 1.2, center.y - 1.2);
    painter.circle_stroke(c, 4.0, s);
    painter.line_segment(
        [Pos2::new(c.x + 2.9, c.y + 2.9), Pos2::new(center.x + 5.2, center.y + 5.2)],
        s,
    );
}

pub fn draw_split_h(painter: &Painter, center: Pos2, color: Color32) {
    let s = Stroke::new(1.15, color);
    let r = Rect::from_center_size(center, egui::vec2(13.0, 10.5));
    painter.rect_stroke(r, 2.0, s, egui::StrokeKind::Middle);
    let mx = center.x.round();
    painter.line_segment([Pos2::new(mx, r.min.y), Pos2::new(mx, r.max.y)], s);
}

pub fn draw_split_v(painter: &Painter, center: Pos2, color: Color32) {
    let s = Stroke::new(1.15, color);
    let r = Rect::from_center_size(center, egui::vec2(13.0, 10.5));
    painter.rect_stroke(r, 2.0, s, egui::StrokeKind::Middle);
    let my = center.y.round();
    painter.line_segment([Pos2::new(r.min.x, my), Pos2::new(r.max.x, my)], s);
}

pub fn draw_settings(painter: &Painter, center: Pos2, color: Color32) {
    let s = Stroke::new(1.2, color);
    painter.circle_stroke(center, 2.5, s);
    for i in 0..8 {
        let angle = (i as f32) * std::f32::consts::FRAC_PI_4;
        let dir = egui::vec2(angle.cos(), angle.sin());
        painter.line_segment([center + dir * 4.0, center + dir * 6.0], s);
    }
}

pub fn draw_palette(painter: &Painter, center: Pos2, color: Color32) {
    let s = Stroke::new(1.2, color);
    painter.line_segment(
        [
            Pos2::new(center.x - 4.5, center.y - 3.5),
            Pos2::new(center.x - 1.0, center.y),
        ],
        s,
    );
    painter.line_segment(
        [
            Pos2::new(center.x - 1.0, center.y),
            Pos2::new(center.x - 4.5, center.y + 3.5),
        ],
        s,
    );
    painter.line_segment(
        [
            Pos2::new(center.x + 0.5, center.y + 3.5),
            Pos2::new(center.x + 5.0, center.y + 3.5),
        ],
        s,
    );
}
