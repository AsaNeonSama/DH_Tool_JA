use crate::consts::grimoire::{
    PAGER_ARROW_DRAW_SIZE, PAGER_ARROW_TEX_HEIGHT, PAGER_ARROW_TEX_WIDTH, PAGER_SLASH_DRAW_SIZE,
    PAGER_SLASH_TEX_HEIGHT, PAGER_SLASH_TEX_WIDTH, PAGER_TEXT_OUTLINE_RGBA, PAGER_TEXT_RGBA,
    PAGER_TEXT_SHADOW_OFFSET, PAGER_TEXT_SHADOW_RGBA,
};
use crate::structs::grimoire::{BgraImage, WeatheredArrowKind};

/// Generates a `96x120` (`2x` supersampled for `48x60` draw) straight-alpha BGRA8 weathered/chipped
/// slender `<` or `>` chevron arrow texture.
///
/// Renders elongated, mitered woodcut/chiseled tapered limbs centered in isotropic logical
/// `48x60` coordinates (evaluated at `96x120` resolution for `1:1` texel density) with refined
/// slim stroke thickness, subtle angular edge chips, narrow fracture splits, tiny detached
/// splinters, dry-brush surface grain, and a crisp dark drop shadow (zero background rectangle).
#[must_use]
pub fn generate_weathered_arrow_bgra(kind: WeatheredArrowKind) -> BgraImage {
    let width: u16 = PAGER_ARROW_TEX_WIDTH;
    let height: u16 = PAGER_ARROW_TEX_HEIGHT;
    let total_bytes: usize = usize::from(width) * usize::from(height) * 4;
    let mut pixels_bgra: Vec<u8> = vec![0u8; total_bytes];

    let logical_w: f32 = PAGER_ARROW_DRAW_SIZE[0];
    let logical_h: f32 = PAGER_ARROW_DRAW_SIZE[1];
    let scale_x: f32 = logical_w / f32::from(width);
    let scale_y: f32 = logical_h / f32::from(height);
    let seed: u32 = match kind {
        WeatheredArrowKind::Prev => 733,
        WeatheredArrowKind::Next => 941,
    };

    for y in 0..height {
        let yf: f32 = (f32::from(y) + 0.5) * scale_y;
        for x in 0..width {
            let xf: f32 = (f32::from(x) + 0.5) * scale_x;
            let sx: f32 = match kind {
                WeatheredArrowKind::Prev => xf,
                WeatheredArrowKind::Next => logical_w - xf,
            };

            // Crisp dark drop shadow shifted slightly down-right in isotropic logical coordinates.
            let shadow_sx: f32 = match kind {
                WeatheredArrowKind::Prev => xf - 1.25,
                WeatheredArrowKind::Next => logical_w - (xf - 1.25),
            };
            let shadow_sdf: f32 = eval_weathered_chevron_sdf(shadow_sx, yf - 1.55, kind, seed);
            let shadow_alpha: f32 = smoothstep(0.95, -0.25, shadow_sdf) * 0.78;
            let shadow_rgba: [f32; 4] = [0.02, 0.02, 0.03, shadow_alpha];

            // Primary sharp-edged slender woodcut chevron glyph (tight 2x supersampled AA edge).
            let glyph_sdf: f32 = eval_weathered_chevron_sdf(sx, yf, kind, seed);
            let glyph_alpha: f32 = smoothstep(0.32, -0.28, glyph_sdf);

            // Tiny detached angular splinters beside the weathered notches.
            let fleck_sdf: f32 = eval_weathered_flecks_sdf(sx, yf, kind);
            let fleck_alpha: f32 = smoothstep(0.28, -0.22, fleck_sdf) * 0.80;

            let mut out: [f32; 4] = shadow_rgba;

            if fleck_alpha > 0.001 {
                let fleck_rgba: [f32; 4] = [0.66, 0.67, 0.68, fleck_alpha];
                out = composite_over(fleck_rgba, out);
            }

            if glyph_alpha > 0.001 {
                let coarse: f32 = fbm_noise(xf * 0.28, yf * 0.28, seed + 17);
                let fine: f32 = value_noise(xf * 0.90, yf * 0.90, seed + 53);
                // Crisp woodcut dry-brush horizontal striation + subtle edge chiseling.
                let woodcut_grain: f32 = value_noise(xf * 0.36, yf * 1.45, seed + 89);
                let edge_bevel: f32 = smoothstep(0.0, -1.25, glyph_sdf);
                let vertical_tone: f32 = 1.04 - (yf / logical_h) * 0.14;

                let base_tone: f32 = 0.68 + edge_bevel * 0.11;
                let grain_delta: f32 =
                    (coarse - 0.5) * 0.11 + (woodcut_grain - 0.5) * 0.10 + (fine - 0.5) * 0.06;
                let tone: f32 = ((base_tone + grain_delta) * vertical_tone).clamp(0.42, 0.86);

                // Weathered dry-brush micro-erosion pits (subtle alpha fade, never blobby dots).
                let dry_wear: f32 = if coarse < 0.22 && fine < 0.36 {
                    0.78
                } else {
                    1.0
                };

                // Cool tarnished silver-ash / bone-grey matching Dread Hunger's dark Grimoire UI.
                let fg_rgba: [f32; 4] = [
                    (tone * 0.98).clamp(0.0, 1.0),
                    (tone * 0.99).clamp(0.0, 1.0),
                    (tone * 1.01).clamp(0.0, 1.0),
                    (glyph_alpha * 0.96 * dry_wear).clamp(0.0, 1.0),
                ];
                out = composite_over(fg_rgba, out);
            }

            write_bgra_pixel(&mut pixels_bgra, width, x, y, out);
        }
    }

    BgraImage {
        width,
        height,
        pixels_bgra,
    }
}

