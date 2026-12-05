//! Geometry shared by the DXF writer, the SVG renderer and the room
//! report: wall opening intervals (doors/windows cut gaps in walls),
//! solid wall pieces, and the wall rectangle outline.
//!
//! A wall is a segment with a thickness. Doors and windows sit on a wall
//! at an offset measured from the wall's start point. The wall is drawn
//! as the solid pieces between the openings; each solid piece is a
//! rectangle (the wall outline) whose long axis follows the wall.

use crate::plan::{Door, Plan, Wall};

/// One opening (door or window) on a wall, as an interval along the wall.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Opening {
    /// Start offset along the wall, in plan units.
    pub start: f64,
    /// End offset along the wall, in plan units.
    pub end: f64,
    /// True for a door, false for a window.
    pub is_door: bool,
    /// Index into `Plan.doors` / `Plan.windows`.
    pub index: usize,
}

/// All openings on wall `wall_idx`, sorted by start offset.
pub fn openings_on_wall(plan: &Plan, wall_idx: usize) -> Vec<Opening> {
    let mut out: Vec<Opening> = Vec::new();
    for (i, d) in plan.doors.iter().enumerate() {
        if d.wall == wall_idx {
            out.push(Opening {
                start: d.offset,
                end: d.offset + d.width,
                is_door: true,
                index: i,
            });
        }
    }
    for (i, w) in plan.windows.iter().enumerate() {
        if w.wall == wall_idx {
            out.push(Opening {
                start: w.offset,
                end: w.offset + w.width,
                is_door: false,
                index: i,
            });
        }
    }
    out.sort_by(|a, b| {
        a.start
            .partial_cmp(&b.start)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    out
}

/// Solid pieces of a wall: the intervals between the openings, as
/// (start, end) offsets along the wall. Assumes the openings were
/// validated (inside the wall, non-overlapping); clamps defensively.
pub fn solid_pieces(plan: &Plan, wall_idx: usize) -> Vec<(f64, f64)> {
    let wall = &plan.walls[wall_idx];
    let len = plan.wall_len(wall);
    let mut pieces = Vec::new();
    let mut cursor = 0.0f64;
    for op in openings_on_wall(plan, wall_idx) {
        let s = op.start.clamp(0.0, len);
        let e = op.end.clamp(0.0, len);
        if s > cursor {
            pieces.push((cursor, s));
        }
        if e > cursor {
            cursor = e;
        }
    }
    if cursor < len {
        pieces.push((cursor, len));
    }
    pieces
}

/// The four corners of the rectangle covering a wall piece, in plan
/// coordinates: (start, end) offsets along the wall, thickness `t`
/// centred on the wall line.
pub fn wall_piece_rect(plan: &Plan, wall: &Wall, start: f64, end: f64) -> [(f64, f64); 4] {
    let (dx, dy) = plan.wall_dir(wall);
    let t = wall.thickness / 2.0;
    // Perpendicular: (-dy, dx).
    let (px, py) = (-dy, dx);
    let ax = wall.x1 + dx * start;
    let ay = wall.y1 + dy * start;
    let bx = wall.x1 + dx * end;
    let by = wall.y1 + dy * end;
    [
        (ax + px * t, ay + py * t),
        (bx + px * t, by + py * t),
        (bx - px * t, by - py * t),
        (ax - px * t, ay - py * t),
    ]
}

/// Hinge point and leaf end for a door swing, in plan coordinates.
/// The hinge sits at the opening's start end on the wall line; the leaf
/// swings 90° to the side given by `swing` (left = +perpendicular).
/// Returns None when the swing is `None`.
pub fn door_swing(plan: &Plan, door: &Door) -> Option<((f64, f64), (f64, f64), (f64, f64))> {
    use crate::plan::Swing;
    let wall = plan.walls.get(door.wall)?;
    let (dx, dy) = plan.wall_dir(wall);
    let (px, py) = (-dy, dx);
    let hinge = (wall.x1 + dx * door.offset, wall.y1 + dy * door.offset);
    let (side, leaf_dir) = match door.swing {
        Swing::Left => (1.0, (px, py)),
        Swing::Right => (-1.0, (-px, -py)),
        Swing::None => return None,
    };
    let _ = side;
    // Leaf end: hinge + leaf direction * width (leaf stands perpendicular
    // to the wall when open).
    let leaf_end = (
        hinge.0 + leaf_dir.0 * door.width,
        hinge.1 + leaf_dir.1 * door.width,
    );
    // Arc end: hinge + wall direction * width (leaf closed position).
    let arc_end = (hinge.0 + dx * door.width, hinge.1 + dy * door.width);
    Some((hinge, leaf_end, arc_end))
}

/// Rectangle corners of a room, in plan coordinates.
pub fn room_corners(plan: &Plan, room_idx: usize) -> [(f64, f64); 4] {
    let _ = plan;
    let r = &plan.rooms[room_idx];
    [
        (r.x, r.y),
        (r.x + r.w, r.y),
        (r.x + r.w, r.y + r.h),
        (r.x, r.y + r.h),
    ]
}

/// Dimension-line endpoints for a dimension: the measured segment shifted
/// `offset` plan units along the perpendicular, on the side farthest from
/// the plan's bounding-box centre. Returns (dim_start, dim_end).
pub fn dimension_line(plan: &Plan, d: &crate::plan::Dimension) -> ((f64, f64), (f64, f64)) {
    let dx = d.x2 - d.x1;
    let dy = d.y2 - d.y1;
    let len = dx.hypot(dy);
    if len == 0.0 || !len.is_finite() {
        return ((d.x1, d.y1), (d.x2, d.y2));
    }
    let (ux, uy) = (dx / len, dy / len);
    // Left-hand perpendicular.
    let (px, py) = (-uy, ux);
    // Which side is farther from the plan centre?
    let (cx, cy) = match plan.bounds() {
        Some((min_x, min_y, max_x, max_y)) => ((min_x + max_x) / 2.0, (min_y + max_y) / 2.0),
        None => (0.0, 0.0),
    };
    let mx = (d.x1 + d.x2) / 2.0;
    let my = (d.y1 + d.y2) / 2.0;
    // Vector from segment midpoint to plan centre, dotted with the
    // perpendicular: positive means the centre is on the +perp side, so
    // the dimension line goes on the -perp side.
    let to_centre = (cx - mx) * px + (cy - my) * py;
    let sign = if to_centre >= 0.0 { -1.0 } else { 1.0 };
    let ox = px * sign * d.offset;
    let oy = py * sign * d.offset;
    ((d.x1 + ox, d.y1 + oy), (d.x2 + ox, d.y2 + oy))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::{Dimension, Plan, Room, Swing, Units, Wall, Window};

    fn sample() -> Plan {
        Plan {
            name: "T".to_string(),
            units: Units::Mm,
            rooms: vec![Room {
                name: "A".to_string(),
                x: 0.0,
                y: 0.0,
                w: 5000.0,
                h: 4000.0,
            }],
            walls: vec![
                Wall {
                    x1: 0.0,
                    y1: 0.0,
                    x2: 5000.0,
                    y2: 0.0,
                    thickness: 200.0,
                },
                Wall {
                    x1: 5000.0,
                    y1: 0.0,
                    x2: 5000.0,
                    y2: 4000.0,
                    thickness: 200.0,
                },
            ],
            doors: vec![Door {
                wall: 0,
                offset: 1000.0,
                width: 900.0,
                swing: Swing::Left,
            }],
            windows: vec![Window {
                wall: 0,
                offset: 3000.0,
                width: 1200.0,
            }],
            dimensions: vec![Dimension {
                x1: 0.0,
                y1: 0.0,
                x2: 5000.0,
                y2: 0.0,
                offset: 400.0,
                label: None,
            }],
        }
    }

    #[test]
    fn solid_pieces_split_around_openings() {
        let plan = sample();
        let pieces = solid_pieces(&plan, 0);
        assert_eq!(
            pieces,
            vec![(0.0, 1000.0), (1900.0, 3000.0), (4200.0, 5000.0)]
        );
        assert_eq!(solid_pieces(&plan, 1), vec![(0.0, 4000.0)]);
    }

    #[test]
    fn wall_piece_rect_is_centred() {
        let plan = sample();
        let rect = wall_piece_rect(&plan, &plan.walls[0], 0.0, 1000.0);
        // Wall along +x at y=0, thickness 200: corners at y=±100.
        assert_eq!(rect[0], (0.0, 100.0));
        assert_eq!(rect[1], (1000.0, 100.0));
        assert_eq!(rect[2], (1000.0, -100.0));
        assert_eq!(rect[3], (0.0, -100.0));
    }

    #[test]
    fn door_swing_geometry() {
        let plan = sample();
        let (hinge, leaf_end, arc_end) = door_swing(&plan, &plan.doors[0]).unwrap();
        assert_eq!(hinge, (1000.0, 0.0));
        // Left swing: leaf stands at +perpendicular (0, +900).
        assert_eq!(leaf_end, (1000.0, 900.0));
        assert_eq!(arc_end, (1900.0, 0.0));
    }

    #[test]
    fn dimension_line_goes_outward() {
        let plan = sample();
        // Bottom edge measured left-to-right; plan centre is above it, so
        // the dimension line goes below (y = -400).
        let (a, b) = dimension_line(&plan, &plan.dimensions[0]);
        assert_eq!(a, (0.0, -400.0));
        assert_eq!(b, (5000.0, -400.0));
    }
}
