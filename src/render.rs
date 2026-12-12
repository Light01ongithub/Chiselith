use crate::config::{AppConfig, ColorMode, FitMode, Rotation};
use crate::media::FrameBuffer;
use crate::win32::DcompHostSet;
use fontdue::{Font, FontSettings};
use std::fs;

const MAX_GLYPHS: usize = 128;

pub struct GlyphCache {
    cell_w: u32,
    cell_h: u32,
    glyphs: Vec<Vec<u8>>,
}

pub struct AsciiRenderer;

impl AsciiRenderer {
    pub fn new(_cfg: &AppConfig) -> Self {
        Self
    }

    pub fn render_to_hosts(
        &mut self,
        frame: &FrameBuffer,
        cfg: &AppConfig,
        host_set: &mut DcompHostSet,
        _keep_scratch: bool,
    ) {
        let (cell_w, cell_h) = cell_dims(cfg.cell_size);
        let glyph_count = host_set.ensure_glyph_atlas(&cfg.char_ramp, cell_w, cell_h, || {
            let cache = build_glyph_cache(&cfg.char_ramp, cfg.cell_size);
            let count = cache.glyphs.len() as u32;
            (count, pack_glyph_strip(&cache))
        });
        host_set.ensure_media_texture(frame.width, frame.height, &frame.rgba);

        let rot_idx = match cfg.rotation {
            Rotation::Deg0 => 0.0,
            Rotation::Deg90 => 1.0,
            Rotation::Deg180 => 2.0,
            Rotation::Deg270 => 3.0,
        };
        let fit_idx = match cfg.fit_mode {
            FitMode::Cover => 0.0,
            FitMode::Contain => 1.0,
            FitMode::Stretch => 2.0,
        };
        let color_idx = if cfg.color_mode == ColorMode::Monochrome {
            1.0
        } else {
            0.0
        };

        for i in 0..host_set.hosts.len() {
            let sw = host_set.hosts[i].monitor.width.max(1) as f32;
            let sh = host_set.hosts[i].monitor.height.max(1) as f32;
            let params: [f32; 20] = [
                sw,
                sh,
                cell_w as f32,
                cell_h as f32,
                frame.width.max(1) as f32,
                frame.height.max(1) as f32,
                rot_idx,
                fit_idx,
                cfg.fg_color[0],
                cfg.fg_color[1],
                cfg.fg_color[2],
                color_idx,
                cfg.bg_color[0],
                cfg.bg_color[1],
                cfg.bg_color[2],
                glyph_count as f32,
                cfg.brightness,
                cfg.contrast,
                0.0,
                0.0,
            ];
            host_set.present_ascii(i, &params);
        }
    }
}

fn pack_glyph_strip(cache: &GlyphCache) -> Vec<u8> {
    let cw = cache.cell_w as usize;
    let ch = cache.cell_h as usize;
    let count = cache.glyphs.len().max(1);
    let strip_w = count * cw;
    let mut out = vec![0u8; strip_w * ch];
    for (g_idx, glyph) in cache.glyphs.iter().enumerate() {
        for y in 0..ch {
            let src_row = &glyph[y * cw..(y + 1) * cw];
            let dst_off = y * strip_w + g_idx * cw;
            out[dst_off..dst_off + cw].copy_from_slice(src_row);
        }
    }
    out
}

fn cell_dims(cell_size: f32) -> (u32, u32) {
    let w = (cell_size.round() as u32).clamp(2, 48);
    let h = ((w as f32 * 1.75).round() as u32).max(w);
    (w, h)
}

fn load_system_monospace_font() -> Option<Font> {
    for path in [
        r"C:\Windows\Fonts\consola.ttf",
        r"C:\Windows\Fonts\lucon.ttf",
        r"C:\Windows\Fonts\cour.ttf",
    ] {
        if let Ok(bytes) = fs::read(path) {
            if let Ok(font) = Font::from_bytes(bytes, FontSettings::default()) {
                return Some(font);
            }
        }
    }
    None
}

pub fn build_glyph_cache(ramp: &str, cell_size: f32) -> GlyphCache {
    let (cell_w, cell_h) = cell_dims(cell_size);
    let font = load_system_monospace_font();
    build_glyph_cache_with_font(font.as_ref(), ramp, cell_w, cell_h)
}

