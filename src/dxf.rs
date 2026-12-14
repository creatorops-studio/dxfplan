//! DXF R12 (AC1009) writer and a minimal R12 reader.
//!
//! The writer emits a plain ASCII DXF file any CAD viewer can open
//! (AutoCAD, LibreCAD, LibreOffice Draw, QCAD): HEADER with `$ACADVER`,
//! `$INSUNITS` and `$DWGCODEPAGE` (UTF-8), TABLES (layers, line types,
//! text style), an empty BLOCKS section, and ENTITIES.
//!
//! Entities, by layer:
//! - `WALLS` — each solid wall piece as a rectangle of 4 LINEs.
//! - `DOORS` — swing ARC (90°) + leaf LINE for each door.
//! - `WINDOWS` — two parallel LINEs inside each window opening.
//! - `ROOMS` — room outline (4 LINEs) + name TEXT + area TEXT.
//! - `DIMS` — dimension line + extension lines + arrow ticks + label TEXT.
//!
//! The reader is only for tests and the `dxfplan benchmark` self-check:
//! it counts entities per type and verifies the file round-trips. It is
//! NOT a general DXF parser — DXF reading is intentionally out of scope
//! for this tool (DXF only as an *output* format).
//!
//! Text safety: control characters are replaced with a space, and `%`
//! is written as the full-width percent sign `％` (U+FF05) so a room
//! name can never accidentally trigger DXF's `%%c`/`%%d`/`%%p`/`%%u`/
//! `%%o` control sequences. Non-ASCII text is written as UTF-8 and the
//! header declares `$DWGCODEPAGE` UTF-8.

use crate::geom;
use crate::plan::{Plan, Swing};

