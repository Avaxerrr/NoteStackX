//! Folded paper with a different silhouette for each document mark.
//! Rasterized only at build time, using the same antialiasing as the app icon.
use crate::logo;

fn rounded(x: f32, y: f32, [l, t, r, b]: [f32; 4], radius: f32) -> bool {
    let dx = x - x.clamp(l + radius, r - radius);
    let dy = y - y.clamp(t + radius, b - radius);
    dx * dx + dy * dy <= radius * radius
}

// Three-letter badges are drawn on a 64-unit grid. Keep all lettering
// self-contained so the build doesn't depend on a particular Windows font.
fn badge_letter(letter: u8, x: f32, y: f32) -> bool {
    if !(0.0..=14.).contains(&x) || !(0.0..=20.).contains(&y) {
        return false;
    }
    let left = x <= 4.;
    let right = x >= 10.;
    let top = y <= 4.;
    let mid = (8.0..=12.).contains(&y);
    let bottom = y >= 16.;
    match letter {
        b'P' => left || top || mid || (right && y < 10.),
        b'D' => left || ((top || bottom) && x < 11.) || (right && (2.0..=18.).contains(&y)),
        b'F' => left || top || (mid && x < 12.),
        b'C' => left || top || bottom,
        b'S' => top || mid || bottom || (left && y < 10.) || (right && y >= 10.),
        b'T' => top || (5.0..=9.).contains(&x),
        b'V' => ((x - 7.).abs() + y * 0.25 - 5.).abs() <= 2.2,
        _ => false,
    }
}
fn badge(id: u8, x: f32, y: f32) -> Option<[u8; 3]> {
    let white = [255; 3];
    if id == 14 {
        // Orange globe with a meridian and two parallels.
        let (u, v) = (x - 40., y - 40.);
        let r = u * u + v * v;
        if r > 21. * 21. {
            return None;
        }
        let grid = (u * u * 4. + v * v - 300.).abs() <= 84. || (v.abs() - 6.).abs() < 1.7;
        return Some(if r < 17. * 17. && !grid {
            white
        } else {
            [210, 82, 16]
        });
    }
    if !rounded(x, y, [4., 24., 62., 58.], 5.) {
        return None;
    }
    let (color, mark) = match id {
        7 | 10 | 11 => {
            let (name, color) = match id {
                7 => (b"PDF", [202, 39, 56]),
                10 => (b"CSV", [0, 119, 110]),
                _ => (b"TSV", [0, 106, 135]),
            };
            let mark = name
                .iter()
                .enumerate()
                .any(|(i, &glyph)| badge_letter(glyph, x - 9. - 17. * i as f32, y - 31.));
            (color, mark)
        }
        8 => {
            // Paragraphs and a diagonal pencil.
            let lines = (0..3).any(|n| {
                let top = 31. + 8. * n as f32;
                rounded(x, y, [12., top, 36. - 3. * n as f32, top + 4.], 2.)
            });
            let pen = (x + y - 85.).abs() <= 4. && (31.0..=51.).contains(&y) && x >= 33.;
            ([36, 95, 190], lines || pen)
        }
        9 => {
            let cell = (12.0..=54.).contains(&x) && (30.0..=52.).contains(&y);
            let grid = y <= 34.
                || y >= 49.
                || (y - 42.).abs() < 1.6
                || x < 15.
                || x > 51.
                || (x - 26.).abs() < 1.6
                || (x - 40.).abs() < 1.6;
            ([12, 125, 66], cell && grid)
        }
        12 => {
            let u = (x - 33.).abs();
            let letter = (29.0..=53.).contains(&y)
                && ((u - (y - 29.) * 0.43).abs() <= 2.8 || ((44.0..=48.).contains(&y) && u < 8.));
            ([121, 64, 183], letter)
        }
        13 => {
            // Two waves distinguish OpenDocument even at small sizes.
            let y = y + 3.5 * ((x - 33.) * 0.15).sin();
            let wave =
                (12.0..=54.).contains(&x) && ((y - 36.).abs() < 2.5 || (y - 46.).abs() < 2.5);
            ([0, 136, 187], wave)
        }
        _ => return None,
    };
    Some(if mark { white } else { color })
}

pub fn rgba(size: u32, id: u8) -> Vec<u8> {
    logo::rasterize(size, |x, y| {
        let ink = [86, 102, 134];
        if id >= 7
            && let Some(pixel) = badge(id, x, y)
        {
            return Some(pixel);
        }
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
            3 | 5 | 7..=14 => &[(16., 31.)],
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