fn build_glyph_cache_with_font(
    font: Option<&Font>,
    ramp: &str,
    cell_w: u32,
    cell_h: u32,
) -> GlyphCache {
    let mut chars: Vec<char> = ramp.chars().take(MAX_GLYPHS).collect();
    if chars.is_empty() {
        chars = " .:-=+*#%@".chars().collect();
    }

    let font_px = (cell_h as f32 * 0.78).max(3.5);
    let mut glyphs = Vec::with_capacity(chars.len());
    for (idx, ch) in chars.iter().enumerate() {
        let mut cell = vec![0u8; (cell_w * cell_h) as usize];
        if let Some(font) = font {
            let (metrics, bitmap) = font.rasterize(*ch, font_px);
            let gx = ((cell_w as i32 - metrics.width as i32) / 2).max(0) as u32;
            let baseline_y = (cell_h as i32 * 3) / 4;
            let gy = (baseline_y - metrics.height as i32 - metrics.ymin)
                .clamp(0, (cell_h - 1) as i32) as u32;
            for row in 0..metrics.height as u32 {
                let dst_y = gy + row;
                if dst_y >= cell_h {
                    break;
                }
                for col in 0..metrics.width as u32 {
                    let dst_x = gx + col;
                    if dst_x >= cell_w {
                        break;
                    }
                    cell[(dst_y * cell_w + dst_x) as usize] =
                        bitmap[(row * metrics.width as u32 + col) as usize];
                }
            }
        } else {
            let fill = ((idx as f32 / (chars.len().max(2) - 1) as f32) * 255.0) as u8;
            for y in 1..(cell_h.saturating_sub(1)) {
                for x in 1..(cell_w.saturating_sub(1)) {
                    cell[(y * cell_w + x) as usize] = fill;
                }
            }
        }
        glyphs.push(cell);
    }

    GlyphCache {
        cell_w,
        cell_h,
        glyphs,
    }
}

