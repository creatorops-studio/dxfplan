//! dxfplan — 2D floorplan drafting for AI agents.
//!
//! Turn one JSON plan spec into a valid DXF R12 floorplan (walls, doors,
//! windows, rooms, dimensions), plus SVG/PNG previews and a room-area
//! report. Fully offline, single static binary, MIT.
//!
//! This is a drafting/visualisation/validation tool for 2D floorplans.
//! It is NOT a substitute for CAD software or a licensed architect, and
//! its output is NOT construction-ready, permit-ready or architect-grade.

mod bench;
mod dxf;
mod geom;
mod mcp;
mod plan;
mod png;
mod report;
mod svg;
mod util;
mod validate;

use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "dxfplan",
    version,
    about = "2D floorplan drafting for AI agents — valid DXF R12 from one JSON spec, offline and free"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Print a built-in template plan as JSON (studio, two-bed, office)
    Template {
        /// Template name
        name: String,
    },
    /// Validate a plan spec and print the machine-readable issue report
    Validate {
        /// Path to the plan JSON file
        plan: PathBuf,
        /// Print the report as JSON (default is a human-readable list)
        #[arg(long)]
        json: bool,
    },
    /// Build a validated plan into DXF (and optionally SVG/PNG)
    Build {
        /// Path to the plan JSON file
        plan: PathBuf,
        /// Output DXF path (default: stdout)
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Also write an SVG preview to this path
        #[arg(long)]
        svg: Option<PathBuf>,
        /// Also write a PNG preview to this path
        #[arg(long)]
        png: Option<PathBuf>,
    },
    /// Print the room-area report (text table, or JSON with --json)
    Report {
        /// Path to the plan JSON file
        plan: PathBuf,
        /// Print the report as JSON
        #[arg(long)]
        json: bool,
    },
    /// Benchmark: build time, peak RSS, token saving vs hand-written DXF
    Benchmark {
        /// Plan to benchmark (default: the built-in two-bedroom sample)
        plan: Option<PathBuf>,
    },
    /// Serve the MCP server over stdio (JSON-RPC 2.0, one object per line)
    Mcp,
}

fn load_and_validate(path: &PathBuf) -> Result<plan::Plan, i32> {
    let p = match plan::load_plan(path) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("dxfplan: {e}");
            return Err(1);
        }
    };
    let rep = validate::validate(&p);
    if rep.summary.errors > 0 {
        eprintln!(
            "dxfplan: plan is invalid ({} errors, {} warnings)",
            rep.summary.errors, rep.summary.warnings
        );
        for issue in &rep.issues {
            if issue.severity == validate::Severity::Error {
                // Escape control characters: a plan name can contain
                // ESC sequences (flagged as bad-text, but still printed)
                // that would otherwise manipulate the terminal.
                eprintln!("  error [{}]: {}", issue.code, issue.message.escape_debug());
            }
        }
        return Err(2);
    }
    Ok(p)
}

