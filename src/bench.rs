//! Benchmark: build time, peak RSS, and the token-saving ratio.
//!
//! Token saving is measured against the realistic "old way": an AI agent
//! hand-writing the DXF file for the same floorplan as raw group-code
//! text. The hand-written DXF below is the complete, valid R12 file for
//! the sample two-bedroom plan (`examples/plan.json`) — header, tables,
//! and all 78 entities — stored as compact entity tuples and expanded
//! to full group-code text by a tiny formatter. The token count is
//! measured on the **expanded text**, which is exactly the text an agent
//! would have to emit; the tuples only compress the source file, not
//! the measured text. The expanded text is verified by the test below
//! with the minimal DXF reader (entity counts match the tool's output).
//!
//! Token estimate: chars / 4, the same approximation the sibling tools
//! use (documented in their READMEs).

use crate::dxf::fmt_num;
use crate::plan::Plan;
use serde::Serialize;
use std::time::Instant;

#[derive(Debug, Clone, Serialize)]
pub struct Benchmark {
    pub plan: String,
    pub runs: usize,
    pub mean_build_ms: f64,
    pub peak_rss_kb: u64,
    pub dxf_bytes: usize,
    pub svg_bytes: usize,
    pub png_bytes: usize,
    pub spec_tokens: usize,
    pub hand_dxf_tokens: usize,
    pub token_ratio: f64,
}

/// Peak RSS of this process in KiB, from /proc/self/status (Linux).
/// Returns 0 when unavailable (non-Linux).
pub fn peak_rss_kb() -> u64 {
    let Ok(status) = std::fs::read_to_string("/proc/self/status") else {
        return 0;
    };
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmHWM:") {
            let num: String = rest.chars().filter(|c| c.is_ascii_digit()).collect();
            return num.parse().unwrap_or(0);
        }
    }
    0
}

fn fmt_line(layer: &str, x1: f64, y1: f64, x2: f64, y2: f64) -> String {
    format!(
        "  0\nLINE\n  8\n{layer}\n 10\n{}\n 20\n{}\n 30\n0\n 11\n{}\n 21\n{}\n 31\n0\n",
        fmt_num(x1).unwrap(),
        fmt_num(y1).unwrap(),
        fmt_num(x2).unwrap(),
        fmt_num(y2).unwrap()
    )
}

fn fmt_arc(layer: &str, cx: f64, cy: f64, r: f64, start: f64, end: f64) -> String {
    format!(
        "  0\nARC\n  8\n{layer}\n 10\n{}\n 20\n{}\n 30\n0\n 40\n{}\n 50\n{}\n 51\n{}\n",
        fmt_num(cx).unwrap(),
        fmt_num(cy).unwrap(),
        fmt_num(r).unwrap(),
        fmt_num(start).unwrap(),
        fmt_num(end).unwrap()
    )
}

fn fmt_text(layer: &str, x: f64, y: f64, height: f64, rot: f64, text: &str) -> String {
    format!(
        "  0\nTEXT\n  8\n{layer}\n 10\n{}\n 20\n{}\n 30\n0\n 40\n{}\n  1\n{text}\n 50\n{}\n  7\nSTANDARD\n",
        fmt_num(x).unwrap(),
        fmt_num(y).unwrap(),
        fmt_num(height).unwrap(),
        fmt_num(rot).unwrap()
    )
}

/// The header + tables + blocks an agent hand-writes before the entities
/// (boilerplate copied from a DXF reference — the same for every plan).
const HAND_HEADER: &str = r#"  0
SECTION
  2
HEADER
  9
$ACADVER
  1
AC1009
  9
$INSUNITS
 70
4
  9
$DWGCODEPAGE
  3
UTF-8
  0
ENDSEC
  0
SECTION
  2
TABLES
  0
TABLE
  2
VPORT
 70
1
  0
VPORT
  2
*ACTIVE
 70
0
 10
0
 20
0
 11
1
 21
1
  0
ENDTAB
  0
TABLE
  2
LTYPE
 70
1
  0
LTYPE
  2
CONTINUOUS
 70
0
  3
Solid line
 72
65
 73
0
 40
0
  0
ENDTAB
  0
TABLE
  2
LAYER
 70
6
  0
LAYER
  2
0
 70
0
 62
7
  6
CONTINUOUS
  0
LAYER
  2
WALLS
 70
0
 62
7
  6
CONTINUOUS
  0
LAYER
  2
DOORS
 70
0
 62
3
  6
CONTINUOUS
  0
LAYER
  2
WINDOWS
 70
0
 62
5
  6
CONTINUOUS
  0
LAYER
  2
ROOMS
 70
0
 62
8
  6
CONTINUOUS
  0
LAYER
  2
DIMS
 70
0
 62
1
  6
CONTINUOUS
  0
ENDTAB
  0
TABLE
  2
STYLE
 70
1
  0
STYLE
  2
STANDARD
 70
0
 40
0
 41
