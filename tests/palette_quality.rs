//! Generated palettes must stay readable whatever picture they come from.

use image::{Rgb, RgbImage};
use yaswitch::palette::generator::palette_from_image;

fn channels(hex: &str) -> [f64; 3] {
    [1, 3, 5].map(|at| {
        let value = f64::from(u8::from_str_radix(&hex[at..at + 2], 16).unwrap()) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    })
}

/// WCAG 2 contrast ratio.
fn contrast(a: &str, b: &str) -> f64 {
    let luminance = |hex| {
        let [r, g, b] = channels(hex);
        0.2126 * r + 0.7152 * g + 0.0722 * b
    };
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Perceptual distance in OKLab; about 0.02 is just noticeable.
fn difference(a: &str, b: &str) -> f64 {
    let lab = |hex| {
        let [r, g, b] = channels(hex);
        let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
        let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
        let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
        [
            0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
            1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
            0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s,
        ]
    };
    let (a, b) = (lab(a), lab(b));
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt()
}

fn check(label: &str, image: &RgbImage) -> Vec<String> {
    let colors = palette_from_image(image);
    let mut problems = Vec::new();
    let text = contrast(&colors[5], &colors[0]);
    if text < 4.5 {
        problems.push(format!("{label}: text contrast {text:.2} {colors:?}"));
    }
    for (i, accent) in colors.iter().enumerate().skip(8) {
        let ratio = contrast(accent, &colors[0]);
        if ratio < if i == 15 { 2.9 } else { 4.4 } {
            problems.push(format!("{label}: base{i:02X} {accent} contrast {ratio:.2}"));
        }
        for (j, other) in colors.iter().enumerate().skip(i + 1) {
            let apart = difference(accent, other);
            if apart < 0.05 {
                problems.push(format!(
                    "{label}: base{i:02X} {accent} and base{j:02X} {other} differ by {apart:.3}"
                ));
            }
        }
    }
    problems
}

fn gradient(from: [u8; 3], to: [u8; 3]) -> RgbImage {
    RgbImage::from_fn(96, 54, |x, y| {
        let t = f32::from((x + y) as u16) / 148.0;
        Rgb([0, 1, 2].map(|i| {
            (f32::from(from[i]) + (f32::from(to[i]) - f32::from(from[i])) * t).round() as u8
        }))
    })
}

#[test]
fn varied_pictures_give_readable_text_and_distinct_accents() {
    let pictures = [
        ("very dark", gradient([0, 0, 0], [14, 10, 22])),
        ("very light", gradient([255, 255, 255], [236, 240, 250])),
        ("greyscale", gradient([0, 0, 0], [255, 255, 255])),
        ("sunset", gradient([40, 20, 70], [255, 140, 60])),
        ("forest", gradient([10, 40, 20], [190, 210, 120])),
        ("sea", gradient([0, 60, 110], [120, 220, 230])),
        (
            "rainbow",
            RgbImage::from_fn(96, 54, |x, y| {
                Rgb([(x * 2) as u8, (y * 4) as u8, (255 - x * 2) as u8])
            }),
        ),
    ];
    let problems: Vec<String> = pictures
        .iter()
        .flat_map(|(label, image)| check(label, image))
        .collect();
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn every_single_colour_picture_gives_a_usable_palette() {
    let steps = [0u8, 51, 102, 153, 204, 255];
    let mut problems = Vec::new();
    for r in steps {
        for g in steps {
            for b in steps {
                let image = RgbImage::from_pixel(8, 8, Rgb([r, g, b]));
                problems.extend(check(&format!("solid {r},{g},{b}"), &image));
            }
        }
    }
    assert!(
        problems.is_empty(),
        "{} problems:\n{}",
        problems.len(),
        problems[..problems.len().min(20)].join("\n")
    );
}
