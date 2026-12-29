/// Normalized rectangle within a single terminal cell (`0.0..=1.0`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoxPrimitive {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl BoxPrimitive {
    const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
}

/// Returns crisp geometric primitives for Unicode Box Drawing (`U+2500..=U+257F`)
/// and Block Elements (`U+2580..=U+259F`) so TUI borders never show gaps or misalignment.
pub fn box_drawing_primitives(ch: char) -> Option<Vec<BoxPrimitive>> {
    let code = ch as u32;
    if !(0x2500..=0x259F).contains(&code) {
        return None;
    }

    // Light / heavy / double line stroke thicknesses in normalized cell space.
    let lw = 0.12_f32; // vertical light width
    let lh = 0.065_f32; // horizontal light height
    let hw = 0.24_f32;
    let hh = 0.13_f32;

    let cx = 0.5 - lw * 0.5;
    let cy = 0.5 - lh * 0.5;
    let hcx = 0.5 - hw * 0.5;
    let hcy = 0.5 - hh * 0.5;
    let dx_gap = 0.11_f32;
    let dy_gap = 0.065_f32;

    let p = |x, y, w, h| BoxPrimitive::new(x, y, w, h);

    // Block elements U+2580..=U+259F
    if (0x2580..=0x259F).contains(&code) {
        let out = match ch {
            '\u{2580}' => vec![p(0.0, 0.0, 1.0, 0.5)],       // ▀
            '\u{2581}' => vec![p(0.0, 0.875, 1.0, 0.125)],   // ▁
            '\u{2582}' => vec![p(0.0, 0.75, 1.0, 0.25)],     // ▂
            '\u{2583}' => vec![p(0.0, 0.625, 1.0, 0.375)],   // ▃
            '\u{2584}' => vec![p(0.0, 0.5, 1.0, 0.5)],       // ▄
            '\u{2585}' => vec![p(0.0, 0.375, 1.0, 0.625)],   // ▅
            '\u{2586}' => vec![p(0.0, 0.25, 1.0, 0.75)],     // ▆
            '\u{2587}' => vec![p(0.0, 0.125, 1.0, 0.875)],   // ▇
            '\u{2588}' => vec![p(0.0, 0.0, 1.0, 1.0)],       // █
            '\u{2589}' => vec![p(0.0, 0.0, 0.875, 1.0)],     // ▉
            '\u{258A}' => vec![p(0.0, 0.0, 0.75, 1.0)],      // ▊
            '\u{258B}' => vec![p(0.0, 0.0, 0.625, 1.0)],     // ▋
            '\u{258C}' => vec![p(0.0, 0.0, 0.5, 1.0)],       // ▌
            '\u{258D}' => vec![p(0.0, 0.0, 0.375, 1.0)],     // ▍
            '\u{258E}' => vec![p(0.0, 0.0, 0.25, 1.0)],      // ▎
            '\u{258F}' => vec![p(0.0, 0.0, 0.125, 1.0)],     // ▏
            '\u{2590}' => vec![p(0.5, 0.0, 0.5, 1.0)],       // ▐
            '\u{2594}' => vec![p(0.0, 0.0, 1.0, 0.125)],     // ▔
            '\u{2595}' => vec![p(0.875, 0.0, 0.125, 1.0)],   // ▕
            '\u{2596}' => vec![p(0.0, 0.5, 0.5, 0.5)],       // ▖
            '\u{2597}' => vec![p(0.5, 0.5, 0.5, 0.5)],       // ▗
            '\u{2598}' => vec![p(0.0, 0.0, 0.5, 0.5)],       // ▘
            '\u{2599}' => vec![p(0.0, 0.0, 0.5, 1.0), p(0.5, 0.5, 0.5, 0.5)],
            '\u{259A}' => vec![p(0.0, 0.0, 0.5, 0.5), p(0.5, 0.5, 0.5, 0.5)],
            '\u{259B}' => vec![p(0.0, 0.0, 1.0, 0.5), p(0.0, 0.5, 0.5, 0.5)],
            '\u{259C}' => vec![p(0.0, 0.0, 1.0, 0.5), p(0.5, 0.5, 0.5, 0.5)],
            '\u{259D}' => vec![p(0.5, 0.0, 0.5, 0.5)],       // ▝
            '\u{259E}' => vec![p(0.5, 0.0, 0.5, 0.5), p(0.0, 0.5, 0.5, 0.5)],
            '\u{259F}' => vec![p(0.5, 0.0, 0.5, 1.0), p(0.0, 0.5, 0.5, 0.5)],
            _ => return None, // leave shade glyphs (░▒▓) to font or fallback
        };
        return Some(out);
    }

    // Core box-drawing lines, corners, rounded corners, tees, crosses.
    let out = match ch {
        // Horizontal / vertical
        '\u{2500}' | '\u{2504}' | '\u{2508}' | '\u{254C}' => vec![p(0.0, cy, 1.0, lh)],
        '\u{2501}' | '\u{2505}' | '\u{2509}' | '\u{254D}' => vec![p(0.0, hcy, 1.0, hh)],
        '\u{2502}' | '\u{2506}' | '\u{250A}' | '\u{254E}' => vec![p(cx, 0.0, lw, 1.0)],
        '\u{2503}' | '\u{2507}' | '\u{250B}' | '\u{254F}' => vec![p(hcx, 0.0, hw, 1.0)],
        // Corners (light + rounded)
        '\u{250C}' | '\u{256D}' => vec![p(cx, cy, 1.0 - cx, lh), p(cx, cy, lw, 1.0 - cy)],
        '\u{2510}' | '\u{256E}' => vec![p(0.0, cy, cx + lw, lh), p(cx, cy, lw, 1.0 - cy)],
        '\u{2514}' | '\u{2570}' => vec![p(cx, cy, 1.0 - cx, lh), p(cx, 0.0, lw, cy + lh)],
        '\u{2518}' | '\u{256F}' => vec![p(0.0, cy, cx + lw, lh), p(cx, 0.0, lw, cy + lh)],
        // Heavy corners
        '\u{250F}' => vec![p(hcx, hcy, 1.0 - hcx, hh), p(hcx, hcy, hw, 1.0 - hcy)],
        '\u{2513}' => vec![p(0.0, hcy, hcx + hw, hh), p(hcx, hcy, hw, 1.0 - hcy)],
        '\u{2517}' => vec![p(hcx, hcy, 1.0 - hcx, hh), p(hcx, 0.0, hw, hcy + hh)],
        '\u{251B}' => vec![p(0.0, hcy, hcx + hw, hh), p(hcx, 0.0, hw, hcy + hh)],
        // Tees (light)
        '\u{251C}' => vec![p(cx, 0.0, lw, 1.0), p(cx, cy, 1.0 - cx, lh)],
        '\u{2524}' => vec![p(cx, 0.0, lw, 1.0), p(0.0, cy, cx + lw, lh)],
        '\u{252C}' => vec![p(0.0, cy, 1.0, lh), p(cx, cy, lw, 1.0 - cy)],
        '\u{2534}' => vec![p(0.0, cy, 1.0, lh), p(cx, 0.0, lw, cy + lh)],
        // Cross (light & heavy)
        '\u{253C}' => vec![p(0.0, cy, 1.0, lh), p(cx, 0.0, lw, 1.0)],
        '\u{254B}' => vec![p(0.0, hcy, 1.0, hh), p(hcx, 0.0, hw, 1.0)],
        // Double lines
        '\u{2550}' => vec![
            p(0.0, 0.5 - dy_gap - lh, 1.0, lh),
            p(0.0, 0.5 + dy_gap, 1.0, lh),
        ],
        '\u{2551}' => vec![
            p(0.5 - dx_gap - lw, 0.0, lw, 1.0),
            p(0.5 + dx_gap, 0.0, lw, 1.0),
        ],
        // Double corners
        '\u{2554}' => vec![
            p(0.5 - dx_gap - lw, 0.5 - dy_gap - lh, 1.0 - (0.5 - dx_gap - lw), lh),
            p(0.5 + dx_gap, 0.5 + dy_gap, 1.0 - (0.5 + dx_gap), lh),
            p(0.5 - dx_gap - lw, 0.5 - dy_gap - lh, lw, 1.0 - (0.5 - dy_gap - lh)),
            p(0.5 + dx_gap, 0.5 + dy_gap, lw, 1.0 - (0.5 + dy_gap)),
        ],
        '\u{2557}' => vec![
            p(0.0, 0.5 - dy_gap - lh, 0.5 + dx_gap + lw, lh),
            p(0.0, 0.5 + dy_gap, 0.5 - dx_gap, lh),
            p(0.5 + dx_gap, 0.5 - dy_gap - lh, lw, 1.0 - (0.5 - dy_gap - lh)),
            p(0.5 - dx_gap - lw, 0.5 + dy_gap, lw, 1.0 - (0.5 + dy_gap)),
        ],
        '\u{255A}' => vec![
            p(0.5 - dx_gap - lw, 0.5 + dy_gap, 1.0 - (0.5 - dx_gap - lw), lh),
            p(0.5 + dx_gap, 0.5 - dy_gap - lh, 1.0 - (0.5 + dx_gap), lh),
            p(0.5 - dx_gap - lw, 0.0, lw, 0.5 + dy_gap + lh),
            p(0.5 + dx_gap, 0.0, lw, 0.5 - dy_gap),
        ],
        '\u{255D}' => vec![
            p(0.0, 0.5 + dy_gap, 0.5 + dx_gap + lw, lh),
            p(0.0, 0.5 - dy_gap - lh, 0.5 - dx_gap, lh),
            p(0.5 + dx_gap, 0.0, lw, 0.5 + dy_gap + lh),
            p(0.5 - dx_gap - lw, 0.0, lw, 0.5 - dy_gap),
        ],
        // Half-lines
        '\u{2574}' => vec![p(0.0, cy, 0.5, lh)],
        '\u{2575}' => vec![p(cx, 0.0, lw, 0.5)],
        '\u{2576}' => vec![p(0.5, cy, 0.5, lh)],
        '\u{2577}' => vec![p(cx, 0.5, lw, 0.5)],
        '\u{2578}' => vec![p(0.0, hcy, 0.5, hh)],
        '\u{2579}' => vec![p(hcx, 0.0, hw, 0.5)],
        '\u{257A}' => vec![p(0.5, hcy, 0.5, hh)],
        '\u{257B}' => vec![p(hcx, 0.5, hw, 0.5)],
        _ => return None,
    };

    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_drawing_covers_borders_and_blocks() {
        assert!(box_drawing_primitives('─').is_some());
        assert!(box_drawing_primitives('│').is_some());
        assert!(box_drawing_primitives('┌').is_some());
        assert!(box_drawing_primitives('╭').is_some());
        assert!(box_drawing_primitives('█').is_some());
        assert!(box_drawing_primitives('▄').is_some());
        assert!(box_drawing_primitives('A').is_none());
    }
}