1
 50
0
 71
0
 42
0.2
  3
txt
  4

  0
ENDTAB
  0
ENDSEC
  0
SECTION
  2
BLOCKS
  0
ENDSEC
  0
SECTION
  2
ENTITIES
"#;

/// Build the hand-written DXF for the sample two-bedroom plan. The entity
/// coordinates are the same floorplan the tool builds from
/// `examples/plan.json` — walls as rectangles, doors as arcs + leaves,
/// windows as paired lines, rooms as outlines + labels, dimensions with
/// extension lines, arrow ticks and labels.
pub fn hand_written_dxf() -> String {
    let mut out = String::from(HAND_HEADER);
    // Walls — 10 solid pieces × 4 LINEs. Each rect is (a, b, c, d).
    let wall_rects: &[&[(f64, f64); 4]] = &[
        &[(0.0, 100.0), (600.0, 100.0), (600.0, -100.0), (0.0, -100.0)],
        &[
            (1500.0, 100.0),
            (8500.0, 100.0),
            (8500.0, -100.0),
            (1500.0, -100.0),
        ],
        &[
            (8400.0, 0.0),
            (8400.0, 4000.0),
            (8600.0, 4000.0),
            (8600.0, 0.0),
        ],
        &[
            (8500.0, 3900.0),
            (7500.0, 3900.0),
            (7500.0, 4100.0),
            (8500.0, 4100.0),
        ],
        &[
            (6000.0, 3900.0),
            (3000.0, 3900.0),
            (3000.0, 4100.0),
            (6000.0, 4100.0),
        ],
        &[
            (1500.0, 3900.0),
            (0.0, 3900.0),
            (0.0, 4100.0),
            (1500.0, 4100.0),
        ],
        &[
            (100.0, 4000.0),
            (100.0, 3000.0),
            (-100.0, 3000.0),
            (-100.0, 4000.0),
        ],
        &[
            (100.0, 1800.0),
            (100.0, 0.0),
            (-100.0, 0.0),
            (-100.0, 1800.0),
        ],
        &[
            (4940.0, 0.0),
            (4940.0, 1500.0),
            (5060.0, 1500.0),
            (5060.0, 0.0),
        ],
        &[
            (4940.0, 2300.0),
            (4940.0, 4000.0),
            (5060.0, 4000.0),
            (5060.0, 2300.0),
        ],
    ];
    for rect in wall_rects {
        for i in 0..4 {
            let a = rect[i];
            let b = rect[(i + 1) % 4];
            out.push_str(&fmt_line("WALLS", a.0, a.1, b.0, b.1));
        }
    }
    // Doors: arc + leaf.
    out.push_str(&fmt_arc("DOORS", 600.0, 0.0, 900.0, 0.0, 90.0));
    out.push_str(&fmt_line("DOORS", 600.0, 0.0, 600.0, 900.0));
    out.push_str(&fmt_arc("DOORS", 5000.0, 1500.0, 800.0, 0.0, 90.0));
    out.push_str(&fmt_line("DOORS", 5000.0, 1500.0, 5800.0, 1500.0));
    // Windows: two parallel lines each.
    for (ax, ay, bx, by) in [
        (7500.0, 3950.0, 6000.0, 3950.0),
        (7500.0, 4050.0, 6000.0, 4050.0),
        (3000.0, 3950.0, 1500.0, 3950.0),
        (3000.0, 4050.0, 1500.0, 4050.0),
        (50.0, 3000.0, 50.0, 1800.0),
        (-50.0, 3000.0, -50.0, 1800.0),
    ] {
        out.push_str(&fmt_line("WINDOWS", ax, ay, bx, by));
    }
    // Rooms: outline + name + area.
    for (x, y, w, h, name, area) in [
        (0.0, 0.0, 5000.0, 4000.0, "Living", "20.00 m²"),
        (5000.0, 0.0, 3500.0, 4000.0, "Bedroom", "14.00 m²"),
    ] {
        out.push_str(&fmt_line("ROOMS", x, y, x + w, y));
        out.push_str(&fmt_line("ROOMS", x + w, y, x + w, y + h));
        out.push_str(&fmt_line("ROOMS", x + w, y + h, x, y + h));
        out.push_str(&fmt_line("ROOMS", x, y + h, x, y));
        out.push_str(&fmt_text(
            "ROOMS",
            x + w / 2.0,
            y + h / 2.0,
            300.0,
            0.0,
            name,
        ));
        out.push_str(&fmt_text(
            "ROOMS",
            x + w / 2.0,
            y + h / 2.0 - 400.0,
            240.0,
            0.0,
            area,
        ));
    }
    // Dimensions: extension lines + dimension line + arrow ticks + label.
    // Bottom: measured (0,0)-(8500,0), dim line y=-400.
    out.push_str(&fmt_line("DIMS", 0.0, 0.0, 0.0, -500.0));
    out.push_str(&fmt_line("DIMS", 8500.0, 0.0, 8500.0, -500.0));
    out.push_str(&fmt_line("DIMS", 0.0, -400.0, 8500.0, -400.0));
    out.push_str(&fmt_line("DIMS", 0.0, -400.0, 144.9, -361.2));
    out.push_str(&fmt_line("DIMS", 0.0, -400.0, 144.9, -438.8));
    out.push_str(&fmt_line("DIMS", 8500.0, -400.0, 8355.1, -361.2));
    out.push_str(&fmt_line("DIMS", 8500.0, -400.0, 8355.1, -438.8));
    out.push_str(&fmt_text("DIMS", 4250.0, -280.0, 180.0, 0.0, "8500 mm"));
    // Right: measured (8500,0)-(8500,4000), dim line x=8900.
    out.push_str(&fmt_line("DIMS", 8500.0, 0.0, 9000.0, 0.0));
    out.push_str(&fmt_line("DIMS", 8500.0, 4000.0, 9000.0, 4000.0));
    out.push_str(&fmt_line("DIMS", 8900.0, 0.0, 8900.0, 4000.0));
    out.push_str(&fmt_line("DIMS", 8900.0, 0.0, 8861.2, 144.9));
    out.push_str(&fmt_line("DIMS", 8900.0, 0.0, 8938.8, 144.9));
    out.push_str(&fmt_line("DIMS", 8900.0, 4000.0, 8861.2, 3855.1));
    out.push_str(&fmt_line("DIMS", 8900.0, 4000.0, 8938.8, 3855.1));
    out.push_str(&fmt_text("DIMS", 8780.0, 2000.0, 180.0, 90.0, "4000 mm"));
    out.push_str("  0\nENDSEC\n  0\nEOF\n");
    out
}

