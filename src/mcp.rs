//! MCP server over stdio (JSON-RPC 2.0, one JSON object per line).
//! Lets an AI agent drive dxfplan without shelling out: validate a plan,
//! build DXF/SVG/PNG, get the room-area report, or fetch a template.
//!
//! Trust boundary: the server runs with the invoking user's privileges
//! and `plan_path` lets the MCP client read any local file the user can
//! read (through the regular-file guard + 10 MiB cap, and only the plan
//! contents are reflected in responses). That is the normal shape of a
//! stdio-local MCP server — the client is the user's own agent harness
//! (Claude Code, Cursor, Codex) — but do not expose this server to a
//! less-trusted client, and do not run it as a network service.
//!
//! Hardening (same as the sibling tools):
//! - Every input line is capped at 1 MiB. An over-long line is drained
//!   to its newline and answered with an error — the server keeps
//!   serving afterwards (a single bad line must not kill the session).
//! - Tool arguments are validated the same way as the CLI: the plan is
//!   parsed with the same size caps and validated before any output is
//!   produced. Nothing is written to disk by the MCP server — tools
//!   return their results as text/JSON in the response.
//! - No network, no file writes, no shell.

use crate::bench::run_benchmark;
use crate::plan::{Plan, template, template_names};
use crate::report::area_report;
use crate::validate::validate;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};

/// Max JSON-RPC line length (1 MiB), matching the sibling tools.
pub const MAX_LINE_BYTES: usize = 1024 * 1024;

#[derive(Debug)]
enum CappedLine {
    Line(String),
    TooLong,
    Eof,
}

fn read_capped_line<R: BufRead>(reader: &mut R) -> std::io::Result<CappedLine> {
    let mut buf = Vec::new();
    loop {
        let chunk = reader.fill_buf()?;
        if chunk.is_empty() {
            return Ok(if buf.is_empty() {
                CappedLine::Eof
            } else {
                CappedLine::Line(String::from_utf8_lossy(&buf).into_owned())
            });
        }
        let nl = chunk.iter().position(|&b| b == b'\n');
        let take = match nl {
            Some(pos) => pos + 1,
            None => chunk.len(),
        };
        if buf.len() + take > MAX_LINE_BYTES + 1 {
            return Ok(CappedLine::TooLong);
        }
        buf.extend_from_slice(&chunk[..take]);
        reader.consume(take);
        if nl.is_some() {
            break;
        }
    }
    // Strip the trailing newline (and a trailing \r for CRLF clients).
    if buf.last() == Some(&b'\n') {
        buf.pop();
    }
    if buf.last() == Some(&b'\r') {
        buf.pop();
    }
    match String::from_utf8(buf) {
        Ok(s) => Ok(CappedLine::Line(s)),
        Err(_) => Ok(CappedLine::Line(String::new())),
    }
}

/// Drain the rest of an over-long line, up to and including its newline.
/// Uses `fill_buf`/`consume` so the reader is never over-consumed.
fn drain_to_newline<R: BufRead>(reader: &mut R) {
    loop {
        let buf = match reader.fill_buf() {
            Ok(b) => b,
            Err(_) => break,
        };
        if buf.is_empty() {
            break; // EOF
        }
        match buf.iter().position(|&b| b == b'\n') {
            Some(pos) => {
                reader.consume(pos + 1);
                break;
            }
            None => {
                let n = buf.len();
                reader.consume(n);
            }
        }
    }
}

fn tool_list() -> Value {
    json!([
        {
            "name": "dxfplan_validate",
            "description": "Validate a 2D floorplan spec (JSON) and return machine-readable issues (error/warning/info). No output is written.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "plan": {"type": "object", "description": "Plan spec object (same shape as the CLI's JSON file)."},
                    "plan_path": {"type": "string", "description": "Path to a plan JSON file (alternative to plan)."}
                }
            }
        },
        {
            "name": "dxfplan_build",
            "description": "Build a validated plan into DXF R12 text (and optionally SVG). Returns the DXF text and, when requested, the SVG text. Nothing is written to disk.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "plan": {"type": "object"},
                    "plan_path": {"type": "string"},
                    "format": {"type": "string", "enum": ["dxf", "svg", "both"], "description": "Default: dxf."}
                }
            }
        },
        {
            "name": "dxfplan_report",
            "description": "Return the room-area report (per-room m² + totals) for a plan spec.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "plan": {"type": "object"},
                    "plan_path": {"type": "string"}
                }
            }
        },
        {
            "name": "dxfplan_template",
            "description": "Return a built-in template plan as JSON. Names: studio, two-bed, office.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": {"type": "string", "enum": ["studio", "two-bed", "office"]}
                }
            }
        },
        {
            "name": "dxfplan_benchmark",
            "description": "Benchmark the sample two-bedroom plan: build time, peak RSS, and the token-saving ratio (plan-spec JSON vs hand-written DXF).",
            "inputSchema": {"type": "object", "properties": {}}
        }
    ])
}

