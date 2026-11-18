//! Glitch: slice shift, RGB split, pixel sort and scanlines for `raster.filter@1.0`.
//!
//! Every step works in layer units (pixels of the full frame at scale 1), placed with the
//! context's `origin` and `scale`, and draws its randomness only from the context's `seed`, the
//! Pattern parameter and, when animated, the layer time. The output follows from the context and
//! the pixels alone.
//!
//! Steps that move pixels (slices, split, sort) read only inside the buffer they are given. When a
//! host renders a frame in tiles, those steps stop at a tile's edge; see the README.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]

/// The effect's settings, already checked and clamped.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub slices: bool,
    pub slice_height: f64,
    pub slice_amount: f64,
    pub slice_shift: f64,
    pub split: bool,
    pub split_distance: f64,
    pub split_angle: f64,
    pub sort: bool,
    pub sort_vertical: bool,
    pub sort_low: f64,
    pub sort_high: f64,
    pub sort_length: f64,
    pub sort_reverse: bool,
    pub scan: bool,
    pub scan_spacing: f64,
    pub scan_strength: f64,
    pub variation: i64,
    pub animate: bool,
    pub rate: f64,
}

impl Default for Settings {
    /// The manifest's defaults.
    fn default() -> Self {
        Self {
            slices: true,
            slice_height: 24.0,
            slice_amount: 30.0,
            slice_shift: 40.0,
            split: true,
            split_distance: 6.0,
            split_angle: 0.0,
            sort: false,
            sort_vertical: false,
            sort_low: 25.0,
            sort_high: 80.0,
            sort_length: 200.0,
            sort_reverse: false,
            scan: true,
            scan_spacing: 4.0,
            scan_strength: 35.0,
            variation: 0,
            animate: false,
            rate: 12.0,
        }
    }
}

/// Where the buffer sits in the frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    /// Buffer pixels per layer pixel.
    pub scale: f64,
    /// Buffer position of the buffer's first pixel, in full-frame buffer pixels.
    pub origin: [f64; 2],
    /// Layer time in seconds.
    pub time: f64,
    /// The host's seed for this effect instance.
    pub seed: u64,
    /// The values are linear light (`linear-srgb`) rather than sRGB-encoded.
    pub linear: bool,
}

/// A buffer of premultiplied RGBA `f32`, row-major.
pub struct Pixels<'a> {
    pub width: usize,
    pub height: usize,
    pub data: &'a mut [f32],
}

fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    if v.is_finite() { v.clamp(lo, hi) } else { lo }
}

fn finite(v: f32) -> f32 {
    if v.is_finite() { v } else { 0.0 }
}

/// SplitMix64: a small, well-mixed hash of a 64-bit value.
fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// A number in [0, 1) from a hash.
fn unit(h: u64) -> f64 {
    (h >> 11) as f64 / (1u64 << 53) as f64
}

/// Converts a float to an integer without overflow; NaN becomes 0.
fn to_i64(v: f64) -> i64 {
    if v.is_nan() {
        0
    } else {
        v.clamp(-9.0e15, 9.0e15) as i64
    }
}

/// The seed every step uses: the host's seed, the Pattern and, when animated, the time step.
fn pattern_seed(s: &Settings, f: &Frame) -> u64 {
    let mut seed = mix(f.seed ^ mix(s.variation as u64));
    if s.animate {
        // A whole step changes the pattern; the fraction within a step does not. NaN time is 0.
        let time = if f.time.is_finite() {
            f.time.clamp(-1.0e12, 1.0e12)
        } else {
            0.0
        };
        let step = to_i64((time * s.rate).floor());
        seed = mix(seed ^ mix(step as u64 ^ 0xA5A5_A5A5));
    }
    seed
}

impl Pixels<'_> {
    fn len_ok(&self) -> bool {
        self.width
            .checked_mul(self.height)
            .and_then(|n| n.checked_mul(4))
            == Some(self.data.len())
    }

    fn px(src: &[f32], i: usize) -> [f32; 4] {
        match src.get(i * 4..i * 4 + 4) {
            Some(p) => [
                finite(p[0]),
                finite(p[1]),
                finite(p[2]),
                finite(p[3]).clamp(0.0, 1.0),
            ],
            None => [0.0; 4],
        }
    }

    fn put(&mut self, i: usize, p: [f32; 4]) {
        if let Some(d) = self.data.get_mut(i * 4..i * 4 + 4) {
            d.copy_from_slice(&p);
        }
    }
}