/// Generates a `40x120` (`2x` supersampled for `20x60` draw) straight-alpha BGRA8 weathered
/// italic `/` separator texture with deterministic vertical alignment inside the `64 px` pager bar.
///
/// Draws a single hand-carved calligraphic italic stroke (`~20°` slant matching `Otto_Font`)
/// spanning logical `x in [5..15]`, `y in [22..49]` (texels `x in [10..30]`, `y in [44..98]`),
/// styled with tarnished-ash fill (`PAGER_TEXT_RGBA`), `1 px` (`2` texels) charcoal outline
/// (`PAGER_TEXT_OUTLINE_RGBA`), and `[+2, +2]` logical (`[+4, +4]` texels) dark drop shadow
/// (`PAGER_TEXT_SHADOW_RGBA`). Leaves top `40` texels (`y_logical < 20`), bottom `14` texels
/// (`y_logical >= 53`), and the 1-px outer border strictly transparent (`alpha == 0`).
#[must_use]
pub fn generate_weathered_slash_bgra() -> BgraImage {
    let width: u16 = PAGER_SLASH_TEX_WIDTH;
    let height: u16 = PAGER_SLASH_TEX_HEIGHT;
    let total_bytes: usize = usize::from(width) * usize::from(height) * 4;
    let mut pixels_bgra: Vec<u8> = vec![0u8; total_bytes];

    let logical_w: f32 = PAGER_SLASH_DRAW_SIZE[0];
    let logical_h: f32 = PAGER_SLASH_DRAW_SIZE[1];
    let scale_x: f32 = logical_w / f32::from(width);
    let scale_y: f32 = logical_h / f32::from(height);
    let seed: u32 = 1187;

    for y in 0..height {
        let yf: f32 = (f32::from(y) + 0.5) * scale_y;
        for x in 0..width {
            let xf: f32 = (f32::from(x) + 0.5) * scale_x;

            // `[+2, +2]` logical (`[+4, +4]` texel) dark drop shadow matching `UTextBlock` numerals.
            let shadow_sdf: f32 = eval_weathered_slash_sdf(
                xf - PAGER_TEXT_SHADOW_OFFSET[0],
                yf - PAGER_TEXT_SHADOW_OFFSET[1],
                seed,
            );
            let shadow_alpha: f32 = smoothstep(0.55, -0.25, shadow_sdf) * PAGER_TEXT_SHADOW_RGBA[3];
            let mut out: [f32; 4] = [
                PAGER_TEXT_SHADOW_RGBA[0],
                PAGER_TEXT_SHADOW_RGBA[1],
                PAGER_TEXT_SHADOW_RGBA[2],
                shadow_alpha,
            ];

            // Primary weathered italic `/` SDF shared by the 1px charcoal outline and ash ink fill.
            let glyph_sdf: f32 = eval_weathered_slash_sdf(xf, yf, seed);
            let outline_alpha: f32 = smoothstep(1.25, 0.72, glyph_sdf) * PAGER_TEXT_OUTLINE_RGBA[3];
            if outline_alpha > 0.001 {
                let outline_rgba: [f32; 4] = [
                    PAGER_TEXT_OUTLINE_RGBA[0],
                    PAGER_TEXT_OUTLINE_RGBA[1],
                    PAGER_TEXT_OUTLINE_RGBA[2],
                    outline_alpha,
                ];
                out = composite_over(outline_rgba, out);
            }

            let glyph_alpha: f32 = smoothstep(0.28, -0.24, glyph_sdf);
            if glyph_alpha > 0.001 {
                let coarse: f32 = fbm_noise(xf * 0.34, yf * 0.34, seed + 19);
                let fine: f32 = value_noise(xf * 0.95, yf * 0.95, seed + 59);
                let woodcut_grain: f32 = value_noise(xf * 0.40, yf * 1.40, seed + 83);
                let edge_bevel: f32 = smoothstep(0.0, -0.90, glyph_sdf);
                let vertical_shade: f32 = 1.03 - ((yf - 22.0) / 28.0).clamp(0.0, 1.0) * 0.09;
                let grain_mod: f32 = 0.95
                    + edge_bevel * 0.08
                    + (coarse - 0.5) * 0.09
                    + (woodcut_grain - 0.5) * 0.07
                    + (fine - 0.5) * 0.05;
                let shade: f32 = (grain_mod * vertical_shade).clamp(0.76, 1.12);

                let dry_wear: f32 = if coarse < 0.20 && fine < 0.34 {
                    0.84
                } else {
                    1.0
                };
                let fg_rgba: [f32; 4] = [
                    (PAGER_TEXT_RGBA[0] * shade).clamp(0.0, 1.0),
                    (PAGER_TEXT_RGBA[1] * shade).clamp(0.0, 1.0),
                    (PAGER_TEXT_RGBA[2] * shade).clamp(0.0, 1.0),
                    (glyph_alpha * PAGER_TEXT_RGBA[3] * dry_wear).clamp(0.0, 1.0),
                ];
                out = composite_over(fg_rgba, out);
            }

            write_bgra_pixel(&mut pixels_bgra, width, x, y, out);
        }
    }

    BgraImage {
        width,
        height,
        pixels_bgra,
    }
}

