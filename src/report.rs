//! Room-area report: per-room area in plan units and in square metres,
//! plus plan totals. Pure arithmetic on validated numbers — no I/O.

use crate::plan::Plan;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct RoomArea {
    pub name: String,
    pub width: f64,
    pub height: f64,
    pub area_plan_units_sq: f64,
    pub area_sqm: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct AreaReport {
    pub plan_name: String,
    pub units: String,
    pub rooms: Vec<RoomArea>,
    pub total_area_sqm: f64,
    pub room_count: usize,
    pub wall_count: usize,
    pub door_count: usize,
    pub window_count: usize,
}

/// Compute the area report for a validated plan.
pub fn area_report(plan: &Plan) -> AreaReport {
    let rooms: Vec<RoomArea> = plan
        .rooms
        .iter()
        .map(|r| {
            let area = r.w * r.h;
            RoomArea {
                name: r.name.clone(),
                width: r.w,
                height: r.h,
                area_plan_units_sq: area,
                area_sqm: area / plan.units.sq_units_per_sqm(),
            }
        })
        .collect();
    let total_area_sqm: f64 = rooms.iter().map(|r| r.area_sqm).sum();
    AreaReport {
        plan_name: plan.name.clone(),
        units: plan.units.label().to_string(),
        rooms,
        total_area_sqm,
        room_count: plan.rooms.len(),
        wall_count: plan.walls.len(),
        door_count: plan.doors.len(),
        window_count: plan.windows.len(),
    }
}

/// Render the report as a plain-text table (the `--format text` output).
pub fn area_report_text(report: &AreaReport) -> String {
    let mut out = String::new();
    out.push_str(&format!("Plan: {}\n", report.plan_name));
    out.push_str(&format!(
        "Rooms: {}  Walls: {}  Doors: {}  Windows: {}\n",
        report.room_count, report.wall_count, report.door_count, report.window_count
    ));
    out.push_str(&format!(
        "{:<24} {:>10} {:>10} {:>12}\n",
        "Room", "Width", "Height", "Area (m²)"
    ));
    for r in &report.rooms {
        out.push_str(&format!(
            "{:<24} {:>10.1} {:>10.1} {:>12.2}\n",
            r.name, r.width, r.height, r.area_sqm
        ));
    }
    out.push_str(&format!("Total area: {:.2} m²\n", report.total_area_sqm));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::template;

    #[test]
    fn two_bed_areas() {
        let text = template("two-bed").unwrap();
        let plan: Plan = serde_json::from_str(&text).unwrap();
        let rep = area_report(&plan);
        assert_eq!(rep.rooms.len(), 2);
        // Living 5000×4000 mm = 20 m²; bedroom 3500×4000 mm = 14 m².
        assert!((rep.rooms[0].area_sqm - 20.0).abs() < 1e-9);
        assert!((rep.rooms[1].area_sqm - 14.0).abs() < 1e-9);
        assert!((rep.total_area_sqm - 34.0).abs() < 1e-9);
        let text = area_report_text(&rep);
        assert!(text.contains("Living"));
        assert!(text.contains("34.00"));
    }
}