/// Layer coordinate of the centre of buffer pixel `i` along one axis.
fn layer(origin: f64, i: usize, scale: f64) -> f64 {
    (origin + i as f64 + 0.5) / scale
}

/// Shifts horizontal bands of the image sideways.
fn slices(img: &mut Pixels<'_>, s: &Settings, f: &Frame, seed: u64) {
    if s.slice_amount <= 0.0 || s.slice_shift <= 0.0 {
        return;
    }
    let (w, h) = (img.width, img.height);
    let src = img.data.to_vec();
    let max_x = (w - 1) as f64;
    for y in 0..h {
        let band = to_i64((layer(f.origin[1], y, f.scale) / s.slice_height).floor());
        let hb = mix(seed ^ mix(band as u64));
        if unit(hb) * 100.0 >= s.slice_amount {
            continue;
        }
        let shift = (unit(mix(hb)) * 2.0 - 1.0) * s.slice_shift * f.scale;
        for x in 0..w {
            let sx = (x as f64 - shift).round().clamp(0.0, max_x) as usize;
            let p = Pixels::px(&src, y * w + sx);
            img.put(y * w + x, p);
        }
    }
}

/// Takes red from one side and blue from the other.
fn split(img: &mut Pixels<'_>, s: &Settings, f: &Frame) {
    let d = s.split_distance * f.scale;
    if d <= 0.0 {
        return;
    }
    let (sin, cos) = s.split_angle.to_radians().sin_cos();
    let (dx, dy) = (d * cos, d * sin);
    let (w, h) = (img.width, img.height);
    let src = img.data.to_vec();
    let at = |x: usize, y: usize, ox: f64, oy: f64| -> [f32; 4] {
        let sx = (x as f64 + ox).round().clamp(0.0, (w - 1) as f64) as usize;
        let sy = (y as f64 + oy).round().clamp(0.0, (h - 1) as f64) as usize;
        Pixels::px(&src, sy * w + sx)
    };
    for y in 0..h {
        for x in 0..w {
            let r = at(x, y, dx, dy);
            let g = Pixels::px(&src, y * w + x);
            let b = at(x, y, -dx, -dy);
            // Straight colour of each sample, then premultiplied by the combined alpha.
            let straight = |p: [f32; 4], c: usize| if p[3] > 0.0 { p[c] / p[3] } else { 0.0 };
            let a = r[3].max(g[3]).max(b[3]);
            let out = [
                straight(r, 0) * a,
                straight(g, 1) * a,
                straight(b, 2) * a,
                a,
            ];
            img.put(y * w + x, out);
        }
    }
}

