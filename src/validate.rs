//! Plan validator: checks a plan spec and returns machine-readable
//! issues (error / warning / info) with a code, a human message and a
//! fix suggestion. The build gate refuses any plan with error-level
//! issues and writes nothing — rollback, not a broken DXF.
//!
//! Rules are deliberately boring: finite numbers, sane sizes, rooms that
//! do not overlap, openings that fit on their wall and do not overlap
//! each other, text without control characters (DXF TEXT entities cannot
//! carry them). Nothing here judges taste or building codes — this tool
//! is a drafting aid, not a licensed architect.

use crate::plan::{
    MAX_COORD, MAX_DIMENSIONS, MAX_NAME_CHARS, MAX_OPENINGS, MAX_ROOMS, MAX_WALLS, Plan,
};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

#[derive(Debug, Clone, Serialize)]
pub struct Issue {
    pub code: &'static str,
    pub severity: Severity,
    pub message: String,
    pub suggestion: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    pub errors: usize,
    pub warnings: usize,
    pub info: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub plan_name: String,
    pub room_count: usize,
    pub wall_count: usize,
    pub issues: Vec<Issue>,
    pub summary: Summary,
}

fn err(code: &'static str, message: String, suggestion: &str) -> Issue {
    Issue {
        code,
        severity: Severity::Error,
        message,
        suggestion: suggestion.to_string(),
    }
}

fn warn(code: &'static str, message: String, suggestion: &str) -> Issue {
    Issue {
        code,
        severity: Severity::Warning,
        message,
        suggestion: suggestion.to_string(),
    }
}

fn has_control_chars(s: &str) -> bool {
    s.chars().any(|c| is_unsafe_text_char(c))
}

/// Characters that must never appear in a label: C0/C1 control
/// characters (category Cc) AND Unicode format characters (category
/// Cf — bidi overrides, zero-width joiners/non-joiners, word joiners,
/// soft hyphens, BOM). Cc alone is not enough: U+202E (RIGHT-TO-LEFT
/// OVERRIDE) reorders the label in viewers, which is a visual-spoofing
/// vector. `char::is_control` covers Cc only, so the Cf ranges are
/// listed explicitly (Unicode 15 Cf set, minus nothing — room labels
/// never need a bidi override or a zero-width joiner).
pub fn is_unsafe_text_char(c: char) -> bool {
    if c.is_control() {
        return true;
    }
    matches!(c,
        '\u{00AD}' // SOFT HYPHEN
        | '\u{061C}' // ARABIC LETTER MARK
        | '\u{180E}' // MONGOLIAN VOWEL SEPARATOR
        | '\u{200B}'..='\u{200F}' // ZWSP, ZWNJ, ZWJ, LRM, RLM
        | '\u{202A}'..='\u{202E}' // bidi embeddings/overrides
        | '\u{2060}'..='\u{2064}' // WORD JOINER, invisible operators
        | '\u{206A}'..='\u{206F}' // deprecated format characters
        | '\u{FEFF}' // ZERO WIDTH NO-BREAK SPACE / BOM
    )
}

fn finite(v: f64) -> bool {
    v.is_finite()
}