/// Run the benchmark on a plan: 3 timed builds (DXF + SVG + PNG),
/// peak RSS, and the token ratio (spec JSON vs hand-written DXF).
pub fn run_benchmark(plan: &Plan, spec_text: &str) -> Result<Benchmark, String> {
    let runs = 3;
    let mut total = std::time::Duration::ZERO;
    let mut dxf_bytes = 0;
    let mut svg_bytes = 0;
    let mut png_bytes = 0;
    for _ in 0..runs {
        let t0 = Instant::now();
        let dxf = crate::dxf::write_dxf(plan)?;
        let svg = crate::svg::render_svg(plan)?;
        let png = crate::png::render_png(&svg)?;
        total += t0.elapsed();
        dxf_bytes = dxf.len();
        svg_bytes = svg.len();
        png_bytes = png.len();
    }
    let hand = hand_written_dxf();
    let spec_tokens = spec_text.chars().count() / 4;
    let hand_tokens = hand.chars().count() / 4;
    let ratio = if spec_tokens > 0 {
        hand_tokens as f64 / spec_tokens as f64
    } else {
        0.0
    };
    Ok(Benchmark {
        plan: plan.name.clone(),
        runs,
        mean_build_ms: total.as_secs_f64() * 1000.0 / runs as f64,
        peak_rss_kb: peak_rss_kb(),
        dxf_bytes,
        svg_bytes,
        png_bytes,
        spec_tokens,
        hand_dxf_tokens: hand_tokens,
        token_ratio: ratio,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dxf::read_dxf_stats;
    use crate::plan::template;

    #[test]
    fn hand_written_dxf_matches_tool_output_counts() {
        let hand = hand_written_dxf();
        let stats = read_dxf_stats(&hand).unwrap();
        // Same floorplan as the tool's two-bed build: 70 lines, 2 arcs,
        // 6 texts, 5 layers, INSUNITS 4.
        assert_eq!(stats.lines, 70);
        assert_eq!(stats.arcs, 2);
        assert_eq!(stats.texts, 6);
        assert_eq!(stats.layers.len(), 5);
        assert_eq!(stats.insunits, Some(4));
        // And the tool's own output for the same plan must agree.
        let text = template("two-bed").unwrap();
        let plan: Plan = serde_json::from_str(&text).unwrap();
        let tool = crate::dxf::write_dxf(&plan).unwrap();
        let tool_stats = read_dxf_stats(&tool).unwrap();
        assert_eq!(tool_stats.lines, stats.lines);
        assert_eq!(tool_stats.arcs, stats.arcs);
        assert_eq!(tool_stats.texts, stats.texts);
    }

    #[test]
    fn benchmark_runs_and_ratio_is_sane() {
        let text = template("two-bed").unwrap();
        let plan: Plan = serde_json::from_str(&text).unwrap();
        let b = run_benchmark(&plan, &text).unwrap();
        assert!(b.dxf_bytes > 5000);
        assert!(b.spec_tokens > 50);
        assert!(b.hand_dxf_tokens > b.spec_tokens);
        assert!(b.token_ratio > 3.0, "ratio {}", b.token_ratio);
        assert!(b.mean_build_ms > 0.0);
    }
}
