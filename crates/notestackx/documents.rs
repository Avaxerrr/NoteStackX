//! Folded paper with a different silhouette for each document mark.
//! Rasterized only at build time, using the same antialiasing as the app icon.
use crate::logo;

fn rounded(x: f32, y: f32, [l, t, r, b]: [f32; 4], radius: f32) -> bool {
    let dx = x - x.clamp(l + radius, r - radius);
    let dy = y - y.clamp(t + radius, b - radius);
    dx * dx + dy * dy <= radius * radius
}

pub fn rgba(size: u32, id: u8) -> Vec<u8> {
    logo::rasterize(size, |x, y| {
        let ink = [86, 102, 134];
        if id == 5 && rounded(x, y, [6., 26., 62., 57.], 6.) {
            // Mirrored chevrons and a slash. Keep the strokes visible at 16 px.
            let dx = x - 34.;
            let dy = y - 41.5;
            let chevrons =
                (dx.abs() + dy.abs() - 20.).abs() <= 3.3 && dy.abs() <= 9. && dx.abs() >= 10.;
            let slash = (dx + 0.36 * dy).abs() <= 2.3 && dy.abs() <= 10.;
            return Some(if chevrons || slash {
                [255; 3]
            } else {
                [0, 125, 113]
            });
        }
        if id == 6 {
            // Four crossing bars form eight teeth around the hub.
            let dx = (x - 43.).abs();
            let dy = (y - 42.).abs();
            let radius_sq = dx * dx + dy * dy;
            let tooth = dx.min(dy) <= 4. || (dx - dy).abs() <= 5.6;
            if radius_sq <= 15. * 15. || (tooth && radius_sq <= 20. * 20.) {
                return Some(if radius_sq < 7. * 7. {
                    [255; 3]
                } else {
                    [208, 98, 18]
                });
            }
        }
        if id == 4
            && let Some(pixel) = logo::logo_sample((x - 25.) * 1.65, (y - 24.) * 1.65)
        {
            return Some(pixel);
        }
        if id == 3 && rounded(x, y, [9., 27., 61., 56.], 5.) {
            // Markdown M and downward arrow.
            let m = (16.0..=34.).contains(&x)
                && (34.0..=49.).contains(&y)
                && (x <= 20. || x >= 30. || ((x - 25.).abs() + y - 42.).abs() <= 3.);
            let arrow = ((43.0..=48.).contains(&x) && (34.0..=43.).contains(&y))
                || (y >= 42. && (x - 45.5).abs() + y <= 50.);
            return Some(if m || arrow { [255; 3] } else { [33, 103, 185] });
        }
        if !rounded(x, y, [7., 2., 55., 62.], 6.) || x - y > 37. {
            return None;
        }
        if !rounded(x, y, [9.5, 4.5, 52.5, 59.5], 3.5) || x - y > 33.5 {
            return Some(ink);
        }
        if x >= 37. && y <= 20. {
            return Some(if x < 39. || y > 18. {
                ink
            } else {
                [186, 202, 230]
            });
        }
        let lines: &[(f32, f32)] = match id {
            2 => &[(16., 31.), (26., 45.), (36., 45.), (46., 35.)],
            3 | 5 => &[(16., 31.)],
            _ => &[(16., 31.), (26., 31.), (36., 22.)],
        };
        if lines
            .iter()
            .any(|&(t, r)| rounded(x, y, [15., t, r, t + 4.], 2.))
        {
            return Some(if id == 4 { [103, 75, 203] } else { ink });
        }
        let shade = (y * 0.32) as u8;
        Some([250 - shade, 252 - shade, 255 - shade / 2])
    })
}
