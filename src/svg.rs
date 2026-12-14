//! SVG renderer: the same floorplan as a standalone SVG document, so
//! the plan can be previewed in a browser or embedded in a page without
//! a CAD viewer. The SVG uses the plan's own units as SVG units and a
//! viewBox covering the plan plus a margin for dimensions and labels.
//!
//! Y grows downwards in SVG, so every Y coordinate is flipped around
//! the bounding box (the drawing looks identical to the DXF, which has
//! Y growing upwards).
//!
//! Text safety mirrors the DXF writer: control characters are replaced
//! with a space and `<`, `>`, `&` are XML-escaped.

use crate::geom;
use crate::plan::{Plan, Swing};

/// Font stack for SVG text. Generic families (`sans-serif` etc.) do NOT
/// resolve in resvg's fontdb on this system (verified: 0 glyphs
/// rendered), so real family names come first — Noto Sans is present on
/// the build machine and on most Linux desktops; DejaVu/Liberation are
/// the usual fallbacks. `sans-serif` stays last for viewers that do
/// resolve generics (browsers do).
pub const FONT_FAMILY: &str = "Noto Sans, DejaVu Sans, Liberation Sans, sans-serif";

fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            c if crate::validate::is_unsafe_text_char(c) => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

fn num(v: f64) -> String {
    if v == 0.0 {
        return "0".to_string();
    }
    let s = format!("{v:.6}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Render the plan as a standalone SVG document. Returns an error only
/// for non-finite geometry (the plan must already have passed validation).
pub fn render_svg(plan: &Plan) -> Result<String, String> {
    let (mut min_x, mut min_y, mut max_x, mut max_y) =
        plan.bounds().unwrap_or((0.0, 0.0, 1000.0, 1000.0));
    // Margin so dimension lines and labels are not clipped.
    let margin = plan.units.annotation_size(600.0);
    // Plan::bounds contains the measured points, not displaced dimensions.
    // Keep ordinary offsets unchanged, but reserve room on the affected
    // sides for longer extension lines and arrowheads. Do not modify the
    // plan bounds used to select which side the CAD dimension belongs on.
    let reserve = plan.units.annotation_size(200.0);
    for dimension in &plan.dimensions {
        if dimension.offset <= margin - reserve {
            continue;
        }
        let (a, b) = geom::dimension_line(plan, dimension);
        for (x, y) in [a, b] {
            min_x = min_x.min(x + margin - reserve);
            min_y = min_y.min(y + margin - reserve);
            max_x = max_x.max(x - margin + reserve);
            max_y = max_y.max(y - margin + reserve);
        }
    }
    // The closed point and the leaf are perpendicular radii. The arc
    // also reaches a cardinal direction iff both dot products with it
    // are nonnegative. Account for these interior extrema on sloped walls.
    let padding = plan.units.annotation_size(100.0);
    for door in &plan.doors {
        let Some(((hx, hy), leaf, closed)) = geom::door_swing(plan, door) else {
            continue;
        };
        let mut include = |x: f64, y: f64| {
            min_x = min_x.min(x + margin - padding);
            min_y = min_y.min(y + margin - padding);
            max_x = max_x.max(x - margin + padding);
            max_y = max_y.max(y - margin + padding);
        };
        include(leaf.0, leaf.1);
        include(closed.0, closed.1);
        for (ux, uy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            let dot = |p: (f64, f64)| (p.0 - hx) * ux + (p.1 - hy) * uy;
            if dot(leaf) >= 0.0 && dot(closed) >= 0.0 {
                include(hx + door.width * ux, hy + door.width * uy);
            }
        }
    }
    let vb_x = min_x - margin;
    let vb_w = (max_x - min_x) + 2.0 * margin;
    let vb_h = (max_y - min_y) + 2.0 * margin;
    // Flip Y: svg_y = (max_y + margin) - plan_y, so the topmost plan
    // point (max_y + margin) maps to SVG y = 0.
    let top = max_y + margin;
    let flip = |y: f64| top - y;
    let vb_min_y = flip(max_y + margin);

    // Stroke widths in plan units, proportional to the drawing so lines
    // stay visible at any plan size (a fixed 2-unit stroke is sub-pixel
    // on a 9,700-unit-wide plan rendered at 1,600 px).
    let sw = (vb_w / 600.0).max(plan.units.annotation_size(8.0));

    let mut s = String::new();
    s.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    s.push_str(&format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{} {} {} {}\" width=\"{}\" height=\"{}\" role=\"img\" aria-label=\"Floorplan: {}\">\n",
        num(vb_x),
        num(vb_min_y),
        num(vb_w),
        num(vb_h),
        num(vb_w * plan.units.mm_per_unit()),
        num(vb_h * plan.units.mm_per_unit()),
        esc(&plan.name)
    ));
    s.push_str(&format!(
        "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"white\"/>\n",
        num(vb_x),
        num(vb_min_y),
        num(vb_w),
        num(vb_h)
    ));

    // Rooms first (under everything else).
    for (ri, room) in plan.rooms.iter().enumerate() {
        let corners = geom::room_corners(plan, ri);
        let pts: Vec<String> = corners
            .iter()
            .map(|(x, y)| format!("{},{}", num(*x), num(flip(*y))))
            .collect();
        s.push_str(&format!(
            "<polygon points=\"{}\" fill=\"none\" stroke=\"#9ca3af\" stroke-width=\"{}\"/>\n",
            pts.join(" "),
            num(sw)
        ));
        let cx = room.x + room.w / 2.0;
        let cy = room.y + room.h / 2.0;
        let text_h = plan.units.room_text_height(room);
        let area_sqm = room.w * room.h / plan.units.sq_units_per_sqm();
        s.push_str(&format!(
            "<text x=\"{}\" y=\"{}\" font-family=\"{}\" font-size=\"{}\" fill=\"#374151\" text-anchor=\"middle\">{}</text>\n",
            num(cx),
            num(flip(cy)),
            FONT_FAMILY,
            num(text_h),
            esc(&room.name)
        ));
        s.push_str(&format!(
            "<text x=\"{}\" y=\"{}\" font-family=\"{}\" font-size=\"{}\" fill=\"#6b7280\" text-anchor=\"middle\">{:.2} m²</text>\n",
            num(cx),
            num(flip(cy - text_h)),
            FONT_FAMILY,
            num(text_h * 0.8),
            area_sqm
        ));
    }

    // Walls: solid pieces as polygons.
    for (wi, wall) in plan.walls.iter().enumerate() {
        for (a, b) in geom::solid_pieces(plan, wi) {
            let rect = geom::wall_piece_rect(plan, wall, a, b);
            let pts: Vec<String> = rect
                .iter()
                .map(|(x, y)| format!("{},{}", num(*x), num(flip(*y))))
                .collect();
            s.push_str(&format!(
                "<polygon points=\"{}\" fill=\"#111827\" stroke=\"none\"/>\n",
                pts.join(" ")
            ));
        }
    }

    // Doors: swing arc + leaf line.
    for door in &plan.doors {
        let Some(wall) = plan.walls.get(door.wall) else {
            continue;
        };
        let (dx, dy) = plan.wall_dir(wall);
        let hinge = (wall.x1 + dx * door.offset, wall.y1 + dy * door.offset);
        if let Some((_, leaf_end, arc_end)) = geom::door_swing(plan, door) {
            // SVG arc: from arc_end (closed) to leaf_end (open), radius =
            // width. Flipping Y reverses the parameter direction;
            // the left swing therefore uses sweep 0, the right swing 1.
            let sweep = match door.swing {
                Swing::Left => 0,
                Swing::Right => 1,
                Swing::None => 0,
            };
            if door.swing != Swing::None {
                s.push_str(&format!(
                    "<path d=\"M {} {} A {} {} 0 0 {} {} {}\" fill=\"none\" stroke=\"#16a34a\" stroke-width=\"{}\"/>\n",
                    num(arc_end.0),
                    num(flip(arc_end.1)),
                    num(door.width),
                    num(door.width),
                    sweep,
                    num(leaf_end.0),
                    num(flip(leaf_end.1)),
                    num(sw * 0.8)
                ));
            }
            s.push_str(&format!(
                "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"#16a34a\" stroke-width=\"{}\"/>\n",
                num(hinge.0),
                num(flip(hinge.1)),
                num(leaf_end.0),
                num(flip(leaf_end.1)),
                num(sw * 0.8)
            ));
        }
    }

    // Windows: two parallel lines inside the opening.
    for win in &plan.windows {
        let Some(wall) = plan.walls.get(win.wall) else {
            continue;
        };
        let (dx, dy) = plan.wall_dir(wall);
        let (px, py) = (-dy, dx);
        let t = wall.thickness / 4.0;
        for side in [1.0, -1.0] {
            let ox = px * t * side;
            let oy = py * t * side;
            let ax = wall.x1 + dx * win.offset + ox;
            let ay = wall.y1 + dy * win.offset + oy;
            let bx = wall.x1 + dx * (win.offset + win.width) + ox;
            let by = wall.y1 + dy * (win.offset + win.width) + oy;
            s.push_str(&format!(
                "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"#2563eb\" stroke-width=\"{}\"/>\n",
                num(ax),
                num(flip(ay)),
                num(bx),
                num(flip(by)),
                num(sw)
            ));
        }
    }

    // Dimensions: extension lines + dimension line + arrow ticks + label.
    for d in &plan.dimensions {
        let (da, db) = geom::dimension_line(plan, d);
        let dist = (d.x2 - d.x1).hypot(d.y2 - d.y1);
        let (dx, dy) = if dist > 0.0 {
            ((d.x2 - d.x1) / dist, (d.y2 - d.y1) / dist)
        } else {
            (0.0, 0.0)
        };
        if d.offset > 0.0 {
            for ((mx, my), (ex, ey)) in [((d.x1, d.y1), da), ((d.x2, d.y2), db)] {
                let ox = ex + (ex - mx) * plan.units.annotation_size(100.0) / d.offset;
                let oy = ey + (ey - my) * plan.units.annotation_size(100.0) / d.offset;
                s.push_str(&format!(
                    "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"#dc2626\" stroke-width=\"{}\"/>\n",
                    num(mx),
                    num(flip(my)),
                    num(ox),
                    num(flip(oy)),
                    num(sw * 0.7)
                ));
            }
        }
        s.push_str(&format!(
            "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"#dc2626\" stroke-width=\"{}\"/>\n",
            num(da.0),
            num(flip(da.1)),
            num(db.0),
            num(flip(db.1)),
            num(sw * 0.7)
        ));
        // Arrow ticks (same 15° V as the DXF writer).
        let arrow = plan.units.annotation_size(150.0);
        let angle = 15f64.to_radians();
        let (ca, sa) = (angle.cos(), angle.sin());
        for (ex, ey, sgn) in [(da.0, da.1, 1.0), (db.0, db.1, -1.0)] {
            let (ox, oy) = (dx * sgn, dy * sgn);
            let (rx1, ry1) = (ox * ca - oy * sa, ox * sa + oy * ca);
            let (rx2, ry2) = (ox * ca + oy * sa, -ox * sa + oy * ca);
            s.push_str(&format!(
                "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"#dc2626\" stroke-width=\"{}\"/>\n",
                num(ex),
                num(flip(ey)),
                num(ex + rx1 * arrow),
                num(flip(ey + ry1 * arrow)),
                num(sw * 0.7)
            ));
            s.push_str(&format!(
                "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"#dc2626\" stroke-width=\"{}\"/>\n",
                num(ex),
                num(flip(ey)),
                num(ex + rx2 * arrow),
                num(flip(ey + ry2 * arrow)),
                num(sw * 0.7)
            ));
        }
        let label = match &d.label {
            Some(l) => l.clone(),
            None => format!("{} {}", crate::dxf::fmt_distance(dist), plan.units.label()),
        };
        let mx = (da.0 + db.0) / 2.0;
        let my = (da.1 + db.1) / 2.0;
        let (px, py) = (-dy, dx);
        // In SVG space the text rotation is negated (Y is flipped).
        let rot = -dy.atan2(dx).to_degrees();
        s.push_str(&format!(
            "<text x=\"{}\" y=\"{}\" font-family=\"{}\" font-size=\"{}\" fill=\"#dc2626\" text-anchor=\"middle\" transform=\"rotate({} {} {})\">{}</text>\n",
            num(mx + px * plan.units.annotation_size(120.0)),
            num(flip(my + py * plan.units.annotation_size(120.0))),
            FONT_FAMILY,
            num(plan.units.annotation_size(180.0)),
            num(rot),
            num(mx + px * plan.units.annotation_size(120.0)),
            num(flip(my + py * plan.units.annotation_size(120.0))),
            esc(&label)
        ));
    }

    s.push_str("</svg>\n");
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::template;

    #[test]
    fn two_bed_svg_is_well_formed_enough() {
        let text = template("two-bed").unwrap();
        let plan: Plan = serde_json::from_str(&text).unwrap();
        let svg = render_svg(&plan).unwrap();
        assert!(svg.starts_with("<?xml"));
        assert!(svg.contains("<svg"));
        assert!(svg.ends_with("</svg>\n"));
        assert!(svg.contains("Living"));
        assert!(svg.contains("Bedroom"));
        // Room names are emitted as proper text elements, not raw markup.
        assert!(svg.contains(">Living</text>"));
        assert!(svg.contains(">Bedroom</text>"));
    }

    #[test]
    fn far_dimension_extends_only_the_affected_side() {
        let mut plan: Plan = serde_json::from_str(
            r#"{"name":"Test","units":"m","rooms":[{"name":"A","x":0,"y":0,"w":3,"h":4}],"dimensions":[{"x1":0,"y1":0,"x2":3,"y2":0,"offset":1.2}]}"#,
        )
        .unwrap();
        let preview = render_svg(&plan).unwrap();
        assert!(preview.contains(r#"viewBox="-0.6 0 4.2 6""#));
        assert!(preview.contains(r#"y2="5.9""#));
        plan.dimensions[0].offset = 0.4;
        assert!(render_svg(&plan)
            .unwrap()
            .contains(r#"viewBox="-0.6 0 4.2 5.2""#));
    }

    #[test]
    fn exterior_door_leaf_is_visible_without_expanding_inward_swing() {
        let mut plan: Plan = serde_json::from_str(
            r#"{"name":"Studio","units":"mm","rooms":[{"name":"Room","x":0,"y":0,"w":4000,"h":3200}],"walls":[{"x1":0,"y1":0,"x2":4000,"y2":0,"thickness":180}],"doors":[{"wall":0,"offset":1000,"width":900,"swing":"right"}]}"#,
        )
        .unwrap();
        let svg = render_svg(&plan).unwrap();
        assert!(svg.contains(r#"viewBox="-600 0 5200 4800""#));
        plan.doors[0].swing = Swing::Left;
        assert!(render_svg(&plan)
            .unwrap()
            .contains(r#"viewBox="-600 0 5200 4400""#));
    }

    #[test]
    fn diagonal_door_includes_cardinal_extremum() {
        // 3:4:5 diagonal, hinge 3000,4000. Arc reaches x=6000,
        // not just x=5400 (the maximum of the two endpoint x values).
        let plan: Plan = serde_json::from_str(
            r#"{"name":"Diagonal","units":"mm","walls":[{"x1":0,"y1":0,"x2":4800,"y2":6400,"thickness":180}],"doors":[{"wall":0,"offset":5000,"width":3000,"swing":"right"}]}"#,
        )
        .unwrap();
        assert!(render_svg(&plan)
            .unwrap()
            .contains(r#"viewBox="-600 0 6700 7600""#));
    }

    #[test]
    fn esc_handles_xml() {
        assert_eq!(esc("a<b>&\"c"), "a&lt;b&gt;&amp;&quot;c");
        assert_eq!(esc("x\ty"), "x y");
        // Cf characters are stripped too (audit F-low).
        assert_eq!(esc("A\u{202E}B"), "A B");
    }
}