/// Format a coordinate: up to 6 decimals, trailing zeros trimmed, never
/// scientific notation (some old readers choke on `1e3`). Refuses
/// non-finite numbers — the caller must validate first; this is the
/// last line of defence and it fails loudly instead of writing garbage.
pub fn fmt_num(v: f64) -> Result<String, String> {
    if !v.is_finite() {
        return Err("non-finite coordinate — refusing to write DXF".to_string());
    }
    if v == 0.0 {
        return Ok("0".to_string());
    }
    let s = format!("{v:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    Ok(s.to_string())
}

/// Make text safe for a DXF TEXT entity.
pub fn dxf_text(s: &str) -> String {
    s.chars()
        .map(|c| {
            if crate::validate::is_unsafe_text_char(c) {
                ' '
            } else if c == '%' {
                '\u{FF05}'
            } else {
                c
            }
        })
        .collect()
}

/// Format a measured distance for a dimension label: whole numbers
/// without decimals, otherwise up to 2 decimals.
pub fn fmt_distance(v: f64) -> String {
    if v == v.trunc() && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        let s = format!("{v:.2}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

struct W {
    out: String,
}

impl W {
    fn pair(&mut self, code: &str, value: &str) {
        self.out.push_str(code);
        self.out.push('\n');
        self.out.push_str(value);
        self.out.push('\n');
    }

    fn pair_num(&mut self, code: &str, v: f64) -> Result<(), String> {
        let s = fmt_num(v)?;
        self.pair(code, &s);
        Ok(())
    }

    fn line(&mut self, layer: &str, x1: f64, y1: f64, x2: f64, y2: f64) -> Result<(), String> {
        self.pair("  0", "LINE");
        self.pair("  8", layer);
        self.pair_num(" 10", x1)?;
        self.pair_num(" 20", y1)?;
        self.pair(" 30", "0");
        self.pair_num(" 11", x2)?;
        self.pair_num(" 21", y2)?;
        self.pair(" 31", "0");
        Ok(())
    }

    fn arc(
        &mut self,
        layer: &str,
        cx: f64,
        cy: f64,
        r: f64,
        start_deg: f64,
        end_deg: f64,
    ) -> Result<(), String> {
        self.pair("  0", "ARC");
        self.pair("  8", layer);
        self.pair_num(" 10", cx)?;
        self.pair_num(" 20", cy)?;
        self.pair(" 30", "0");
        self.pair_num(" 40", r)?;
        self.pair_num(" 50", start_deg)?;
        self.pair_num(" 51", end_deg)?;
        Ok(())
    }

    fn text(
        &mut self,
        layer: &str,
        x: f64,
        y: f64,
        height: f64,
        rotation_deg: f64,
        s: &str,
    ) -> Result<(), String> {
        self.pair("  0", "TEXT");
        self.pair("  8", layer);
        self.pair_num(" 10", x)?;
        self.pair_num(" 20", y)?;
        self.pair(" 30", "0");
        self.pair_num(" 40", height)?;
        self.pair("  1", &dxf_text(s));
        self.pair_num(" 50", rotation_deg)?;
        self.pair("  7", "STANDARD");
        Ok(())
    }
}

/// Write the whole plan as a DXF R12 document. The plan must already
/// have passed `validate` — this function still refuses non-finite
/// numbers and out-of-range values at the point of writing.
pub fn write_dxf(plan: &Plan) -> Result<String, String> {
    let mut w = W { out: String::new() };

    // ---- HEADER -------------------------------------------------------
    w.pair("  0", "SECTION");
    w.pair("  2", "HEADER");
    w.pair("  9", "$ACADVER");
    w.pair("  1", "AC1009");
    w.pair("  9", "$DWGCODEPAGE");
    w.pair("  3", "UTF-8");
    w.pair("  9", "$INSUNITS");
    w.pair(" 70", &plan.units.insunits().to_string());
    if let Some((min_x, min_y, max_x, max_y)) = plan.bounds() {
        w.pair("  9", "$EXTMIN");
        w.pair_num(" 10", min_x)?;
        w.pair_num(" 20", min_y)?;
        w.pair(" 30", "0");
        w.pair("  9", "$EXTMAX");
        w.pair_num(" 10", max_x)?;
        w.pair_num(" 20", max_y)?;
        w.pair(" 30", "0");
    }
    w.pair("  0", "ENDSEC");

    // ---- TABLES -------------------------------------------------------
    w.pair("  0", "SECTION");
    w.pair("  2", "TABLES");
    // VPORT
    w.pair("  0", "TABLE");
    w.pair("  2", "VPORT");
    w.pair(" 70", "1");
    w.pair("  0", "VPORT");
    w.pair("  2", "*ACTIVE");
    w.pair(" 70", "0");
    w.pair(" 10", "0");
    w.pair(" 20", "0");
    w.pair(" 11", "1");
    w.pair(" 21", "1");
    w.pair(" 12", "0");
    w.pair(" 22", "0");
    w.pair(" 13", "0");
    w.pair(" 23", "0");
    w.pair(" 14", "1");
    w.pair(" 24", "1");
    w.pair(" 15", "0");
    w.pair(" 25", "0");
    w.pair(" 16", "0");
    w.pair(" 26", "0");
    w.pair(" 36", "1");
    w.pair(" 17", "0");
    w.pair(" 27", "0");
    w.pair(" 37", "0");
    w.pair(" 40", "0");
    w.pair(" 41", "1");
    w.pair(" 42", "50");
    w.pair(" 43", "0");
    w.pair(" 44", "0");
    w.pair(" 50", "0");
    w.pair(" 51", "0");
    w.pair(" 71", "0");
    w.pair(" 72", "100");
    w.pair(" 73", "1");
    w.pair(" 74", "3");
    w.pair(" 75", "0");
    w.pair(" 76", "0");
    w.pair(" 77", "0");
    w.pair(" 78", "0");
    w.pair("  0", "ENDTAB");
    // LTYPE
    w.pair("  0", "TABLE");
    w.pair("  2", "LTYPE");
    w.pair(" 70", "2");
    w.pair("  0", "LTYPE");
    w.pair("  2", "CONTINUOUS");
    w.pair(" 70", "0");
    w.pair("  3", "Solid line");
    w.pair(" 72", "65");
    w.pair(" 73", "0");
    w.pair(" 40", "0");
    w.pair("  0", "LTYPE");
    w.pair("  2", "DASHED");
    w.pair(" 70", "0");
    w.pair("  3", "Dashed line");
    w.pair(" 72", "65");
    w.pair(" 73", "2");
    w.pair(" 40", "0.5");
    w.pair(" 49", "0.25");
    w.pair(" 49", "-0.25");
    w.pair("  0", "ENDTAB");
    // LAYER
    let layers = ["0", "WALLS", "DOORS", "WINDOWS", "ROOMS", "DIMS"];
    w.pair("  0", "TABLE");
    w.pair("  2", "LAYER");
    w.pair(" 70", &layers.len().to_string());
    for name in layers.iter() {
        w.pair("  0", "LAYER");
        w.pair("  2", name);
        w.pair(" 70", "0");
        // Colour: 7 (white/black) for layer 0, then distinct ACI colours.
        let colour = match *name {
            "0" => 7,
            "WALLS" => 7,
            "DOORS" => 3,
            "WINDOWS" => 5,
            "ROOMS" => 8,
            "DIMS" => 1,
            _ => 7,
        };
        w.pair(" 62", &colour.to_string());
        w.pair("  6", "CONTINUOUS");
    }
    w.pair("  0", "ENDTAB");
    // STYLE
    w.pair("  0", "TABLE");
    w.pair("  2", "STYLE");
    w.pair(" 70", "1");
    w.pair("  0", "STYLE");
    w.pair("  2", "STANDARD");
    w.pair(" 70", "0");
    w.pair(" 40", "0");
    w.pair(" 41", "1");
    w.pair(" 50", "0");
    w.pair(" 71", "0");
    w.pair(" 42", "0.2");
    w.pair("  3", "txt");
    w.pair("  4", "");
    w.pair("  0", "ENDTAB");
    w.pair("  0", "ENDSEC");

    // ---- BLOCKS (empty — R12 readers expect the section to exist) ----
    w.pair("  0", "SECTION");
    w.pair("  2", "BLOCKS");
    w.pair("  0", "ENDSEC");

    // ---- ENTITIES -----------------------------------------------------
    w.pair("  0", "SECTION");
    w.pair("  2", "ENTITIES");

    // Walls: solid pieces as rectangles.
    for (wi, wall) in plan.walls.iter().enumerate() {
        for (s, e) in geom::solid_pieces(plan, wi) {
            let rect = geom::wall_piece_rect(plan, wall, s, e);
            for i in 0..4 {
                let a = rect[i];
                let b = rect[(i + 1) % 4];
                w.line("WALLS", a.0, a.1, b.0, b.1)?;
            }
        }
    }

    // Doors: swing arc + leaf line.
    for door in &plan.doors {
        let Some(wall) = plan.walls.get(door.wall) else {
            continue;
        };
        let (dx, dy) = plan.wall_dir(wall);
        let theta = dy.atan2(dx).to_degrees();
        let hinge = (wall.x1 + dx * door.offset, wall.y1 + dy * door.offset);
        match door.swing {
            Swing::Left => {
                w.arc("DOORS", hinge.0, hinge.1, door.width, theta, theta + 90.0)?;
            }
            Swing::Right => {
                w.arc("DOORS", hinge.0, hinge.1, door.width, theta - 90.0, theta)?;
            }
            Swing::None => {}
        }
        if let Some((_, leaf_end, _)) = geom::door_swing(plan, door) {
            w.line("DOORS", hinge.0, hinge.1, leaf_end.0, leaf_end.1)?;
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
            w.line("WINDOWS", ax, ay, bx, by)?;
        }
    }

    // Rooms: outline + name + area.
    for (ri, room) in plan.rooms.iter().enumerate() {
        let corners = geom::room_corners(plan, ri);
        for i in 0..4 {
            let a = corners[i];
            let b = corners[(i + 1) % 4];
            w.line("ROOMS", a.0, a.1, b.0, b.1)?;
        }
        let cx = room.x + room.w / 2.0;
        let cy = room.y + room.h / 2.0;
        let text_h = plan.units.room_text_height(room);
        w.text(
            "ROOMS",
            cx - room.w / 4.0,
            cy + text_h / 2.0,
            text_h,
            0.0,
            &room.name,
        )?;
        let area_sqm = room.w * room.h / plan.units.sq_units_per_sqm();
        let area_label = format!("{:.2} m²", area_sqm);
        w.text(
            "ROOMS",
            cx - room.w / 4.0,
            cy - text_h,
            text_h * 0.8,
            0.0,
            &area_label,
        )?;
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
        // Extension lines: from each measured point to the dimension line,
        // overshooting 100 mm past it. Skipped when the offset is 0
        // (the dimension line already sits on the measured points).
        if d.offset > 0.0 {
            for ((mx, my), (ex, ey)) in [((d.x1, d.y1), da), ((d.x2, d.y2), db)] {
                let ox = ex + (ex - mx) * plan.units.annotation_size(100.0) / d.offset;
                let oy = ey + (ey - my) * plan.units.annotation_size(100.0) / d.offset;
                w.line("DIMS", mx, my, ox, oy)?;
            }
        }
        // Dimension line.
        w.line("DIMS", da.0, da.1, db.0, db.1)?;
        // Arrow ticks: small V at each end, 150 mm long, 15° off the line.
        let arrow = plan.units.annotation_size(150.0);
        let angle = 15f64.to_radians();
        let (ca, sa) = (angle.cos(), angle.sin());
        for (ex, ey, sgn) in [(da.0, da.1, 1.0), (db.0, db.1, -1.0)] {
            // Direction along the dimension line pointing outward from the
            // measured span: at `da` it is -dir, at `db` it is +dir.
            let (ox, oy) = (dx * sgn, dy * sgn);
            // Rotate the outward direction by ±15°.
            let (rx1, ry1) = (ox * ca - oy * sa, ox * sa + oy * ca);
            let (rx2, ry2) = (ox * ca + oy * sa, -ox * sa + oy * ca);
            w.line("DIMS", ex, ey, ex + rx1 * arrow, ey + ry1 * arrow)?;
            w.line("DIMS", ex, ey, ex + rx2 * arrow, ey + ry2 * arrow)?;
        }
        // Label, centred on the dimension line, rotated with it.
        let label = match &d.label {
            Some(l) => l.clone(),
            None => format!("{} {}", fmt_distance(dist), plan.units.label()),
        };
        let mx = (da.0 + db.0) / 2.0;
        let my = (da.1 + db.1) / 2.0;
        let rot = dy.atan2(dx).to_degrees();
        // Keep the label upright: flip when the line runs right-to-left.
        let rot = if rot > 90.0 {
            rot - 180.0
        } else if rot < -90.0 {
            rot + 180.0
        } else {
            rot
        };
        // Offset the label a little past the line so it does not sit on it.
        let (px, py) = (-dy, dx);
        let lx = mx + px * plan.units.annotation_size(120.0);
        let ly = my + py * plan.units.annotation_size(120.0);
        w.text(
            "DIMS",
            lx,
            ly,
            plan.units.annotation_size(180.0),
            rot,
            &label,
        )?;
    }

    w.pair("  0", "ENDSEC");
    w.pair("  0", "EOF");
    Ok(w.out)
}

// ---------------------------------------------------------------------
// Minimal R12 reader (tests / benchmark self-check only)
// ---------------------------------------------------------------------

/// Entity counts found by the minimal reader.
#[cfg(test)]
#[derive(Debug, Default, PartialEq, Eq)]
pub struct DxfStats {
    pub lines: usize,
    pub arcs: usize,
    pub texts: usize,
    pub layers: Vec<String>,
    pub insunits: Option<i64>,
}

/// Parse the group-code pairs of a DXF document and count entities.
/// Returns an error on malformed group codes (odd line count, non-numeric
/// code). This is a test helper, not a production parser.
#[cfg(test)]
pub fn read_dxf_stats(text: &str) -> Result<DxfStats, String> {
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() % 2 != 0 {
        return Err("DXF has an odd number of lines — group codes must pair".to_string());
    }
    let mut stats = DxfStats::default();
    let mut in_entities = false;
    let mut saw_insunits_var = false;
    let mut i = 0;
    while i + 1 < lines.len() {
        let code = lines[i].trim();
        let value = lines[i + 1];
        i += 2;
        let code_n: i32 = code
            .parse()
            .map_err(|_| format!("bad group code: {code:?}"))?;
        if code_n == 0 {
            match value {
                "SECTION" => {}
                "ENDSEC" | "EOF" => in_entities = false,
                "LINE" if in_entities => stats.lines += 1,
                "ARC" if in_entities => stats.arcs += 1,
                "TEXT" if in_entities => stats.texts += 1,
                _ => {}
            }
        } else if code_n == 2 {
            if value == "ENTITIES" {
                in_entities = true;
            }
        } else if code_n == 8 && in_entities {
            if !stats.layers.contains(&value.to_string()) {
                stats.layers.push(value.to_string());
            }
        } else if code_n == 9 {
            saw_insunits_var = value == "$INSUNITS";
        } else if code_n == 70 && saw_insunits_var {
            stats.insunits = value.parse::<i64>().ok();
            saw_insunits_var = false;
        }
    }
    Ok(stats)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::{Plan, template};

    fn two_bed() -> Plan {
        let text = template("two-bed").unwrap();
        serde_json::from_str(&text).unwrap()
    }

    #[test]
    fn fmt_num_never_uses_exponent() {
        assert_eq!(fmt_num(0.0).unwrap(), "0");
        assert_eq!(fmt_num(8500.0).unwrap(), "8500");
        assert_eq!(fmt_num(0.5).unwrap(), "0.5");
        assert_eq!(fmt_num(-400.25).unwrap(), "-400.25");
        assert!(!fmt_num(1e20).unwrap().contains('e'));
        assert!(fmt_num(f64::NAN).is_err());
        assert!(fmt_num(f64::INFINITY).is_err());
    }

    #[test]
    fn dxf_text_neutralises_control_sequences() {
        assert_eq!(dxf_text("50%%c"), "50％％c");
        assert_eq!(dxf_text("a\tb"), "a b");
        assert_eq!(dxf_text("Phòng ngủ"), "Phòng ngủ");
        // Cf characters are stripped too (audit F-low).
        assert_eq!(dxf_text("A\u{202E}B"), "A B");
        assert_eq!(dxf_text("A\u{200B}B"), "A B");
    }

    #[test]
    fn two_bed_round_trips_through_reader() {
        let plan = two_bed();
        assert_eq!(crate::validate::validate(&plan).summary.errors, 0);
        let dxf = write_dxf(&plan).unwrap();
        assert!(dxf.contains("AC1009"));
        assert!(dxf.contains("UTF-8"));
        let stats = read_dxf_stats(&dxf).unwrap();
        assert_eq!(stats.insunits, Some(4));
        // Walls: 5 walls, pieces = 2+1+3+2+2 = 10 rects × 4 lines = 40.
        // Doors: 2 leaves = 2 lines; arcs = 2. Windows: 3 × 2 = 6 lines.
        // Rooms: 2 × 4 = 8 lines + 4 texts. Dims: 2 × (2 ext + 1 line + 4
        // arrow ticks) = 14 lines + 2 texts.
        assert_eq!(stats.lines, 40 + 2 + 6 + 8 + 14);
        assert_eq!(stats.arcs, 2);
        assert_eq!(stats.texts, 6);
        assert_eq!(stats.layers.len(), 5);
    }

    #[test]
    fn reader_rejects_malformed_input() {
        assert!(read_dxf_stats("  0\nLINE\n  8").is_err());
        assert!(read_dxf_stats("xx\nLINE\n").is_err());
    }
}