/// Evaluates the signed distance field (`< 0` inside) for the hand-carved italic `/` stroke in
/// isotropic logical `20x60` coordinates (`top-right (14.7, 22.6)` to `bottom-left (5.3, 48.5)`,
/// `~20°` italic slant matching `Otto_Font`, smoothly tapered calligraphic tips).
fn eval_weathered_slash_sdf(x: f32, y: f32, seed: u32) -> f32 {
    let top_pt: [f32; 2] = [14.7, 22.6];
    let bot_pt: [f32; 2] = [5.3, 48.5];
    let bax: f32 = bot_pt[0] - top_pt[0];
    let bay: f32 = bot_pt[1] - top_pt[1];
    let len: f32 = bax.hypot(bay).max(1e-5);
    let ux: f32 = bax / len;
    let uy: f32 = bay / len;

    let pax: f32 = x - top_pt[0];
    let pay: f32 = y - top_pt[1];
    let along: f32 = pax.mul_add(ux, pay * uy);
    let clamped_along: f32 = along.clamp(0.0, len);
    let frac: f32 = clamped_along / len;

    let cx: f32 = top_pt[0] + ux * clamped_along;
    let cy: f32 = top_pt[1] + uy * clamped_along;
    let dist_to_seg: f32 = (x - cx).hypot(y - cy);

    // Tapered brush tips (`0.52 px` half-width) swelling smoothly to regular serif stroke weight
    // (`1.20 px` half-width, `~2.4 px` full stroke) along the center of the slash.
    let belly: f32 = (4.0 * frac * (1.0 - frac)).max(0.0).sqrt();
    let radius: f32 = 0.52 + 0.68 * belly;

    // Restrained hand-carved micro-chatter (`<= 0.15 px`) plus one subtle edge nick.
    let edge_wobble: f32 = (fbm_noise(x * 0.55, y * 0.55, seed) - 0.5) * 0.22
        + (value_noise(x * 1.25, y * 1.25, seed + 26) - 0.5) * 0.08;
    let rough_slash: f32 = (dist_to_seg - radius) + edge_wobble;

    // Tiny subtle chiseled nick along the lower-mid right edge echoing the weathered `<` / `>` chevrons.
    let nick: f32 = diamond_sdf(x - 9.4, y - 39.2, 0.72, 0.40, 0.35);
    rough_slash.max(-nick)
}

