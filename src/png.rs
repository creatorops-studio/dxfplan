//! PNG export: rasterise the SVG with resvg (pure Rust, no system
//! browser or headless Chromium — the whole tool stays offline and
//! self-contained). System fonts are loaded so room labels render with a
//! real font instead of falling back to nothing.
//!
//! The output is capped at 8192 px on the long side: the SVG viewBox is
//! in plan units (millimetres), so an unbounded scale would allocate an
//! unbounded pixmap. `render_png` refuses to allocate more than that.

use resvg::tiny_skia::Pixmap;
use resvg::usvg::{Options, Tree};

/// Largest allowed PNG side, in pixels.
pub const MAX_PNG_SIDE: u32 = 8192;

/// Target long side for the default render, in pixels.
pub const TARGET_LONG_SIDE: f32 = 1600.0;

/// Rasterise an SVG document (as produced by `crate::svg::render_svg`)
/// to a pixmap. Shared by `render_png` and the text-rendering test.
pub fn render_pixmap(svg: &str) -> Result<Pixmap, String> {
    let mut opt = Options::default();
    opt.fontdb_mut().load_system_fonts();
    let tree =
        Tree::from_str(svg, &opt).map_err(|e| format!("cannot parse SVG for PNG export: {e}"))?;
    let size = tree.size();
    if !size.width().is_finite()
        || !size.height().is_finite()
        || size.width() <= 0.0
        || size.height() <= 0.0
    {
        return Err("SVG has no usable size".to_string());
    }
    let scale = TARGET_LONG_SIDE / size.width().max(size.height());
    let w = (size.width() * scale).ceil() as u32;
    let h = (size.height() * scale).ceil() as u32;
    if w == 0 || h == 0 || w > MAX_PNG_SIDE || h > MAX_PNG_SIDE {
        return Err(format!(
            "PNG would be {w}×{h} px (max side {MAX_PNG_SIDE}) — plan is too large to rasterise"
        ));
    }
    let mut pixmap = Pixmap::new(w, h).ok_or_else(|| "cannot allocate PNG pixmap".to_string())?;
    // Fill white first: w/h are ceiled, so the scaled viewBox can end
    // a fraction of a pixel short of the pixmap edge — without the fill
    // those edge pixels stay transparent (viewers show them as black).
    pixmap.fill(resvg::tiny_skia::Color::WHITE);
    let transform = resvg::tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    Ok(pixmap)
}

/// Rasterise an SVG document to PNG bytes.
pub fn render_png(svg: &str) -> Result<Vec<u8>, String> {
    let pixmap = render_pixmap(svg)?;
    pixmap
        .encode_png()
        .map_err(|e| format!("cannot encode PNG: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::template;
    use crate::svg::render_svg;

    #[test]
    fn two_bed_renders_to_png() {
        let text = template("two-bed").unwrap();
        let plan: crate::plan::Plan = serde_json::from_str(&text).unwrap();
        let svg = render_svg(&plan).unwrap();
        let png = render_png(&svg).unwrap();
        // PNG signature.
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert!(png.len() > 1000);
    }

    #[test]
    fn background_covers_the_whole_viewbox() {
        // Regression test: the white background rect used to start at
        // x=0 while the viewBox starts at x=-600, leaving a transparent
        // strip on the left that viewers show as black. All four corners
        // of the pixmap must be opaque white.
        let text = template("two-bed").unwrap();
        let plan: crate::plan::Plan = serde_json::from_str(&text).unwrap();
        let svg = render_svg(&plan).unwrap();
        let pixmap = render_pixmap(&svg).unwrap();
        let (w, h) = (pixmap.width() as usize, pixmap.height() as usize);
        let data = pixmap.data();
        for (x, y) in [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)] {
            let p = &data[(y * w + x) * 4..(y * w + x) * 4 + 4];
            assert_eq!(
                p,
                [255, 255, 255, 255],
                "corner ({x}, {y}) is not opaque white: {p:?}"
            );
        }
    }

    #[test]
    fn room_labels_actually_render_as_text() {
        // Regression test for the generic-font trap: resvg's fontdb does
        // NOT resolve `sans-serif`/`serif`/`monospace` on this system
        // (0 glyphs rendered), so the SVG must name real families. The
        // room labels are fill #374151 (55, 65, 81) — count pixels close
        // to that colour; anti-aliased glyph interiors are exact.
        let text = template("two-bed").unwrap();
        let plan: crate::plan::Plan = serde_json::from_str(&text).unwrap();
        let svg = render_svg(&plan).unwrap();
        let pixmap = render_pixmap(&svg).unwrap();
        let label_pixels = pixmap
            .data()
            .chunks_exact(4)
            .filter(|p| {
                (p[0] as i32 - 55).abs() <= 2
                    && (p[1] as i32 - 65).abs() <= 2
                    && (p[2] as i32 - 81).abs() <= 2
            })
            .count();
        assert!(
            label_pixels > 200,
            "room-label text did not render (only {label_pixels} pixels of #374151)"
        );
    }
}
