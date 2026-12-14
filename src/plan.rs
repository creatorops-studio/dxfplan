//! Plan-spec model: one JSON file describes a 2D floorplan (rooms, walls,
//! doors, windows, dimensions). The spec is the small DSL an AI agent
//! writes instead of hand-writing DXF group codes.
//!
//! Units are millimetres, metres, feet or inches (DXF `$INSUNITS` is set
//! from the plan's units). All geometry is stored in plan units as `f64`;
//! every number is checked finite on load and again at validation time.

use serde::{Deserialize, Serialize};
use std::path::Path;

/// Hard caps — a plan spec is untrusted data, so nothing here is unbounded.
pub const MAX_SPEC_BYTES: u64 = 10 * 1024 * 1024;
pub const MAX_ROOMS: usize = 1_000;
pub const MAX_WALLS: usize = 10_000;
pub const MAX_OPENINGS: usize = 10_000;
pub const MAX_DIMENSIONS: usize = 10_000;
pub const MAX_NAME_CHARS: usize = 200;
/// Largest absolute coordinate value accepted (plan units).
pub const MAX_COORD: f64 = 1_000_000.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Units {
    Mm,
    M,
    Ft,
    In,
}

impl Units {
    /// Physical millimetres per drawing unit (model space).
    pub fn mm_per_unit(self) -> f64 {
        match self {
            Units::Mm => 1.0,
            Units::M => 1000.0,
            Units::Ft => 304.8,
            Units::In => 25.4,
        }
    }

    /// Annotation constants are defined in mm, not in the active drawing units.
    pub fn annotation_size(self, mm: f64) -> f64 {
        mm / self.mm_per_unit()
    }

    pub fn room_text_height(self, room: &Room) -> f64 {
        let size = room.w.min(room.h) / 10.0;
        size.clamp(self.annotation_size(120.0), self.annotation_size(350.0))
    }

    /// DXF `$INSUNITS` group-code value (R12).
    pub fn insunits(self) -> i64 {
        match self {
            Units::Mm => 4,
            Units::M => 6,
            Units::Ft => 2,
            Units::In => 1,
        }
    }

    /// Square plan-units in one square metre.
    pub fn sq_units_per_sqm(self) -> f64 {
        match self {
            Units::Mm => 1_000_000.0,
            Units::M => 1.0,
            Units::Ft => 10.763_910_416_709_722,
            Units::In => 1_550.003_100_006_200_2,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Units::Mm => "mm",
            Units::M => "m",
            Units::Ft => "ft",
            Units::In => "in",
        }
    }
}