#[allow(dead_code)]
#[inline]
fn rgb_to_bgra_u32(r: u8, g: u8, b: u8) -> u32 {
    0xFF00_0000 | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

#[allow(dead_code)]
#[inline]
fn f32_rgb_to_u8(rgb: [f32; 3]) -> (u8, u8, u8) {
    (
        (rgb[0].clamp(0.0, 1.0) * 255.0) as u8,
        (rgb[1].clamp(0.0, 1.0) * 255.0) as u8,
        (rgb[2].clamp(0.0, 1.0) * 255.0) as u8,
    )
}

#[allow(dead_code)]
fn map_fit_uv(u: f32, v: f32, screen_w: f32, screen_h: f32, media_w: f32, media_h: f32, fit: FitMode) -> (f32, f32) {
    if fit == FitMode::Stretch {
        return (u, v);
    }
    let screen_aspect = screen_w / screen_h.max(1.0);
    let media_aspect = media_w / media_h.max(1.0);
    let (sx, sy) = match fit {
        FitMode::Cover => {
            if media_aspect > screen_aspect {
                (screen_aspect / media_aspect, 1.0)
            } else {
                (1.0, media_aspect / screen_aspect)
            }
        }
        FitMode::Contain => {
            if media_aspect > screen_aspect {
                (1.0, media_aspect / screen_aspect)
            } else {
                (screen_aspect / media_aspect, 1.0)
            }
        }
        FitMode::Stretch => (1.0, 1.0),
    };
    ((u - 0.5) * sx + 0.5, (v - 0.5) * sy + 0.5)
}

#[allow(dead_code)]
pub fn render_ascii_buffer(
    frame: &FrameBuffer,
    cfg: &AppConfig,
    cache: &GlyphCache,
    screen_w: u32,
    screen_h: u32,
    dst: &mut [u32],
) {
    if screen_w == 0 || screen_h == 0 || dst.len() < (screen_w * screen_h) as usize {
        return;
    }

    let (bg_r, bg_g, bg_b) = f32_rgb_to_u8(cfg.bg_color);
    let bg_px = rgb_to_bgra_u32(bg_r, bg_g, bg_b);
    let (mono_r, mono_g, mono_b) = f32_rgb_to_u8(cfg.fg_color);

    let cw = cache.cell_w;
    let ch = cache.cell_h;
    let cols = screen_w.div_ceil(cw);
    let rows = screen_h.div_ceil(ch);
    let glyph_count = cache.glyphs.len().max(1);
    let max_idx = glyph_count - 1;
    let sw_f = screen_w as f32;
    let sh_f = screen_h as f32;
    let (eff_w, eff_h) = match cfg.rotation {
        Rotation::Deg0 | Rotation::Deg180 => (frame.width.max(1), frame.height.max(1)),
        Rotation::Deg90 | Rotation::Deg270 => (frame.height.max(1), frame.width.max(1)),
    };
    let mw_f = eff_w as f32;
    let mh_f = eff_h as f32;
    let inv_255 = 1.0 / 255.0;

    for cy in 0..rows {
        let y0 = cy * ch;
        let tile_h = (screen_h - y0).min(ch);
        let center_v = ((y0 as f32) + (ch as f32 * 0.5)) / sh_f;

        for cx in 0..cols {
            let x0 = cx * cw;
            let tile_w = (screen_w - x0).min(cw);
            let center_u = ((x0 as f32) + (cw as f32 * 0.5)) / sw_f;
            let (mu, mv) = map_fit_uv(center_u, center_v, sw_f, sh_f, mw_f, mh_f, cfg.fit_mode);

            if !(0.0..=1.0).contains(&mu) || !(0.0..=1.0).contains(&mv) {
                for ry in 0..tile_h {
                    let row_start = ((y0 + ry) * screen_w + x0) as usize;
                    dst[row_start..row_start + tile_w as usize].fill(bg_px);
                }
                continue;
            }

            let ex = ((mu * mw_f) as u32).min(eff_w - 1);
            let ey = ((mv * mh_f) as u32).min(eff_h - 1);
            let (sx, sy) = match cfg.rotation {
                Rotation::Deg0 => (ex, ey),
                Rotation::Deg90 => (ey, frame.height - 1 - ex),
                Rotation::Deg180 => (frame.width - 1 - ex, frame.height - 1 - ey),
                Rotation::Deg270 => (frame.width - 1 - ey, ex),
            };
            let pi = ((sy * frame.width + sx) as usize) * 4;
            let r_f = frame.rgba[pi] as f32 * inv_255;
            let g_f = frame.rgba[pi + 1] as f32 * inv_255;
            let b_f = frame.rgba[pi + 2] as f32 * inv_255;

            let luma = 0.2126 * r_f + 0.7152 * g_f + 0.0722 * b_f;
            let adj = ((luma - 0.5) * cfg.contrast + 0.5 + cfg.brightness).clamp(0.0, 1.0);
            let g_idx = ((adj * glyph_count as f32).floor() as usize).min(max_idx);
            let glyph = &cache.glyphs[g_idx];

            let (fg_r, fg_g, fg_b) = match cfg.color_mode {
                ColorMode::TrueColor => (
                    (((r_f - 0.5) * cfg.contrast + 0.5 + cfg.brightness).clamp(0.0, 1.0) * 255.0)
                        as i32,
                    (((g_f - 0.5) * cfg.contrast + 0.5 + cfg.brightness).clamp(0.0, 1.0) * 255.0)
                        as i32,
                    (((b_f - 0.5) * cfg.contrast + 0.5 + cfg.brightness).clamp(0.0, 1.0) * 255.0)
                        as i32,
                ),
                ColorMode::Monochrome => (mono_r as i32, mono_g as i32, mono_b as i32),
            };
            let fg_px = rgb_to_bgra_u32(fg_r as u8, fg_g as u8, fg_b as u8);
            let dr = fg_r - bg_r as i32;
            let dg = fg_g - bg_g as i32;
            let db = fg_b - bg_b as i32;

            for ry in 0..tile_h {
                let dst_row = ((y0 + ry) * screen_w + x0) as usize;
                let g_row = (ry * cw) as usize;
                for rx in 0..tile_w as usize {
                    let cov = glyph[g_row + rx] as i32;
                    dst[dst_row + rx] = if cov == 0 {
                        bg_px
                    } else if cov == 255 {
                        fg_px
                    } else {
                        let r = (bg_r as i32 + ((dr * cov) >> 8)) as u8;
                        let g = (bg_g as i32 + ((dg * cov) >> 8)) as u8;
                        let b = (bg_b as i32 + ((db * cov) >> 8)) as u8;
                        rgb_to_bgra_u32(r, g, b)
                    };
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_ascii_render_maps_bright_and_letterbox_pixels() {
        let cache = build_glyph_cache_with_font(None, " .#", 4, 6);
        assert_eq!(cache.glyphs.len(), 3);

        // 2x1 white frame rendered in Contain onto 8x18 (3 cell rows of 6px) letterboxes top/bottom
        // rows while hitting the middle cell row (y=6..12, center v=0.5).
        let frame = FrameBuffer {
            width: 2,
            height: 1,
            rgba: vec![255, 255, 255, 255, 255, 255, 255, 255],
        };
        let cfg = AppConfig {
            color_mode: ColorMode::Monochrome,
            fg_color: [0.0, 1.0, 0.0],
            bg_color: [0.0, 0.0, 0.0],
            fit_mode: FitMode::Contain,
            ..Default::default()
        };
        let mut dst = vec![0xDEAD_BEEFu32; 8 * 18];
        render_ascii_buffer(&frame, &cfg, &cache, 8, 18, &mut dst);

        // Top-left pixel (row 0) is letterboxed -> pure black bg.
        assert_eq!(dst[0], 0xFF00_0000);
        // Inside center glyph cell (x=1, y=7) -> bright green monochrome glyph.
        assert_eq!(dst[7 * 8 + 1], 0xFF00_FF00);
    }

    #[test]
    fn rotation_90_turns_vertical_frame_to_landscape() {
        let cache = build_glyph_cache_with_font(None, " #", 4, 6);
        // 1x2 vertical frame: top pixel black, bottom pixel white.
        // Rotated 90 deg clockwise -> 2x1 landscape: left half white, right half black.
        let frame = FrameBuffer {
            width: 1,
            height: 2,
            rgba: vec![0, 0, 0, 255, 255, 255, 255, 255],
        };
        let cfg = AppConfig {
            color_mode: ColorMode::TrueColor,
            bg_color: [0.0, 0.0, 0.0],
            fit_mode: FitMode::Stretch,
            rotation: Rotation::Deg90,
            ..Default::default()
        };
        let mut dst = vec![0u32; 8 * 6];
        render_ascii_buffer(&frame, &cfg, &cache, 8, 6, &mut dst);

        // Left cell (x=1, y=2) came from bottom white pixel; right cell (x=5, y=2) is black.
        assert_eq!(dst[2 * 8 + 1], 0xFFFF_FFFF);
        assert_eq!(dst[2 * 8 + 5], 0xFF00_0000);
    }

    #[test]
    fn cell_dims_supports_two_pixel_minimum() {
        assert_eq!(cell_dims(2.0), (2, 4));
        assert_eq!(cell_dims(0.5), (2, 4));
    }

    #[test]
    fn two_pixel_glyph_cache_and_1080p_render_preserve_tonal_range() {
        let cache = build_glyph_cache(" .:-=+*#%@", 2.0);
        assert_eq!((cache.cell_w, cache.cell_h), (2, 4));
        let strip = pack_glyph_strip(&cache);
        assert_eq!(strip.len(), cache.glyphs.len() * 2 * 4);
        let sum = |idx: usize| -> u32 { cache.glyphs[idx].iter().map(|&b| b as u32).sum() };
        assert_eq!(sum(0), 0); // space stays empty
        assert!(sum(9) > sum(2)); // '@' has higher density than ':' even at 2x4px

        let frame = FrameBuffer {
            width: 320,
            height: 180,
            rgba: vec![200; 320 * 180 * 4],
        };
        let cfg = AppConfig {
            cell_size: 2.0,
            ..Default::default()
        };
        let mut dst = vec![0u32; 1920 * 1080];
        render_ascii_buffer(&frame, &cfg, &cache, 1920, 1080, &mut dst);
        assert!(dst.iter().any(|&px| px != 0));
    }
}
