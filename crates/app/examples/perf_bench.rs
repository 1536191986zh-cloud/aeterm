use aeterm_agent_watch::PaneActivityAnalyzer;
use aeterm_core::{
    discover_local_shells, discover_shells, RenderSnapshot, SessionId, TerminalSession,
    ThemeConfig,
};
use aeterm_render::GlyphAtlas;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

fn make_4mb_ansi_log() -> Vec<u8> {
    let mut out = Vec::with_capacity(4 * 1024 * 1024 + 256);
    let line = "\x1b[32m[INFO]\x1b[0m \x1b[36m2026-12-31T09:50:00Z\x1b[0m compiling crate aeterm_core::terminal -- ok (12ms) \x1b[33mwarn: unused\x1b[0m 中文日志输出\r\n".as_bytes();
    while out.len() < 4 * 1024 * 1024 {
        out.extend_from_slice(line);
    }
    out
}

fn fill_dense_grid(session: &TerminalSession, cols: usize, rows: usize) {
    let mut buf = String::with_capacity(cols * rows * 12);
    for r in 0..rows {
        let fg = 31 + (r % 6);
        let bg = 40 + (r % 4);
        buf.push_str(&format!("\x1b[{fg};{bg}m"));
        let mut c = 0;
        while c < cols {
            if r % 5 == 0 && c + 2 <= cols {
                buf.push('中');
                c += 2;
            } else {
                buf.push((b'A' + ((r + c) % 26) as u8) as char);
                c += 1;
            }
        }
        buf.push_str("\x1b[0m\r\n");
    }
    session.advance(buf.as_bytes());
}

