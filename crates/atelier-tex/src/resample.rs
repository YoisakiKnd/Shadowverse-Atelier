use image::{Rgba, RgbaImage};
use std::f64::consts::PI;

// Pillow filters horizontal then vertical, rounding to 8 bits after each pass.
fn lanczos_weights(input: u32, output: u32) -> Vec<Vec<(u32, i32)>> {
    let ratio = input as f64 / output as f64;
    let scale = ratio.max(1.0);
    (0..output)
        .map(|i| {
            let center = (i as f64 + 0.5) * ratio;
            let start = (center - 3.0 * scale + 0.5) as u32;
            let end = input.min((center + 3.0 * scale + 0.5) as u32);
            let weights = (start..end)
                .map(|x| {
                    let t = (x as f64 + 0.5 - center) * PI / scale;
                    if t == 0.0 {
                        1.0
                    } else {
                        t.sin() * (t / 3.0).sin() * 3.0 / (t * t)
                    }
                })
                .collect::<Vec<_>>();
            let sum: f64 = weights.iter().sum();
            (start..end)
                .zip(
                    weights
                        .into_iter()
                        .map(|w| (w / sum * (1 << 22) as f64).round() as i32),
                )
                .collect()
        })
        .collect()
}

fn filter(weights: &[(u32, i32)], pixel: impl Fn(u32) -> Rgba<u8>) -> Rgba<u8> {
    let mut sum = [1 << 21; 4];
    for &(k, weight) in weights {
        for (acc, c) in sum.iter_mut().zip(pixel(k).0) {
            *acc += weight * c as i32;
        }
    }
    Rgba(sum.map(|v| (v >> 22).clamp(0, 255) as u8))
}

pub(crate) fn downsample(src: &RgbaImage, width: u32, height: u32) -> RgbaImage {
    let horizontal = lanczos_weights(src.width(), width);
    let vertical = lanczos_weights(src.height(), height);
    // Pillow resizes RGBA through premultiplied RGBa to prevent edge halos.
    let rows = RgbaImage::from_fn(width, src.height(), |x, y| {
        filter(&horizontal[x as usize], |k| {
            let mut p = src[(k, y)];
            let alpha = p[3] as u16;
            for c in &mut p.0[..3] {
                *c = ((*c as u16 * alpha + 127) / 255) as u8;
            }
            p
        })
    });
    RgbaImage::from_fn(width, height, |x, y| {
        let mut p = filter(&vertical[y as usize], |k| rows[(x, k)]);
        let alpha = p[3] as u16;
        if alpha != 0 && alpha != 255 {
            for c in &mut p.0[..3] {
                *c = ((*c as u16 * 255 / alpha).min(255)) as u8;
            }
        }
        p
    })
}

// OpenCV INTER_CUBIC uses Keys a=-0.75 on a 1/32-pixel coordinate grid.
fn cubic_axis(x: f32, len: u32) -> ([u32; 4], [f32; 4]) {
    let x = (x.clamp(-2., len as f32 + 1.) * 32.).round_ties_even() / 32.;
    let i = x.floor();
    let t = x - i;
    let s = 1. - t;
    let keys = |u: f32| (1.25 * u - 2.25) * u * u + 1.;
    let weights = [-0.75 * t * s * s, keys(t), keys(s), -0.75 * s * t * t];
    let indices = [-1, 0, 1, 2].map(|d| (i as i32 + d).clamp(0, len as i32 - 1) as u32);
    (indices, weights)
}

/// Both backdrop and header operate on unassociated RGB, ignoring art alpha.
pub(crate) fn cubic(src: &RgbaImage, x: f32, y: f32) -> Rgba<u8> {
    let (xs, wx) = cubic_axis(x, src.width());
    let (ys, wy) = cubic_axis(y, src.height());
    let mut sum = [0.; 3];
    for (j, b) in ys.into_iter().zip(wy) {
        for (i, a) in xs.into_iter().zip(wx) {
            let p = src[(i, j)];
            for c in 0..3 {
                sum[c] += a * b * p[c] as f32;
            }
        }
    }
    let [r, g, b] = sum.map(|v| v.round() as u8);
    Rgba([r, g, b, 255])
}