/// Evaluates the signed distance field (`< 0` inside) for a slender, elongated, horizontally
/// centered left-pointing weathered `<` chevron in isotropic logical `48x60` coordinates
/// (mirrored horizontally by caller for `>`).
///
/// Outer visible bounds span approximately `X in [8.5, 39.4]` (`~30.9 px` wide, center `~24.0`)
/// and `Y in [4.1, 55.9]` (`~51.8 px` tall, center `30.0`), giving a sleek `~1.67:1` height:width
/// ratio with razor-sharp mitered apex and tapered woodcut limbs (`4.8 -> 2.4 px` thickness).
fn eval_weathered_chevron_sdf(x: f32, y: f32, kind: WeatheredArrowKind, seed: u32) -> f32 {
    let p: [f32; 2] = [x, y];
    let raw_chevron: f32 = mitered_chevron_sdf(x, y, [12.0, 30.0], 26.5, 25.0, [2.40, 1.20]);

    // Restrained high-frequency hand-carved edge micro-chatter preserving slender limb continuity.
    let edge_wobble: f32 = (fbm_noise(x * 0.44, y * 0.44, seed) - 0.5) * 0.50
        + (value_noise(x * 1.10, y * 1.10, seed + 31) - 0.5) * 0.22;
    let rough_chevron: f32 = raw_chevron + edge_wobble;

    // Subtle asymmetric angular V-notches & narrow hairline fracture splits scaled to slim limbs.
    let (chip_outer, chip_inner, fracture_split, tip_nick): (f32, f32, f32, f32) = match kind {
        WeatheredArrowKind::Prev => (
            // Crisp angular V-chip biting gently into upper limb's outer edge (t ~= 0.35).
            diamond_sdf(x - 19.6, y - 19.4, 2.15, 1.00, -0.74),
            // Small triangular chip along lower limb's inner edge (t ~= 0.60).
            diamond_sdf(x - 29.2, y - 43.7, 1.85, 0.88, 0.72),
            // Narrow diagonal hairline crack partly cutting near upper tip (t ~= 0.74).
            chiseled_bar_sdf(p, [30.1, 10.2], [32.4, 12.6], [0.42, 0.30]),
            // Subtle chiseled nick near the lower tip outer edge (t ~= 0.86).
            diamond_sdf(x - 34.0, y - 52.5, 1.55, 0.80, -0.68),
        ),
        WeatheredArrowKind::Next => (
            // Crisp angular V-chip biting gently into lower limb's outer edge (t ~= 0.37).
            diamond_sdf(x - 20.1, y - 41.0, 2.10, 0.98, 0.75),
            // Small triangular chip along upper limb's inner edge (t ~= 0.58).
            diamond_sdf(x - 28.7, y - 16.7, 1.80, 0.86, -0.70),
            // Narrow diagonal hairline crack partly cutting near lower tip (t ~= 0.73).
            chiseled_bar_sdf(p, [29.8, 49.6], [32.1, 47.2], [0.42, 0.30]),
            // Subtle chiseled nick near the upper tip outer edge (t ~= 0.85).
            diamond_sdf(x - 33.7, y - 7.6, 1.50, 0.78, 0.68),
        ),
    };

    let cutout: f32 = chip_outer.min(chip_inner).min(fracture_split).min(tip_nick);
    rough_chevron.max(-cutout)
}

/// Evaluates tiny angular detached splinters near the weathered fracture notches.
fn eval_weathered_flecks_sdf(x: f32, y: f32, kind: WeatheredArrowKind) -> f32 {
    match kind {
        WeatheredArrowKind::Prev => {
            let f1: f32 = diamond_sdf(x - 17.6, y - 17.3, 0.95, 0.52, -0.68);
            let f2: f32 = diamond_sdf(x - 33.8, y - 12.6, 0.80, 0.48, 0.55);
            let f3: f32 = diamond_sdf(x - 31.2, y - 41.9, 0.72, 0.44, 0.35);
            f1.min(f2).min(f3)
        }
        WeatheredArrowKind::Next => {
            let f1: f32 = diamond_sdf(x - 18.0, y - 43.1, 0.95, 0.52, 0.68);
            let f2: f32 = diamond_sdf(x - 33.6, y - 47.2, 0.80, 0.48, -0.55);
            let f3: f32 = diamond_sdf(x - 30.8, y - 18.6, 0.72, 0.44, -0.35);
            f1.min(f2).min(f3)
        }
    }
}

