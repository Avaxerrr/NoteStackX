// The window API needs RGBA. Sample the same shapes as the SVG at 4×
// resolution for smooth corners without a decoder or another asset.
pub fn rgba(size: u32) -> Vec<u8> {
    rasterize(size, logo_sample)
}

pub fn rasterize(size: u32, sample: impl Fn(f32, f32) -> Option<[u8; 3]>) -> Vec<u8> {
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let mut rgb = [0u32; 3];
            let mut hits = 0u32;
            for sy in 0..4 {
                for sx in 0..4 {
                    let px = x as f32 + (sx as f32 + 0.5) / 4.0;
                    let py = y as f32 + (sy as f32 + 0.5) / 4.0;
                    if let Some(sample) = sample(px * 64. / size as f32, py * 64. / size as f32) {
                        hits += 1;
                        for (sum, component) in rgb.iter_mut().zip(sample) {
                            *sum += u32::from(component);
                        }
                    }
                }
            }
            rgba.extend(rgb.map(|sum| (sum / hits.max(1)) as u8));
            rgba.push(((255 * hits + 8) / 16) as u8);
        }
    }
    rgba
}

pub fn logo_sample(x: f32, y: f32) -> Option<[u8; 3]> {
    // A single white N, with round terminals matching the interface glyphs.
    for (ax, ay, bx, by) in [
        (27., 38., 27., 14.),
        (27., 14., 49., 38.),
        (49., 38., 49., 14.),
    ] {
        let (dx, dy) = (bx - ax, by - ay);
        let t = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
        if (x - ax - t * dx).powi(2) + (y - ay - t * dy).powi(2) <= 3.25 * 3.25 {
            return Some([255; 3]);
        }
    }
    let t = ((x - 14. + y - 2.) / 96.).clamp(0., 1.);
    let channel = |start: u8, end: u8| (start as f32 * (1. - t) + end as f32 * t).round() as u8;
    for (cx, cy, color) in [
        (
            38.,
            26.,
            [
                channel(0x80, 0x44),
                channel(0x5a, 0x2b),
                channel(0xf0, 0xb2),
            ],
        ),
        (32., 32., [0xb4, 0x9e, 0xff]),
        (26., 38., [0x45, 0xc8, 0xb6]),
    ] {
        let corner_x = ((x - cx).abs() - 13.).max(0.);
        let corner_y = ((y - cy).abs() - 13.).max(0.);
        if corner_x * corner_x + corner_y * corner_y <= 11. * 11. {
            return Some(color);
        }
    }
    None
}