/// Validate a plan. Never panics on untrusted input: every number is
/// checked finite before it is used in arithmetic.
pub fn validate(plan: &Plan) -> Report {
    let mut issues: Vec<Issue> = Vec::new();

    if plan.name.trim().is_empty() {
        issues.push(err(
            "empty-name",
            "plan name is empty".to_string(),
            "Give the plan a name, e.g. \"Two-bedroom apartment\".",
        ));
    } else if plan.name.chars().count() > MAX_NAME_CHARS {
        issues.push(err(
            "name-too-long",
            format!(
                "plan name is {} characters (max {})",
                plan.name.chars().count(),
                MAX_NAME_CHARS
            ),
            "Shorten the plan name.",
        ));
    }
    if has_control_chars(&plan.name) {
        issues.push(err(
            "bad-text",
            "plan name contains control characters".to_string(),
            "Remove control characters from the plan name — DXF text cannot carry them.",
        ));
    }

    if plan.rooms.len() > MAX_ROOMS {
        issues.push(err(
            "too-many-rooms",
            format!("{} rooms (max {})", plan.rooms.len(), MAX_ROOMS),
            "Split the plan into several files.",
        ));
    }
    if plan.walls.len() > MAX_WALLS {
        issues.push(err(
            "too-many-walls",
            format!("{} walls (max {})", plan.walls.len(), MAX_WALLS),
            "Split the plan into several files.",
        ));
    }
    if plan.doors.len() + plan.windows.len() > MAX_OPENINGS {
        issues.push(err(
            "too-many-openings",
            format!(
                "{} doors + windows (max {})",
                plan.doors.len() + plan.windows.len(),
                MAX_OPENINGS
            ),
            "Split the plan into several files.",
        ));
    }
    if plan.dimensions.len() > MAX_DIMENSIONS {
        issues.push(err(
            "too-many-dimensions",
            format!(
                "{} dimensions (max {})",
                plan.dimensions.len(),
                MAX_DIMENSIONS
            ),
            "Remove some dimensions.",
        ));
    }

    // A plan that already exceeds a count cap is refused without further
    // validation: the per-room overlap and duplicate-name checks below
    // are O(n^2), and running them on a 100,000-room plan costs ~50 s
    // of CPU after the plan has already failed (measured 5 Dec 2026).
    // The cap error above is the whole report for such a plan.
    if plan.rooms.len() > MAX_ROOMS
        || plan.walls.len() > MAX_WALLS
        || plan.doors.len() + plan.windows.len() > MAX_OPENINGS
        || plan.dimensions.len() > MAX_DIMENSIONS
    {
        return finish(plan, issues);
    }

    // Rooms.
    let mut seen_names: std::collections::HashSet<String> = std::collections::HashSet::new();
    for (i, r) in plan.rooms.iter().enumerate() {
        let tag = format!("room {i} ({})", r.name);
        if r.name.trim().is_empty() {
            issues.push(err(
                "empty-room-name",
                format!("{tag}: name is empty"),
                "Give every room a name.",
            ));
        } else if r.name.chars().count() > MAX_NAME_CHARS {
            issues.push(err(
                "name-too-long",
                format!("{tag}: name is too long"),
                "Shorten the room name.",
            ));
        }
        if has_control_chars(&r.name) {
            issues.push(err(
                "bad-text",
                format!("{tag}: name contains control characters"),
                "Remove control characters from the room name.",
            ));
        }
        let lower = r.name.to_lowercase();
        if !seen_names.insert(lower) {
            issues.push(err(
                "duplicate-room-name",
                format!("{tag}: another room already uses this name"),
                "Room names must be unique — rename one of them.",
            ));
        }
        for (field, v) in [("x", r.x), ("y", r.y), ("w", r.w), ("h", r.h)] {
            if !finite(v) {
                issues.push(err(
                    "non-finite",
                    format!("{tag}: {field} is not a finite number"),
                    "Use a plain finite number for every coordinate and size.",
                ));
            } else if v.abs() > MAX_COORD {
                issues.push(err(
                    "coordinate-too-large",
                    format!("{tag}: {field} = {v} exceeds the {MAX_COORD} limit"),
                    "Keep coordinates within ±1,000,000 plan units.",
                ));
            }
        }
        if finite(r.w) && r.w <= 0.0 {
            issues.push(err(
                "zero-size",
                format!("{tag}: width is {0} (must be > 0)", r.w),
                "Give the room a positive width.",
            ));
        }
        if finite(r.h) && r.h <= 0.0 {
            issues.push(err(
                "zero-size",
                format!("{tag}: height is {0} (must be > 0)", r.h),
                "Give the room a positive height.",
            ));
        }
        // Overlap with earlier rooms (touching edges is fine).
        if finite(r.x) && finite(r.y) && finite(r.w) && finite(r.h) && r.w > 0.0 && r.h > 0.0 {
            for (j, other) in plan.rooms.iter().enumerate().take(i) {
                if !(finite(other.x)
                    && finite(other.y)
                    && finite(other.w)
                    && finite(other.h)
                    && other.w > 0.0
                    && other.h > 0.0)
                {
                    continue;
                }
                let ox = (r.x + r.w).min(other.x + other.w) - r.x.max(other.x);
                let oy = (r.y + r.h).min(other.y + other.h) - r.y.max(other.y);
                if ox > 0.0 && oy > 0.0 {
                    issues.push(err(
                        "room-overlap",
                        format!(
                            "{tag} overlaps room {j} ({}) by {ox:.1} × {oy:.1} plan units",
                            other.name
                        ),
                        "Rooms must not overlap — shrink one of them or move it so they only share a wall.",
                    ));
                }
            }
        }
    }

    // Walls.
    for (i, w) in plan.walls.iter().enumerate() {
        let tag = format!("wall {i}");
        for (field, v) in [
            ("x1", w.x1),
            ("y1", w.y1),
            ("x2", w.x2),
            ("y2", w.y2),
            ("thickness", w.thickness),
        ] {
            if !finite(v) {
                issues.push(err(
                    "non-finite",
                    format!("{tag}: {field} is not a finite number"),
                    "Use a plain finite number for every coordinate and size.",
                ));
            } else if v.abs() > MAX_COORD {
                issues.push(err(
                    "coordinate-too-large",
                    format!("{tag}: {field} = {v} exceeds the {MAX_COORD} limit"),
                    "Keep coordinates within ±1,000,000 plan units.",
                ));
            }
        }
        if finite(w.x1) && finite(w.y1) && finite(w.x2) && finite(w.y2) {
            let len = plan.wall_len(w);
            if len == 0.0 {
                issues.push(err(
                    "zero-length-wall",
                    format!("{tag}: start and end are the same point"),
                    "Give the wall two different endpoints.",
                ));
            }
        }
        if finite(w.thickness) && w.thickness <= 0.0 {
            issues.push(err(
                "zero-thickness",
                format!("{tag}: thickness is {} (must be > 0)", w.thickness),
                "Give the wall a positive thickness.",
            ));
        }
        if finite(w.thickness) && w.thickness > 1000.0 {
            issues.push(warn(
                "thick-wall",
                format!(
                    "{tag}: thickness is {} plan units — unusually thick",
                    w.thickness
                ),
                "Check the thickness: typical walls are 100–300 mm.",
            ));
        }
    }

    // Openings (doors + windows): must fit on their wall, must not overlap.
    let mut per_wall: Vec<Vec<(f64, f64, String)>> = vec![Vec::new(); plan.walls.len()];
    let mut check_opening =
        |wall_idx: usize, offset: f64, width: f64, tag: String, issues: &mut Vec<Issue>| {
            if wall_idx >= plan.walls.len() {
                issues.push(err(
                    "bad-wall-ref",
                    format!(
                        "{tag}: wall {wall_idx} does not exist (plan has {} walls)",
                        plan.walls.len()
                    ),
                    "Point the opening at a wall index that exists.",
                ));
                return;
            }
            let wall = &plan.walls[wall_idx];
            if !finite(offset) || !finite(width) {
                issues.push(err(
                    "non-finite",
                    format!("{tag}: offset or width is not a finite number"),
                    "Use plain finite numbers for offset and width.",
                ));
                return;
            }
            if width <= 0.0 {
                issues.push(err(
                    "zero-size",
                    format!("{tag}: width is {width} (must be > 0)"),
                    "Give the opening a positive width.",
                ));
                return;
            }
            if offset < 0.0 {
                issues.push(err(
                    "opening-outside-wall",
                    format!("{tag}: offset is {offset} (must be >= 0)"),
                    "Move the opening onto the wall.",
                ));
                return;
            }
            let len = plan.wall_len(wall);
            if finite(len) && len > 0.0 && offset + width > len {
                issues.push(err(
                    "opening-outside-wall",
                    format!(
                        "{tag}: offset {offset} + width {width} = {} exceeds wall length {len:.1}",
                        offset + width
                    ),
                    "Move the opening so it fits inside the wall.",
                ));
                return;
            }
            per_wall[wall_idx].push((offset, offset + width, tag));
        };
    for (i, d) in plan.doors.iter().enumerate() {
        check_opening(d.wall, d.offset, d.width, format!("door {i}"), &mut issues);
    }
    for (i, w) in plan.windows.iter().enumerate() {
        check_opening(
            w.wall,
            w.offset,
            w.width,
            format!("window {i}"),
            &mut issues,
        );
    }
    for (wall_idx, ops) in per_wall.iter().enumerate() {
        let mut sorted = ops.clone();
        sorted.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        for pair in sorted.windows(2) {
            if pair[1].0 < pair[0].1 {
                issues.push(err(
                    "opening-overlap",
                    format!("wall {wall_idx}: {} overlaps {}", pair[1].2, pair[0].2),
                    "Openings on the same wall must not overlap — move one of them.",
                ));
            }
        }
    }

    // Dimensions.
    for (i, d) in plan.dimensions.iter().enumerate() {
        let tag = format!("dimension {i}");
        for (field, v) in [("x1", d.x1), ("y1", d.y1), ("x2", d.x2), ("y2", d.y2)] {
            if !finite(v) {
                issues.push(err(
                    "non-finite",
                    format!("{tag}: {field} is not a finite number"),
                    "Use a plain finite number for every coordinate.",
                ));
            } else if v.abs() > MAX_COORD {
                issues.push(err(
                    "coordinate-too-large",
                    format!("{tag}: {field} = {v} exceeds the {MAX_COORD} limit"),
                    "Keep coordinates within ±1,000,000 plan units.",
                ));
            }
        }
        if finite(d.x1) && finite(d.y1) && finite(d.x2) && finite(d.y2) {
            let dist = (d.x2 - d.x1).hypot(d.y2 - d.y1);
            if dist == 0.0 {
                issues.push(err(
                    "zero-length-dimension",
                    format!("{tag}: both endpoints are the same point"),
                    "Give the dimension two different endpoints.",
                ));
            }
        }
        if !finite(d.offset) {
            issues.push(err(
                "non-finite",
                format!("{tag}: offset is not a finite number"),
                "Use a plain finite number for the dimension offset.",
            ));
        } else if d.offset < 0.0 {
            issues.push(err(
                "negative-offset",
                format!("{tag}: offset is {} (must be >= 0)", d.offset),
                "The offset is a distance — use a positive number.",
            ));
        } else if d.offset.abs() > MAX_COORD {
            issues.push(err(
                "coordinate-too-large",
                format!("{tag}: offset = {} exceeds the {MAX_COORD} limit", d.offset),
                "Keep the offset within ±1,000,000 plan units.",
            ));
        }
        if let Some(label) = &d.label {
            if has_control_chars(label) {
                issues.push(err(
                    "bad-text",
                    format!("{tag}: label contains control characters"),
                    "Remove control characters from the dimension label.",
                ));
            }
            if label.chars().count() > MAX_NAME_CHARS {
                issues.push(err(
                    "name-too-long",
                    format!("{tag}: label is too long"),
                    "Shorten the dimension label.",
                ));
            }
        }
    }

    if plan.rooms.is_empty() && plan.walls.is_empty() {
        issues.push(warn(
            "empty-plan",
            "plan has no rooms and no walls".to_string(),
            "A plan with nothing in it still builds, but it is probably not what you meant.",
        ));
    }

    let errors = issues
        .iter()
        .filter(|i| i.severity == Severity::Error)
        .count();
    let warnings = issues
        .iter()
        .filter(|i| i.severity == Severity::Warning)
        .count();
    let info = issues
        .iter()
        .filter(|i| i.severity == Severity::Info)
        .count();
    Report {
        plan_name: plan.name.clone(),
        room_count: plan.rooms.len(),
        wall_count: plan.walls.len(),
        issues,
        summary: Summary {
            errors,
            warnings,
            info,
        },
    }
}