/// Exact vertically symmetric mitered left-pointing chevron SDF with sharp apex vertex and
/// smoothly tapered limb half-widths (`half_widths = [apex, tip]`).
fn mitered_chevron_sdf(
    x: f32,
    y: f32,
    apex_center: [f32; 2],
    dx: f32,
    half_dy: f32,
    half_widths: [f32; 2],
) -> f32 {
    let ay: f32 = (y - apex_center[1]).abs();
    let len: f32 = dx.hypot(half_dy).max(1e-5);
    let ux: f32 = dx / len;
    let uy: f32 = half_dy / len;

    let pax: f32 = x - apex_center[0];
    let along: f32 = pax.mul_add(ux, ay * uy);
    let across: f32 = pax.mul_add(-uy, ay * ux).abs();

    let t: f32 = (along / len).clamp(0.0, 1.0);
    let half_w: f32 = half_widths[0] + (half_widths[1] - half_widths[0]) * t;

    let d_side: f32 = across - half_w;
    // Folding `ay = |y - cy|` forms a sharp outer miter point at `x = apex_x - half_w0 / uy`;
    // only the far tip needs clipping (`along - len`) for sleek chiseled finials.
    let d_tip: f32 = along - len;
    d_side.max(d_tip)
}

/// Signed distance to a sharp-ended tapered bar (trapezoid strip) from `a` to `b` with half-widths `half_widths`.
fn chiseled_bar_sdf(p: [f32; 2], a: [f32; 2], b: [f32; 2], half_widths: [f32; 2]) -> f32 {
    let bax: f32 = b[0] - a[0];
    let bay: f32 = b[1] - a[1];
    let len: f32 = bax.hypot(bay).max(1e-5);
    let ux: f32 = bax / len;
    let uy: f32 = bay / len;

    let pax: f32 = p[0] - a[0];
    let pay: f32 = p[1] - a[1];
    let along: f32 = pax.mul_add(ux, pay * uy);
    let across: f32 = (pax.mul_add(-uy, pay * ux)).abs();

    let t: f32 = (along / len).clamp(0.0, 1.0);
    let half_w: f32 = half_widths[0] + (half_widths[1] - half_widths[0]) * t;

    let d_side: f32 = across - half_w;
    let d_ends: f32 = (-along).max(along - len);
    d_side.max(d_ends)
}

/// Signed distance to a rotated angular diamond (L1 rhombus) for crisp chiseled notches & splinters.
fn diamond_sdf(px: f32, py: f32, rx: f32, ry: f32, angle_rad: f32) -> f32 {
    let (sin_a, cos_a): (f32, f32) = angle_rad.sin_cos();
    let lx: f32 = px.mul_add(cos_a, py * sin_a).abs();
    let ly: f32 = (-px).mul_add(sin_a, py * cos_a).abs();
    let norm: f32 = lx / rx.max(1e-4) + ly / ry.max(1e-4);
    (norm - 1.0) * rx.min(ry) * 0.72
}

/// Smooth Hermite interpolation returning `0.0` at `edge0` and `1.0` at `edge1`.
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let span: f32 = edge1 - edge0;
    if span.abs() < 1e-6 {
        return 0.0;
    }
    let t: f32 = ((x - edge0) / span).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Deterministic 2-octave fractional Brownian motion value noise in `[0.0, 1.0]`.
fn fbm_noise(x: f32, y: f32, seed: u32) -> f32 {
    let n1: f32 = value_noise(x, y, seed);
    let n2: f32 = value_noise(x * 2.07 + 11.3, y * 2.07 + 7.1, seed.wrapping_add(97));
    n1.mul_add(0.65, n2 * 0.35)
}