impl Default for Units {
    fn default() -> Self {
        Units::Mm
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Room {
    pub name: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Wall {
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
    /// Wall thickness in plan units.
    #[serde(default = "default_thickness")]
    pub thickness: f64,
}

fn default_thickness() -> f64 {
    200.0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Swing {
    Left,
    Right,
    None,
}

impl Default for Swing {
    fn default() -> Self {
        Swing::None
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Door {
    /// Index into `Plan.walls`.
    pub wall: usize,
    /// Distance along the wall from its start point, in plan units.
    pub offset: f64,
    /// Clear opening width, in plan units.
    pub width: f64,
    #[serde(default)]
    pub swing: Swing,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Window {
    /// Index into `Plan.walls`.
    pub wall: usize,
    /// Distance along the wall from its start point, in plan units.
    pub offset: f64,
    /// Opening width, in plan units.
    pub width: f64,
}

/// A dimension measures the distance between two points on the plan.
/// The dimension line is drawn parallel to the measured segment, `offset`
/// plan units away on the side farthest from the plan's centre, with
/// extension lines from the measured points to the dimension line.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Dimension {
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
    /// Distance from the measured segment to the dimension line.
    #[serde(default = "default_dim_offset")]
    pub offset: f64,
    /// Custom label; when absent the measured distance is printed.
    #[serde(default)]
    pub label: Option<String>,
}

fn default_dim_offset() -> f64 {
    400.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Plan {
    pub name: String,
    #[serde(default)]
    pub units: Units,
    #[serde(default)]
    pub rooms: Vec<Room>,
    #[serde(default)]
    pub walls: Vec<Wall>,
    #[serde(default)]
    pub doors: Vec<Door>,
    #[serde(default)]
    pub windows: Vec<Window>,
    #[serde(default)]
    pub dimensions: Vec<Dimension>,
}

impl Plan {
    /// Wall length in plan units.
    pub fn wall_len(&self, w: &Wall) -> f64 {
        (w.x2 - w.x1).hypot(w.y2 - w.y1)
    }

    /// Wall direction as a unit vector (dx, dy). Returns (0, 0) for a
    /// zero-length wall (validation rejects those before rendering).
    pub fn wall_dir(&self, w: &Wall) -> (f64, f64) {
        let len = self.wall_len(w);
        if len == 0.0 || !len.is_finite() {
            return (0.0, 0.0);
        }
        ((w.x2 - w.x1) / len, (w.y2 - w.y1) / len)
    }

    /// Bounding box of all geometry, or None for an empty plan.
    pub fn bounds(&self) -> Option<(f64, f64, f64, f64)> {
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        let mut any = false;
        let mut take = |x: f64, y: f64| {
            any = true;
            if x < min_x {
                min_x = x;
            }
            if y < min_y {
                min_y = y;
            }
            if x > max_x {
                max_x = x;
            }
            if y > max_y {
                max_y = y;
            }
        };
        for r in &self.rooms {
            take(r.x, r.y);
            take(r.x + r.w, r.y + r.h);
        }
        for w in &self.walls {
            take(w.x1, w.y1);
            take(w.x2, w.y2);
        }
        for d in &self.dimensions {
            take(d.x1, d.y1);
            take(d.x2, d.y2);
        }
        if any {
            Some((min_x, min_y, max_x, max_y))
        } else {
            None
        }
    }
}

/// Load a plan spec from a JSON file. The file is read through the
/// regular-file guard with a size cap (see `util`); `serde_json` rejects
/// duplicate keys, trailing data and non-finite numbers (`NaN` /
/// `Infinity` are not valid JSON).
pub fn load_plan(path: &Path) -> Result<Plan, String> {
    let text = crate::util::read_file_capped(path, MAX_SPEC_BYTES)?;
    let plan: Plan = serde_json::from_str(&text).map_err(|e| format!("invalid plan JSON: {e}"))?;
    Ok(plan)
}

/// Built-in template names.
pub fn template_names() -> Vec<&'static str> {
    vec!["studio", "two-bed", "office"]
}

/// Return a built-in template plan as pretty JSON, or None.
pub fn template(name: &str) -> Option<String> {
    let plan = match name {
        "studio" => studio_plan(),
        "two-bed" => two_bed_plan(),
        "office" => office_plan(),
        _ => return None,
    };
    serde_json::to_string_pretty(&plan).ok()
}

fn studio_plan() -> Plan {
    Plan {
        name: "Studio apartment".to_string(),
        units: Units::Mm,
        rooms: vec![Room {
            name: "Studio".to_string(),
            x: 0.0,
            y: 0.0,
            w: 6000.0,
            h: 4000.0,
        }],
        walls: vec![
            Wall {
                x1: 0.0,
                y1: 0.0,
                x2: 6000.0,
                y2: 0.0,
                thickness: 200.0,
            },
            Wall {
                x1: 6000.0,
                y1: 0.0,
                x2: 6000.0,
                y2: 4000.0,
                thickness: 200.0,
            },
            Wall {
                x1: 6000.0,
                y1: 4000.0,
                x2: 0.0,
                y2: 4000.0,
                thickness: 200.0,
            },
            Wall {
                x1: 0.0,
                y1: 4000.0,
                x2: 0.0,
                y2: 0.0,
                thickness: 200.0,
            },
        ],
        doors: vec![Door {
            wall: 0,
            offset: 2500.0,
            width: 900.0,
            swing: Swing::Left,
        }],
        windows: vec![
            Window {
                wall: 2,
                offset: 1200.0,
                width: 1500.0,
            },
            Window {
                wall: 2,
                offset: 3500.0,
                width: 1500.0,
            },
        ],
        dimensions: vec![Dimension {
            x1: 0.0,
            y1: 0.0,
            x2: 6000.0,
            y2: 0.0,
            offset: 400.0,
            label: None,
        }],
    }
}

fn two_bed_plan() -> Plan {
    Plan {
        name: "Two-bedroom apartment".to_string(),
        units: Units::Mm,
        rooms: vec![
            Room {
                name: "Living".to_string(),
                x: 0.0,
                y: 0.0,
                w: 5000.0,
                h: 4000.0,
            },
            Room {
                name: "Bedroom".to_string(),
                x: 5000.0,
                y: 0.0,
                w: 3500.0,
                h: 4000.0,
            },
        ],
        walls: vec![
            Wall {
                x1: 0.0,
                y1: 0.0,
                x2: 8500.0,
                y2: 0.0,
                thickness: 200.0,
            },
            Wall {
                x1: 8500.0,
                y1: 0.0,
                x2: 8500.0,
                y2: 4000.0,
                thickness: 200.0,
            },
            Wall {
                x1: 8500.0,
                y1: 4000.0,
                x2: 0.0,
                y2: 4000.0,
                thickness: 200.0,
            },
            Wall {
                x1: 0.0,
                y1: 4000.0,
                x2: 0.0,
                y2: 0.0,
                thickness: 200.0,
            },
            Wall {
                x1: 5000.0,
                y1: 0.0,
                x2: 5000.0,
                y2: 4000.0,
                thickness: 120.0,
            },
        ],
        doors: vec![
            Door {
                wall: 0,
                offset: 600.0,
                width: 900.0,
                swing: Swing::Left,
            },
            Door {
                wall: 4,
                offset: 1500.0,
                width: 800.0,
                swing: Swing::Right,
            },
        ],
        windows: vec![
            Window {
                wall: 2,
                offset: 1000.0,
                width: 1500.0,
            },
            Window {
                wall: 2,
                offset: 5500.0,
                width: 1500.0,
            },
            Window {
                wall: 3,
                offset: 1000.0,
                width: 1200.0,
            },
        ],
        dimensions: vec![
            Dimension {
                x1: 0.0,
                y1: 0.0,
                x2: 8500.0,
                y2: 0.0,
                offset: 400.0,
                label: None,
            },
            Dimension {
                x1: 8500.0,
                y1: 0.0,
                x2: 8500.0,
                y2: 4000.0,
                offset: 400.0,
                label: None,
            },
        ],
    }
}

fn office_plan() -> Plan {
    Plan {
        name: "Small office".to_string(),
        units: Units::Mm,
        rooms: vec![
            Room {
                name: "Open office".to_string(),
                x: 0.0,
                y: 0.0,
                w: 8000.0,
                h: 5000.0,
            },
            Room {
                name: "Meeting".to_string(),
                x: 8000.0,
                y: 0.0,
                w: 4000.0,
                h: 3000.0,
            },
            Room {
                name: "Store".to_string(),
                x: 8000.0,
                y: 3000.0,
                w: 4000.0,
                h: 2000.0,
            },
        ],
        walls: vec![
            Wall {
                x1: 0.0,
                y1: 0.0,
                x2: 12000.0,
                y2: 0.0,
                thickness: 200.0,
            },
            Wall {
                x1: 12000.0,
                y1: 0.0,
                x2: 12000.0,
                y2: 5000.0,
                thickness: 200.0,
            },
            Wall {
                x1: 12000.0,
                y1: 5000.0,
                x2: 0.0,
                y2: 5000.0,
                thickness: 200.0,
            },
            Wall {
                x1: 0.0,
                y1: 5000.0,
                x2: 0.0,
                y2: 0.0,
                thickness: 200.0,
            },
            Wall {
                x1: 8000.0,
                y1: 0.0,
                x2: 8000.0,
                y2: 5000.0,
                thickness: 120.0,
            },
            Wall {
                x1: 8000.0,
                y1: 3000.0,
                x2: 12000.0,
                y2: 3000.0,
                thickness: 120.0,
            },
        ],
        doors: vec![
            Door {
                wall: 0,
                offset: 1000.0,
                width: 1000.0,
                swing: Swing::Left,
            },
            Door {
                wall: 4,
                offset: 1200.0,
                width: 900.0,
                swing: Swing::Right,
            },
            Door {
                wall: 5,
                offset: 1000.0,
                width: 800.0,
                swing: Swing::None,
            },
        ],
        windows: vec![
            Window {
                wall: 2,
                offset: 1500.0,
                width: 2000.0,
            },
            Window {
                wall: 2,
                offset: 4500.0,
                width: 2000.0,
            },
            Window {
                wall: 2,
                offset: 9000.0,
                width: 2000.0,
            },
        ],
        dimensions: vec![Dimension {
            x1: 0.0,
            y1: 0.0,
            x2: 12000.0,
            y2: 0.0,
            offset: 400.0,
            label: None,
        }],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_names_are_loadable() {
        for name in template_names() {
            let text = template(name).expect("template exists");
            let plan: Plan = serde_json::from_str(&text).unwrap();
            assert!(!plan.rooms.is_empty());
            assert!(!plan.walls.is_empty());
        }
        assert!(template("nope").is_none());
    }

    #[test]
    fn units_insunits_values() {
        assert_eq!(Units::Mm.insunits(), 4);
        assert_eq!(Units::M.insunits(), 6);
        assert_eq!(Units::Ft.insunits(), 2);
        assert_eq!(Units::In.insunits(), 1);
    }

    #[test]
    fn two_bed_bounds() {
        let plan = two_bed_plan();
        // Bounds cover rooms, walls and the measured dimension points.
        assert_eq!(plan.bounds(), Some((0.0, 0.0, 8500.0, 4000.0)));
    }
}

#[cfg(test)]
mod annotation_tests {
    use super::*;

    #[test]
    fn room_annotations_have_the_same_physical_height_in_each_unit() {
        for (units, mm) in [
            (Units::Mm, 1.),
            (Units::M, 1000.),
            (Units::Ft, 304.8),
            (Units::In, 25.4),
        ] {
            for (side, expected) in [(700., 120.), (3200., 320.), (5200., 350.)] {
                let room = Room {
                    name: "Room".into(),
                    x: 0.,
                    y: 0.,
                    w: side / mm,
                    h: side / mm,
                };
                assert!((units.room_text_height(&room) * mm - expected).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn metre_plan_has_scaled_preview_and_dimension_marks() {
        let p:Plan=serde_json::from_str(r#"{"name":"Test","units":"m","rooms":[{"name":"Room A","x":0,"y":0,"w":3.2,"h":4.1}],"dimensions":[{"x1":0,"x2":3.2,"y1":0,"y2":0,"offset":0.4}]}"#).unwrap();
        let svg = crate::svg::render_svg(&p).unwrap();
        assert!(svg.contains(r#"viewBox="-0.6 0 4.4 5.3" width="4400" height="5300""#));
        assert!(svg.contains(r#"font-size="0.32""#));
        assert!(svg.contains(r#"font-size="0.18""#));
        assert!(svg.contains(r#"stroke-width="0.008""#));
        let dxf = crate::dxf::write_dxf(&p).unwrap();
        assert!(dxf.contains("\n 40\n0.32\n"));
        assert!(dxf.contains("\n 40\n0.18\n"));
    }
}
