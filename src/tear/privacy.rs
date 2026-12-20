//! Two originals differing only beneath a mask must produce identical output,
//! even when neighbouring pixels sample from the same mosaic block.
use crate::{Document, Mark, Tool, document::Frame};
use image::{Rgba, RgbaImage};

fn region(tool: Tool, f: Frame) -> Mark {
    let [a, _, b, _] = f.corners();
    let mut m = Mark::start(tool, 0, 8., a);
    m.extend(b);
    m
}

fn rect([x, y, w, h]: [u8; 4]) -> Frame {
    let x = u32::from(x % 32);
    let y = u32::from(y % 24);
    Frame {
        x,
        y,
        w: 1 + u32::from(w) % (32 - x),
        h: 1 + u32::from(h) % (24 - y),
    }
}

#[tear_pbt::test(runs = 80)]
fn hidden_pixels_cannot_affect_exports(
    mask: [u8; 4],
    crop: [u8; 4],
    mask_first: bool,
    pixelate: bool,
) {
    let mask = rect(mask);
    // Exercise partial intersections as well as a guaranteed visible mask.
    let crop = rect(crop);
    let crop = if mask.intersection(crop).is_some() {
        crop
    } else {
        Frame {
            x: 0,
            y: 0,
            w: 32,
            h: 24,
        }
    };
    let contains =
        |x, y| (mask.x..mask.right()).contains(&x) && (mask.y..mask.bottom()).contains(&y);
    let make = |secret| {
        let image = RgbaImage::from_fn(32, 24, |x, y| {
            if contains(x, y) {
                Rgba(secret)
            } else {
                Rgba([x as u8, y as u8, 171, 255])
            }
        });
        let mut d = Document::from_image(image, "Privacy");
        let all = d.frame();
        if mask_first {
            d.commit(region(Tool::Redact, mask));
        }
        if pixelate {
            d.commit(region(Tool::Pixelate, all));
        }
        if !mask_first {
            d.commit(region(Tool::Redact, mask));
        }
        d.commit(region(Tool::Crop, crop));
        d
    };
    let a = make([255, 37, 2, 255]);
    let b = make([3, 128, 255, 0]);
    let (preview, png) = a.snapshot().preview_image().unwrap();
    // Check both the drag payload and the pixels shown in the stack.
    assert!(
        png == b.png().unwrap(),
        "covered pixels changed the exported PNG"
    );
    let out = image::load_from_memory(&png).unwrap().to_rgba8();
    assert_eq!(out.dimensions(), (crop.w, crop.h));
    preview
        .with_rgba(|_, _, bytes| assert!(bytes == out.as_raw()))
        .unwrap();
    for (x, y, p) in out.enumerate_pixels() {
        if contains(x + crop.x, y + crop.y) {
            assert_eq!(p.0, [0, 0, 0, 255]);
        }
    }
}

#[tear_pbt::test(runs = 64)]
fn overlapping_spotlights_dim_only_once(spots: [[u8; 4]; 4]) {
    let mut doc = Document::from_image(RgbaImage::from_pixel(32, 24, Rgba([255; 4])), "Spots");
    let frames = spots.map(rect);
    for f in frames {
        doc.commit(region(Tool::Spotlight, f));
    }
    let out = doc.render().unwrap();
    for (x, y, p) in out.enumerate_pixels() {
        let lit = frames
            .iter()
            .any(|f| (f.x..f.right()).contains(&x) && (f.y..f.bottom()).contains(&y));
        let c = if lit { 255 } else { 255 - crate::effects::DIM };
        assert_eq!(p.0, [c, c, c, 255]);
    }
}