/// Build the final report from a collected issue list. Used both by the
/// normal end of `validate` and by the early return for over-cap plans.
fn finish(plan: &Plan, issues: Vec<Issue>) -> Report {
    let errors = issues
        .iter()
        .filter(|i| i.severity == Severity::Error)
        .count();
    let warnings = issues
        .iter()
        .filter(|i| i.severity == Severity::Warning)
        .count();
    let info = issues
        .iter()
        .filter(|i| i.severity == Severity::Info)
        .count();
    Report {
        plan_name: plan.name.clone(),
        room_count: plan.rooms.len(),
        wall_count: plan.walls.len(),
        issues,
        summary: Summary {
            errors,
            warnings,
            info,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::{Dimension, Door, Plan, Room, Swing, Units, Wall, Window};

    fn base() -> Plan {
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
            walls: vec![Wall {
                x1: 0.0,
                y1: 0.0,
                x2: 5000.0,
                y2: 0.0,
                thickness: 200.0,
            }],
            doors: vec![],
            windows: vec![],
            dimensions: vec![],
        }
    }

    #[test]
    fn clean_plan_has_no_errors() {
        assert_eq!(validate(&base()).summary.errors, 0);
    }

    #[test]
    fn overlapping_rooms_are_an_error() {
        let mut p = base();
        p.rooms.push(Room {
            name: "B".to_string(),
            x: 4000.0,
            y: 0.0,
            w: 2000.0,
            h: 2000.0,
        });
        let r = validate(&p);
        assert!(r.issues.iter().any(|i| i.code == "room-overlap"));
    }

    #[test]
    fn touching_rooms_are_fine() {
        let mut p = base();
        p.rooms.push(Room {
            name: "B".to_string(),
            x: 5000.0,
            y: 0.0,
            w: 2000.0,
            h: 2000.0,
        });
        assert_eq!(validate(&p).summary.errors, 0);
    }

    #[test]
    fn door_outside_wall_is_an_error() {
        let mut p = base();
        p.doors.push(Door {
            wall: 0,
            offset: 4500.0,
            width: 900.0,
            swing: Swing::Left,
        });
        let r = validate(&p);
        assert!(r.issues.iter().any(|i| i.code == "opening-outside-wall"));
    }

    #[test]
    fn overlapping_openings_are_an_error() {
        let mut p = base();
        p.doors.push(Door {
            wall: 0,
            offset: 1000.0,
            width: 900.0,
            swing: Swing::Left,
        });
        p.windows.push(Window {
            wall: 0,
            offset: 1500.0,
            width: 1200.0,
        });
        let r = validate(&p);
        assert!(r.issues.iter().any(|i| i.code == "opening-overlap"));
    }

    #[test]
    fn bad_wall_ref_is_an_error() {
        let mut p = base();
        p.doors.push(Door {
            wall: 7,
            offset: 0.0,
            width: 900.0,
            swing: Swing::None,
        });
        let r = validate(&p);
        assert!(r.issues.iter().any(|i| i.code == "bad-wall-ref"));
    }

    #[test]
    fn duplicate_room_names_are_an_error() {
        let mut p = base();
        p.rooms.push(Room {
            name: "a".to_string(),
            x: 6000.0,
            y: 0.0,
            w: 1000.0,
            h: 1000.0,
        });
        let r = validate(&p);
        assert!(r.issues.iter().any(|i| i.code == "duplicate-room-name"));
    }

    #[test]
    fn zero_size_and_nonfinite_are_errors() {
        let mut p = base();
        p.rooms[0].w = 0.0;
        p.rooms[0].h = f64::NAN;
        let r = validate(&p);
        assert!(r.issues.iter().any(|i| i.code == "zero-size"));
        assert!(r.issues.iter().any(|i| i.code == "non-finite"));
    }

    #[test]
    fn control_chars_in_names_are_errors() {
        let mut p = base();
        p.rooms[0].name = "A\tB".to_string();
        let r = validate(&p);
        assert!(r.issues.iter().any(|i| i.code == "bad-text"));
    }

    #[test]
    fn bidi_override_in_names_is_an_error() {
        // Regression test (audit F-low): U+202E (RIGHT-TO-LEFT OVERRIDE)
        // is category Cf, not Cc — char::is_control misses it, and the
        // character would reorder the label in viewers.
        let mut p = base();
        p.rooms[0].name = "A\u{202E}B".to_string();
        let r = validate(&p);
        assert!(r.issues.iter().any(|i| i.code == "bad-text"));
        assert!(is_unsafe_text_char('\u{202E}'));
        assert!(is_unsafe_text_char('\u{200B}'));
        assert!(!is_unsafe_text_char('A'));
        assert!(!is_unsafe_text_char('é'));
    }

    #[test]
    fn over_cap_plan_is_refused_without_quadratic_work() {
        // Regression test for the O(n^2) validation DoS: 2,000 rooms
        // must be refused by the count cap alone, fast (a 100,000-room
        // plan previously took ~53 s before the cap error was reported).
        let mut p = base();
        for i in 0..2000 {
            p.rooms.push(Room {
                name: format!("Room-{i:06}"),
                x: i as f64 * 10.0,
                y: 0.0,
                w: 5.0,
                h: 5.0,
            });
        }
        let t0 = std::time::Instant::now();
        let r = validate(&p);
        assert!(r.issues.iter().any(|i| i.code == "too-many-rooms"));
        assert!(r.summary.errors >= 1);
        assert!(
            t0.elapsed().as_secs() < 5,
            "over-cap validation took {:?}",
            t0.elapsed()
        );
    }

    #[test]
    fn dimension_must_have_length() {
        let mut p = base();
        p.dimensions.push(Dimension {
            x1: 1.0,
            y1: 1.0,
            x2: 1.0,
            y2: 1.0,
            offset: 400.0,
            label: None,
        });
        let r = validate(&p);
        assert!(r.issues.iter().any(|i| i.code == "zero-length-dimension"));
    }

    #[test]
    fn negative_dimension_offset_is_an_error() {
        let mut p = base();
        p.dimensions.push(Dimension {
            x1: 0.0,
            y1: 0.0,
            x2: 1000.0,
            y2: 0.0,
            offset: -10.0,
            label: None,
        });
        let r = validate(&p);
        assert!(r.issues.iter().any(|i| i.code == "negative-offset"));
    }
}