/// sRGB encoding of a linear value in [0, 1].
fn encode(v: f64) -> f64 {
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

/// Brightness used to pick and order sorted pixels, in [0, 1], perceptual in both colour spaces.
fn key(p: [f32; 4], linear: bool) -> f64 {
    if p[3] <= 0.0 {
        return 0.0;
    }
    let c = |i: usize| (f64::from(p[i]) / f64::from(p[3])).clamp(0.0, 1.0);
    let luma = 0.2126 * c(0) + 0.7152 * c(1) + 0.0722 * c(2);
    if linear { encode(luma) } else { luma }
}

/// Sorts runs of pixels whose brightness is between the two limits, along rows or columns.
fn sort(img: &mut Pixels<'_>, s: &Settings, f: &Frame) {
    let (lo, hi) = {
        let (a, b) = (s.sort_low / 100.0, s.sort_high / 100.0);
        if a <= b { (a, b) } else { (b, a) }
    };
    let (w, h) = (img.width, img.height);
    let src = img.data.to_vec();
    let (lines, along) = if s.sort_vertical { (w, h) } else { (h, w) };
    let origin = if s.sort_vertical {
        f.origin[1]
    } else {
        f.origin[0]
    };
    let index = |line: usize, i: usize| {
        if s.sort_vertical {
            i * w + line
        } else {
            line * w + i
        }
    };
    let mut run: Vec<(f64, [f32; 4])> = Vec::new();
    for line in 0..lines {
        let mut i = 0;
        while i < along {
            let k = key(Pixels::px(&src, index(line, i)), f.linear);
            if !(lo..=hi).contains(&k) {
                i += 1;
                continue;
            }
            // A run ends at a pixel outside the limits or at a segment boundary, whichever is first.
            let segment = to_i64((layer(origin, i, f.scale) / s.sort_length).floor());
            let start = i;
            run.clear();
            while i < along {
                let p = Pixels::px(&src, index(line, i));
                let k = key(p, f.linear);
                let same = to_i64((layer(origin, i, f.scale) / s.sort_length).floor()) == segment;
                if !same || !(lo..=hi).contains(&k) {
                    break;
                }
                run.push((k, p));
                i += 1;
            }
            run.sort_by(|a, b| a.0.total_cmp(&b.0));
            if s.sort_reverse {
                run.reverse();
            }
            for (j, (_, p)) in run.iter().enumerate() {
                img.put(index(line, start + j), *p);
            }
        }
    }
}

/// Darkened lines at a fixed spacing, anti-aliased by the share of each pixel they cover.
fn scanlines(img: &mut Pixels<'_>, s: &Settings, f: &Frame) {
    let strength = (s.scan_strength / 100.0) as f32;
    if strength <= 0.0 {
        return;
    }
    let p = s.scan_spacing;
    // Length of dark line (the second half of each period) between 0 and t.
    let dark = |t: f64| (t / p).floor() * p * 0.5 + ((t.rem_euclid(p)) - p * 0.5).max(0.0);
    let w = img.width;
    for y in 0..img.height {
        let y0 = (f.origin[1] + y as f64) / f.scale;
        let y1 = (f.origin[1] + y as f64 + 1.0) / f.scale;
        let cover = ((dark(y1) - dark(y0)) / (y1 - y0)).clamp(0.0, 1.0) as f32;
        let gain = 1.0 - strength * cover;
        for x in 0..w {
            let i = y * w + x;
            let mut px = Pixels::px(img.data, i);
            for c in &mut px[..3] {
                *c *= gain;
            }
            img.put(i, px);
        }
    }
}

/// Runs the enabled steps in order: slices, split, sort, scanlines.
pub fn glitch(img: &mut Pixels<'_>, s: &Settings, f: &Frame) -> Result<(), String> {
    if !(f.scale.is_finite() && f.scale > 0.0) {
        return Err("the render scale must be positive".into());
    }
    if !f.origin.iter().all(|o| o.is_finite()) {
        return Err("the buffer origin must be finite".into());
    }
    if !img.len_ok() {
        return Err("the pixel buffer does not match its size".into());
    }
    if img.width == 0 || img.height == 0 {
        return Ok(());
    }
    let seed = pattern_seed(s, f);
    if s.slices {
        slices(img, s, f, seed);
    }
    if s.split {
        split(img, s, f);
    }
    if s.sort {
        sort(img, s, f);
    }
    if s.scan {
        scanlines(img, s, f);
    }
    Ok(())
}

/// Reads and clamps the settings from the host's parameter values.
pub fn settings(v: &craft_guest::Params<'_>) -> Result<Settings, String> {
    Ok(Settings {
        slices: v.b("slices")?,
        slice_height: clamp(v.f("slice_height")?, 2.0, 200.0),
        slice_amount: clamp(v.f("slice_amount")?, 0.0, 100.0),
        slice_shift: clamp(v.f("slice_shift")?, 0.0, 400.0),
        split: v.b("split")?,
        split_distance: clamp(v.f("split_distance")?, 0.0, 100.0),
        split_angle: clamp(v.f("split_angle")?, -1.0e6, 1.0e6),
        sort: v.b("sort")?,
        sort_vertical: v.choice("sort_direction")? == "vertical",
        sort_low: clamp(v.f("sort_low")?, 0.0, 100.0),
        sort_high: clamp(v.f("sort_high")?, 0.0, 100.0),
        sort_length: clamp(v.f("sort_length")?, 4.0, 2000.0),
        sort_reverse: v.b("sort_reverse")?,
        scan: v.b("scan")?,
        scan_spacing: clamp(v.f("scan_spacing")?, 2.0, 40.0),
        scan_strength: clamp(v.f("scan_strength")?, 0.0, 100.0),
        variation: v.int("variation")?.clamp(0, 9999),
        animate: v.b("animate")?,
        rate: clamp(v.f("rate")?, 1.0, 30.0),
    })
}

#[cfg(target_arch = "wasm32")]
fn apply(ctx: &craft_guest::FilterCtx, img: &mut craft_guest::Image<'_>) -> Result<(), String> {
    let s = settings(&ctx.values())?;
    let f = Frame {
        scale: ctx.scale,
        origin: ctx.origin,
        time: ctx.time,
        seed: ctx.seed,
        linear: ctx.color == "linear-srgb",
    };
    let mut px = Pixels {
        width: img.width as usize,
        height: img.height as usize,
        data: img.pixels,
    };
    glitch(&mut px, &s, &f)
}

#[cfg(target_arch = "wasm32")]
craft_guest::filter!(apply);

#[cfg(test)]
mod tests;