/// Resolve a plan from tool arguments: either an inline `plan` object
/// or a `plan_path`. The inline object is size-capped by serialising it
/// and checking the byte length against the spec cap.
fn resolve_plan(args: &Value) -> Result<(Plan, String), String> {
    if let Some(path) = args.get("plan_path").and_then(|v| v.as_str()) {
        let text =
            crate::util::read_file_capped(std::path::Path::new(path), crate::plan::MAX_SPEC_BYTES)?;
        let plan: Plan =
            serde_json::from_str(&text).map_err(|e| format!("invalid plan JSON: {e}"))?;
        return Ok((plan, text));
    }
    let Some(plan_value) = args.get("plan") else {
        return Err("provide either \"plan\" (object) or \"plan_path\" (string)".to_string());
    };
    let text =
        serde_json::to_string(plan_value).map_err(|e| format!("cannot serialise plan: {e}"))?;
    if text.len() as u64 > crate::plan::MAX_SPEC_BYTES {
        return Err(format!(
            "plan is too large ({} bytes, max {})",
            text.len(),
            crate::plan::MAX_SPEC_BYTES
        ));
    }
    let plan: Plan =
        serde_json::from_value(plan_value.clone()).map_err(|e| format!("invalid plan: {e}"))?;
    Ok((plan, text))
}

fn call_tool(name: &str, args: &Value) -> Value {
    match name {
        "dxfplan_validate" => match resolve_plan(args) {
            Ok((plan, _)) => {
                let report = validate(&plan);
                json!({"content": [{"type": "text", "text": serde_json::to_string_pretty(&report).unwrap_or_default()}]})
            }
            Err(e) => {
                json!({"content": [{"type": "text", "text": format!("error: {e}")}], "isError": true})
            }
        },
        "dxfplan_build" => match resolve_plan(args) {
            Ok((plan, _)) => {
                let report = validate(&plan);
                if report.summary.errors > 0 {
                    return json!({"content": [{"type": "text", "text": format!("plan is invalid ({} errors) — refusing to build:\n{}", report.summary.errors, serde_json::to_string_pretty(&report).unwrap_or_default())}], "isError": true});
                }
                let format = args.get("format").and_then(|v| v.as_str()).unwrap_or("dxf");
                let mut parts: Vec<Value> = Vec::new();
                if format == "dxf" || format == "both" {
                    match crate::dxf::write_dxf(&plan) {
                        Ok(dxf) => parts.push(json!({"type": "text", "text": dxf})),
                        Err(e) => {
                            return json!({"content": [{"type": "text", "text": format!("error: {e}")}], "isError": true});
                        }
                    }
                }
                if format == "svg" || format == "both" {
                    match crate::svg::render_svg(&plan) {
                        Ok(svg) => parts.push(json!({"type": "text", "text": svg})),
                        Err(e) => {
                            return json!({"content": [{"type": "text", "text": format!("error: {e}")}], "isError": true});
                        }
                    }
                }
                if parts.is_empty() {
                    return json!({"content": [{"type": "text", "text": "error: unknown format (use dxf, svg or both)"}], "isError": true});
                }
                json!({"content": parts})
            }
            Err(e) => {
                json!({"content": [{"type": "text", "text": format!("error: {e}")}], "isError": true})
            }
        },
        "dxfplan_report" => match resolve_plan(args) {
            Ok((plan, _)) => {
                let report = validate(&plan);
                if report.summary.errors > 0 {
                    return json!({"content": [{"type": "text", "text": format!("plan is invalid ({} errors)", report.summary.errors)}], "isError": true});
                }
                let rep = area_report(&plan);
                json!({"content": [{"type": "text", "text": serde_json::to_string_pretty(&rep).unwrap_or_default()}]})
            }
            Err(e) => {
                json!({"content": [{"type": "text", "text": format!("error: {e}")}], "isError": true})
            }
        },
        "dxfplan_template" => {
            let name = args.get("name").and_then(|v| v.as_str()).unwrap_or("");
            match template(name) {
                Some(text) => json!({"content": [{"type": "text", "text": text}]}),
                None => {
                    json!({"content": [{"type": "text", "text": format!("error: unknown template {name:?} (available: {})", template_names().join(", "))}], "isError": true})
                }
            }
        }
        "dxfplan_benchmark" => {
            let text = template("two-bed").unwrap_or_default();
            let plan: Plan = match serde_json::from_str(&text) {
                Ok(p) => p,
                Err(e) => {
                    return json!({"content": [{"type": "text", "text": format!("error: {e}")}], "isError": true});
                }
            };
            match run_benchmark(&plan, &text) {
                Ok(b) => {
                    json!({"content": [{"type": "text", "text": serde_json::to_string_pretty(&b).unwrap_or_default()}] })
                }
                Err(e) => {
                    json!({"content": [{"type": "text", "text": format!("error: {e}")}], "isError": true})
                }
            }
        }
        _ => {
            json!({"content": [{"type": "text", "text": format!("error: unknown tool {name}")}], "isError": true})
        }
    }
}