fn main() {
    let cli = Cli::parse();
    let code = match cli.command {
        Commands::Template { name } => match plan::template(&name) {
            Some(text) => {
                println!("{text}");
                0
            }
            None => {
                eprintln!(
                    "dxfplan: unknown template {name:?} (available: {})",
                    plan::template_names().join(", ")
                );
                1
            }
        },
        Commands::Validate { plan, json } => {
            let p = match plan::load_plan(&plan) {
                Ok(p) => p,
                Err(e) => {
                    eprintln!("dxfplan: {e}");
                    std::process::exit(1)
                }
            };
            let rep = validate::validate(&p);
            if json {
                println!("{}", serde_json::to_string_pretty(&rep).unwrap());
            } else {
                println!("Plan: {}", rep.plan_name.escape_debug());
                println!(
                    "Rooms: {}  Walls: {}  Issues: {} errors, {} warnings, {} info",
                    rep.room_count,
                    rep.wall_count,
                    rep.summary.errors,
                    rep.summary.warnings,
                    rep.summary.info
                );
                for issue in &rep.issues {
                    let sev = match issue.severity {
                        validate::Severity::Error => "error",
                        validate::Severity::Warning => "warning",
                        validate::Severity::Info => "info",
                    };
                    println!(
                        "  {sev} [{}]: {} (fix: {})",
                        issue.code,
                        issue.message.escape_debug(),
                        issue.suggestion.escape_debug()
                    );
                }
            }
            if rep.summary.errors > 0 { 2 } else { 0 }
        }
        Commands::Build {
            plan,
            output,
            svg,
            png,
        } => {
            let p = match load_and_validate(&plan) {
                Ok(p) => p,
                Err(code) => std::process::exit(code),
            };
            // Preflight the complete set before any output (including stdout).
            let paths: Vec<_> = [output.as_deref(), svg.as_deref(), png.as_deref()]
                .into_iter()
                .flatten()
                .collect();
            for (i, path) in paths.iter().enumerate() {
                if util::same_file(path, &plan) {
                    eprintln!(
                        "dxfplan: refusing to overwrite the input: {}",
                        path.display()
                    );
                    std::process::exit(1);
                }
                if paths[..i].iter().any(|prior| util::same_file(prior, path)) {
                    eprintln!("dxfplan: output paths must be distinct: {}", path.display());
                    std::process::exit(1);
                }
            }
            let dxf = match dxf::write_dxf(&p) {
                Ok(d) => d,
                Err(e) => {
                    eprintln!("dxfplan: {e}");
                    std::process::exit(1)
                }
            };
            match &output {
                Some(path) => {
                    if let Err(e) = util::write_output_file(path, Some(&plan), dxf.as_bytes()) {
                        eprintln!("dxfplan: {e}");
                        std::process::exit(1);
                    }
                    eprintln!("dxfplan: wrote {} ({} bytes)", path.display(), dxf.len());
                }
                None => print!("{dxf}"),
            }
            // Both preview formats use the same SVG scene.
            let preview = if svg.is_some() || png.is_some() {
                match svg::render_svg(&p) {
                    Ok(text) => text,
                    Err(e) => {
                        eprintln!("dxfplan: {e}");
                        std::process::exit(1);
                    }
                }
            } else {
                String::new()
            };
            if let Some(svg_path) = &svg {
                if let Err(e) = util::write_output_file(svg_path, Some(&plan), preview.as_bytes()) {
                    eprintln!("dxfplan: {e}");
                    std::process::exit(1);
                }
                eprintln!(
                    "dxfplan: wrote {} ({} bytes)",
                    svg_path.display(),
                    preview.len()
                );
            }
            if let Some(png_path) = &png {
                match png::render_png(&preview) {
                    Ok(bytes) => {
                        if let Err(e) = util::write_output_file(png_path, Some(&plan), &bytes) {
                            eprintln!("dxfplan: {e}");
                            std::process::exit(1);
                        }
                        eprintln!(
                            "dxfplan: wrote {} ({} bytes)",
                            png_path.display(),
                            bytes.len()
                        );
                    }
                    Err(e) => {
                        eprintln!("dxfplan: {e}");
                        std::process::exit(1);
                    }
                }
            }
            0
        }
        Commands::Report { plan, json } => {
            let p = match load_and_validate(&plan) {
                Ok(p) => p,
                Err(code) => std::process::exit(code),
            };
            let rep = report::area_report(&p);
            if json {
                println!("{}", serde_json::to_string_pretty(&rep).unwrap());
            } else {
                print!("{}", report::area_report_text(&rep));
            }
            0
        }
        Commands::Benchmark { plan } => {
            let (p, spec_text) = match &plan {
                Some(path) => {
                    let text = match util::read_file_capped(path, plan::MAX_SPEC_BYTES) {
                        Ok(t) => t,
                        Err(e) => {
                            eprintln!("dxfplan: {e}");
                            std::process::exit(1)
                        }
                    };
                    let p: plan::Plan = match serde_json::from_str(&text) {
                        Ok(p) => p,
                        Err(e) => {
                            eprintln!("dxfplan: invalid plan JSON: {e}");
                            std::process::exit(1)
                        }
                    };
                    (p, text)
                }
                None => {
                    let text = plan::template("two-bed").unwrap();
                    let p: plan::Plan = serde_json::from_str(&text).unwrap();
                    (p, text)
                }
            };
            let rep = validate::validate(&p);
            if rep.summary.errors > 0 {
                eprintln!(
                    "dxfplan: plan is invalid ({} errors) — refusing to benchmark",
                    rep.summary.errors
                );
                std::process::exit(2);
            }
            match bench::run_benchmark(&p, &spec_text) {
                Ok(b) => {
                    println!("{}", serde_json::to_string_pretty(&b).unwrap());
                    0
                }
                Err(e) => {
                    eprintln!("dxfplan: {e}");
                    1
                }
            }
        }
        Commands::Mcp => mcp::serve(),
    };
    std::process::exit(code);
}
