//! Gravitational lens lookup table. Pure math, built once per diameter.
//!
//! Each output pixel of a square `d x d` window maps to one pixel of the screen
//! capture under the window, with a brightness multiplier, an additive glow and
//! an alpha. Model: point-mass lens, `beta = theta - theta_e^2 / theta`, tapered
//! to zero at the rim so the edge blends with the real screen.

/// Radii as fractions of the window radius.
const HORIZON: f32 = 0.22;
const EINSTEIN: f32 = 0.42;
const FADE_FROM: f32 = 0.82;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Texel {
    /// Index into the capture buffer. `u32::MAX` means no sample (black).
    pub src: u32,
    /// Brightness multiplier, 256 = unchanged.
    pub mul: u16,
    /// Additive glow for the photon ring.
    pub add: u8,
    pub alpha: u8,
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn build(d: usize) -> Vec<Texel> {
    let half = d as f32 / 2.0;
    let mut lut = Vec::with_capacity(d * d);
    for y in 0..d {
        for x in 0..d {
            let dx = (x as f32 + 0.5 - half) / half;
            let dy = (y as f32 + 0.5 - half) / half;
            let r = (dx * dx + dy * dy).sqrt();
            lut.push(texel(r, dx, dy, half, d));
        }
    }
    lut
}

fn texel(r: f32, dx: f32, dy: f32, half: f32, d: usize) -> Texel {
    if r >= 1.0 {
        return Texel {
            src: u32::MAX,
            ..Texel::default()
        };
    }
    let ring = (-((r - HORIZON) / 0.025).powi(2)).exp();
    let add = (ring * 170.0) as u8;
    if r < HORIZON {
        return Texel {
            src: u32::MAX,
            mul: 0,
            add,
            alpha: 255,
        };
    }
    let taper = (1.0 - r * r).powi(2);
    let beta = r - EINSTEIN * EINSTEIN / r * taper;
    let k = beta / r;
    let clamp = |v: f32| ((v * k * half + half) as usize).min(d - 1);
    let (sx, sy) = (clamp(dx), clamp(dy));
    let shade = 0.25 + 0.75 * smoothstep(HORIZON, HORIZON + 0.25, r);
    let alpha = 1.0 - smoothstep(FADE_FROM, 1.0, r);
    Texel {
        src: (sy * d + sx) as u32,
        mul: (shade * 256.0) as u16,
        add,
        alpha: (alpha * 255.0) as u8,
    }
}

/// Write premultiplied BGRA output from a BGRA capture. Both buffers are `d*d*4`.
pub fn apply(lut: &[Texel], capture: &[u8], out: &mut [u8]) {
    for (t, px) in lut.iter().zip(out.as_chunks_mut::<4>().0) {
        let a = t.alpha as u32;
        let base = if t.src == u32::MAX {
            [0u8; 3]
        } else {
            let i = t.src as usize * 4;
            [capture[i], capture[i + 1], capture[i + 2]]
        };
        // Warm glow: full on red, less on green, little on blue (BGRA order).
        let glow = [t.add as u32 / 3, t.add as u32 * 2 / 3, t.add as u32];
        for c in 0..3 {
            let lit = ((base[c] as u32 * t.mul as u32) >> 8) + glow[c];
            px[c] = (lit.min(255) * a / 255) as u8;
        }
        px[3] = t.alpha;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn centre_is_black_corners_transparent_rim_identity() {
        let d = 200;
        let lut = build(d);
        let centre = lut[100 * d + 100];
        assert_eq!((centre.src, centre.alpha), (u32::MAX, 255));
        assert_eq!(lut[0].alpha, 0);
        // Just inside the rim the lens barely moves pixels.
        let rim = lut[100 * d + 2];
        let (sx, sy) = (rim.src as usize % d, rim.src as usize / d);
        assert!(sx.abs_diff(2) <= 2 && sy.abs_diff(100) <= 2, "{sx},{sy}");
        // Inside the Einstein ring the image flips to the far side.
        let inner = lut[100 * d + 70];
        assert!(inner.src as usize % d > 100);
    }

    #[test]
    fn apply_keeps_premultiplied_alpha() {
        let d = 64;
        let lut = build(d);
        let cap = vec![255u8; d * d * 4];
        let mut out = vec![0u8; d * d * 4];
        apply(&lut, &cap, &mut out);
        for px in out.as_chunks::<4>().0 {
            assert!(px[0] <= px[3] && px[1] <= px[3] && px[2] <= px[3]);
        }
    }
}