/// Deterministic smooth 2D lattice value noise in `[0.0, 1.0]` with zero float-to-int `as` casts.
fn value_noise(x: f32, y: f32, seed: u32) -> f32 {
    let (ix, fx): (i32, f32) = floor_and_frac(x);
    let (iy, fy): (i32, f32) = floor_and_frac(y);
    let sx: f32 = fx * fx * (3.0 - 2.0 * fx);
    let sy: f32 = fy * fy * (3.0 - 2.0 * fy);

    let v00: f32 = hash_lattice(ix, iy, seed);
    let v10: f32 = hash_lattice(ix.wrapping_add(1), iy, seed);
    let v01: f32 = hash_lattice(ix, iy.wrapping_add(1), seed);
    let v11: f32 = hash_lattice(ix.wrapping_add(1), iy.wrapping_add(1), seed);

    let top: f32 = v00 + (v10 - v00) * sx;
    let bot: f32 = v01 + (v11 - v01) * sx;
    top + (bot - top) * sy
}

/// Splits `v` (in bounded texture coordinate range) into `(floor_i32, frac)` without truncating `as` casts.
fn floor_and_frac(v: f32) -> (i32, f32) {
    let clamped: f32 = v.clamp(-2048.0, 2048.0);
    let fl: f32 = clamped.floor();
    let mut lo: i32 = -2048;
    let mut hi: i32 = 2048;
    while lo < hi {
        let mid: i32 = lo + (hi - lo + 1) / 2;
        if fl >= f32::from(i16::try_from(mid).unwrap_or(0)) {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    (lo, (clamped - fl).clamp(0.0, 1.0))
}

/// Deterministic lattice hash returning a uniform value in `[0.0, 1.0]`.
fn hash_lattice(x: i32, y: i32, seed: u32) -> f32 {
    let ux: u32 = u32::from_ne_bytes(x.to_ne_bytes());
    let uy: u32 = u32::from_ne_bytes(y.to_ne_bytes());
    let mut h: u32 = ux
        .wrapping_mul(0x9E37_79B1)
        .wrapping_add(uy.wrapping_mul(0x85EB_CA77))
        .wrapping_add(seed.wrapping_mul(0xC2B2_AE3D));
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    let low_u16: u16 = u16::try_from(h & 0xFFFF).unwrap_or(0);
    f32::from(low_u16) / 65535.0
}

/// Straight-alpha Porter-Duff `fg OVER bg` compositing (`[R, G, B, A]` in `0.0..=1.0`).
fn composite_over(fg: [f32; 4], bg: [f32; 4]) -> [f32; 4] {
    let fg_a: f32 = fg[3].clamp(0.0, 1.0);
    let bg_a: f32 = bg[3].clamp(0.0, 1.0);
    let out_a: f32 = fg_a + bg_a * (1.0 - fg_a);
    if out_a <= 1e-5 {
        return [0.0, 0.0, 0.0, 0.0];
    }
    let inv_a: f32 = 1.0 / out_a;
    let bg_term: f32 = bg_a * (1.0 - fg_a);
    [
        (fg[0].mul_add(fg_a, bg[0] * bg_term) * inv_a).clamp(0.0, 1.0),
        (fg[1].mul_add(fg_a, bg[1] * bg_term) * inv_a).clamp(0.0, 1.0),
        (fg[2].mul_add(fg_a, bg[2] * bg_term) * inv_a).clamp(0.0, 1.0),
        out_a.clamp(0.0, 1.0),
    ]
}

/// Converts a unit float in `[0.0, 1.0]` to nearest `u8` (`0..=255`) with zero truncating casts.
#[must_use]
pub fn unit_f32_to_u8(value: f32) -> u8 {
    let scaled: f32 = value.clamp(0.0, 1.0).mul_add(255.0, 0.5);
    let mut lo: u8 = 0;
    let mut hi: u8 = 255;
    while lo < hi {
        let mid: u8 = lo + (hi - lo).div_ceil(2);
        if scaled >= f32::from(mid) {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    lo
}

/// Writes one `[R, G, B, A]` unit-float color into a straight-alpha BGRA8 pixel buffer.
fn write_bgra_pixel(pixels_bgra: &mut [u8], width: u16, x: u16, y: u16, rgba: [f32; 4]) {
    let idx: usize = (usize::from(y) * usize::from(width) + usize::from(x)) * 4;
    if let Some(dst) = pixels_bgra.get_mut(idx..idx + 4) {
        dst[0] = unit_f32_to_u8(rgba[2]); // B
        dst[1] = unit_f32_to_u8(rgba[1]); // G
        dst[2] = unit_f32_to_u8(rgba[0]); // R
        dst[3] = unit_f32_to_u8(rgba[3]); // A
    }
}