fn main() {
    println!("=== aeterm OPTIMIZED benchmark ===");

    // 1. Shell discovery latency (local fast path vs full sync)
    let t0 = Instant::now();
    let local_shells = discover_local_shells();
    let local_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let t0b = Instant::now();
    let all_shells = discover_shells();
    let all_ms = t0b.elapsed().as_secs_f64() * 1000.0;
    println!(
        "shell_discovery_local_ms={local_ms:.2} count={} full_sync_ms={all_ms:.2} full_count={}",
        local_shells.len(),
        all_shells.len()
    );

    // 2. PTY/VTE + Activity throughput (4 MB in 64 KB chunks, active agent mode)
    let log = make_4mb_ansi_log();
    let session = TerminalSession::new(
        SessionId::new(),
        160,
        45,
        10_000,
        "bench".into(),
        PathBuf::from("."),
        Arc::new(|_| {}),
        Arc::new(|| {}),
        Arc::new(|_| {}),
    );
    let mut activity = PaneActivityAnalyzer::new();
    activity.on_user_text("agy\r");
    let t1 = Instant::now();
    for chunk in log.chunks(65536) {
        session.advance(chunk);
        let oscs = session.drain_osc_payloads();
        activity.on_pty_output(chunk, &oscs);
    }
    let vte_ms = t1.elapsed().as_secs_f64() * 1000.0;
    let mb = log.len() as f64 / (1024.0 * 1024.0);
    println!(
        "pty_vte_activity_64kb_ms={vte_ms:.2} mb={mb:.2} throughput_mb_s={:.2}",
        mb / (vte_ms / 1000.0)
    );

    // 2b. Idle shell PTY output throughput (4 MB in 64 KB chunks)
    let session_idle = TerminalSession::new(
        SessionId::new(),
        160,
        45,
        10_000,
        "bench-idle".into(),
        PathBuf::from("."),
        Arc::new(|_| {}),
        Arc::new(|| {}),
        Arc::new(|_| {}),
    );
    let mut activity_idle = PaneActivityAnalyzer::new();
    let t1b = Instant::now();
    for chunk in log.chunks(65536) {
        session_idle.advance(chunk);
        let oscs = session_idle.drain_osc_payloads();
        activity_idle.on_pty_output(chunk, &oscs);
    }
    let idle_vte_ms = t1b.elapsed().as_secs_f64() * 1000.0;
    println!(
        "pty_vte_idle_shell_64kb_ms={idle_vte_ms:.2} throughput_mb_s={:.2}",
        mb / (idle_vte_ms / 1000.0)
    );

    // 3. Snapshot CPU time (dirty snapshot_into + unchanged generation-cached frame)
    let grid_session = TerminalSession::new(
        SessionId::new(),
        160,
        45,
        10_000,
        "grid".into(),
        PathBuf::from("."),
        Arc::new(|_| {}),
        Arc::new(|| {}),
        Arc::new(|_| {}),
    );
    fill_dense_grid(&grid_session, 160, 45);
    let palette = ThemeConfig::obsidian().resolved_palette();
    let mut snap = RenderSnapshot::default();
    let mut checksum = 0usize;
    let t2 = Instant::now();
    for _ in 0..1000 {
        grid_session.snapshot_into(&palette, &mut snap);
        checksum = checksum.wrapping_add(snap.cells.len());
    }
    let snap_dirty_us = t2.elapsed().as_secs_f64() * 1_000_000.0 / 1000.0;

    let cached_gen = grid_session.generation();
    let t2b = Instant::now();
    for _ in 0..1000 {
        let g = grid_session.generation();
        if g != cached_gen {
            grid_session.snapshot_into(&palette, &mut snap);
        }
        checksum = checksum.wrapping_add(snap.cells.len());
    }
    let snap_cached_us = t2b.elapsed().as_secs_f64() * 1_000_000.0 / 1000.0;
    println!(
        "snapshot_160x45_dirty_us_per_frame={snap_dirty_us:.2} cached_us_per_frame={snap_cached_us:.4} checksum={checksum}"
    );

    // 4. GlyphAtlas lookup loop (1000 frames of 160x45 mixed ASCII + CJK)
    let mut atlas = GlyphAtlas::new(aeterm_core::FontConfig::default(), 1.0);
    for cell in &snap.cells {
        let _ = atlas.get_or_rasterize(cell.ch, cell.flags.bold, cell.flags.italic, cell.flags.wide);
    }
    let _ = atlas.take_dirty_upload();
    let mut hits = 0usize;
    let t3 = Instant::now();
    for _ in 0..1000 {
        for cell in &snap.cells {
            if atlas
                .get_or_rasterize(cell.ch, cell.flags.bold, cell.flags.italic, cell.flags.wide)
                .is_some()
            {
                hits += 1;
            }
        }
    }
    let atlas_us = t3.elapsed().as_secs_f64() * 1_000_000.0 / 1000.0;
    println!("atlas_lookup_160x45_us_per_frame={atlas_us:.2} hits={hits}");

    // 5. Atlas upload bytes for 100 distinct ASCII + CJK glyphs added incrementally (1 per frame)
    let mut atlas2 = GlyphAtlas::new(aeterm_core::FontConfig::default(), 1.0);
    let mut total_texel_bytes: usize = 0;
    let mut total_strided_bytes: usize = 0;
    if let Some(u) = atlas2.take_dirty_upload() {
        total_texel_bytes += (u.width * u.height * 4) as usize;
        total_strided_bytes += u.data.len();
    }
    let chars: Vec<char> = ('!'..='~').chain("中文性能测试代码".chars()).take(100).collect();
    for ch in chars {
        let _ = atlas2.get_or_rasterize(ch, false, false, ch as u32 > 127);
        if let Some(u) = atlas2.take_dirty_upload() {
            total_texel_bytes += (u.width * u.height * 4) as usize;
            total_strided_bytes += u.data.len();
        }
    }
    println!(
        "atlas_upload_100_glyphs_texel_bytes={total_texel_bytes} ({:.2} KB) strided_slice_bytes={total_strided_bytes} ({:.2} MB)",
        total_texel_bytes as f64 / 1024.0,
        total_strided_bytes as f64 / (1024.0 * 1024.0)
    );
}