fn handle_request(req: &Value) -> Value {
    let id = req.get("id").cloned().unwrap_or(Value::Null);
    let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");
    match method {
        "initialize" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "protocolVersion": "2024-11-05",
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "dxfplan", "version": env!("CARGO_PKG_VERSION")}
            }
        }),
        "notifications/initialized" | "notifications/cancelled" => Value::Null,
        "tools/list" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {"tools": tool_list()}
        }),
        "tools/call" => {
            let params = req.get("params").cloned().unwrap_or(json!({}));
            let name = params.get("name").and_then(|n| n.as_str()).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            let result = call_tool(name, &args);
            json!({"jsonrpc": "2.0", "id": id, "result": result})
        }
        _ => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": {"code": -32601, "message": format!("method not found: {method}")}
        }),
    }
}

/// Serve MCP over stdin/stdout until stdin closes.
pub fn serve() -> i32 {
    let stdin = std::io::stdin();
    let mut reader = BufReader::new(stdin.lock());
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    loop {
        match read_capped_line(&mut reader) {
            Ok(CappedLine::Eof) => break,
            Ok(CappedLine::TooLong) => {
                drain_to_newline(&mut reader);
                let resp = json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": "request line exceeds 1 MiB"}});
                let _ = writeln!(out, "{}", serde_json::to_string(&resp).unwrap());
                let _ = out.flush();
            }
            Ok(CappedLine::Line(line)) => {
                if line.trim().is_empty() {
                    continue;
                }
                let resp = match serde_json::from_str::<Value>(&line) {
                    Ok(req) => handle_request(&req),
                    Err(e) => {
                        json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": format!("parse error: {e}")}})
                    }
                };
                if resp != Value::Null {
                    let _ = writeln!(out, "{}", serde_json::to_string(&resp).unwrap());
                    let _ = out.flush();
                }
            }
            Err(_) => break,
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bench::hand_written_dxf;

    #[test]
    fn initialize_and_list_tools() {
        let init = handle_request(
            &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}),
        );
        assert_eq!(init["result"]["serverInfo"]["name"], "dxfplan");
        let list = handle_request(
            &json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}}),
        );
        let tools = list["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 5);
        assert!(tools.iter().any(|t| t["name"] == "dxfplan_build"));
    }

    #[test]
    fn template_tool_returns_two_bed() {
        let resp = handle_request(
            &json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "dxfplan_template", "arguments": {"name": "two-bed"}}}),
        );
        let text = resp["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("Two-bedroom apartment"));
    }

    #[test]
    fn build_tool_refuses_invalid_plan() {
        let resp = handle_request(
            &json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "dxfplan_build", "arguments": {"plan": {"name": "Bad", "units": "mm", "rooms": [{"name": "A", "x": 0, "y": 0, "w": 0, "h": 10}], "walls": [], "doors": [], "windows": [], "dimensions": []}}}}),
        );
        assert_eq!(resp["result"]["isError"], true);
    }

    #[test]
    fn overlong_line_is_capped() {
        // Feed a line just over the cap through the reader: it must come
        // back as TooLong, and the next line must still be readable.
        let big = "x".repeat(MAX_LINE_BYTES + 10);
        let input = format!(
            "{big}\n{{\"jsonrpc\":\"2.0\",\"id\":9,\"method\":\"tools/list\",\"params\":{{}}}}\n"
        );
        let mut reader = BufReader::new(input.as_bytes());
        assert!(matches!(
            read_capped_line(&mut reader).unwrap(),
            CappedLine::TooLong
        ));
        drain_to_newline(&mut reader);
        match read_capped_line(&mut reader).unwrap() {
            CappedLine::Line(l) => assert!(l.contains("tools/list")),
            other => panic!("expected a line, got {other:?}"),
        }
    }

    #[test]
    fn hand_written_dxf_is_exported_for_reference() {
        // Sanity: the benchmark's reference text is non-trivial.
        assert!(hand_written_dxf().len() > 5000);
    }
}
