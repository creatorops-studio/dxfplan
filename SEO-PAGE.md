# SEO page content — dxfplan (for https://creatorops-studio.pages.dev/products/dxfplan)
# Prepared by the free-round builder. The SEO team adds this page to the
# website AFTER the repo is live. Do not publish before the repo exists.

## Page meta
- Slug: /products/dxfplan
- Title: dxfplan — Free Open-Source 2D Floorplan Generator CLI for AI Agents | CreatorOps Studio
- Meta description: Turn one JSON spec into a valid DXF 2D floorplan — walls, doors, windows, rooms and dimensions, validated before writing — with a free offline Rust CLI. MCP server for Claude Code, Cursor & Codex. No cloud, no API key. MIT licensed.
- Keywords: dxf generator, floorplan generator cli, 2d floorplan dxf, autocad floorplan ai, dxf floorplan rust, mcp floorplan, claude code dxf, floorplan svg png cli
- Canonical: https://creatorops-studio.pages.dev/products/dxfplan
- Repo: https://github.com/creatorops-studio/dxfplan

## JSON-LD (SoftwareApplication)
```json
{
  "@context": "https://schema.org",
  "@type": "SoftwareApplication",
  "name": "dxfplan",
  "applicationCategory": "DeveloperApplication",
  "operatingSystem": "Windows, macOS, Linux",
  "offers": {"@type": "Offer", "price": "0", "priceCurrency": "USD"},
  "license": "https://opensource.org/licenses/MIT",
  "programmingLanguage": "Rust",
  "url": "https://creatorops-studio.pages.dev/products/dxfplan",
  "downloadUrl": "https://github.com/creatorops-studio/dxfplan",
  "softwareVersion": "0.1.0",
  "description": "Free open-source 2D floorplan generator CLI for AI agents — valid DXF R12 floorplans from one JSON spec, offline, in Rust. MCP server included."
}
```

## H1
dxfplan — Free Open-Source 2D Floorplan Generator CLI for AI Agents

## Intro (answers the search query in the first paragraph — OPTIMIZED hook, boss chốt 5 Dec 2026 17:00, use verbatim)
dxfplan — AutoCAD-style 2D floorplan drafting for AI Agents: Turn one JSON spec into a valid DXF 2D floorplan — walls, doors, windows, rooms and dimensions, validated before writing — with 3.7× fewer tokens than hand-written DXF. Offline, fast, and free.

## H2 sections
### One JSON spec, one valid DXF
`dxfplan template two-bed > plan.json`, edit the rooms/walls/doors/windows, then `dxfplan build plan.json -o plan.dxf`. The output is a plain DXF R12 file (AC1009) that opens in AutoCAD, LibreCAD, QCAD and LibreOffice Draw — walls as rectangles with door/window openings, door swing arcs, room outlines with names and areas in m², and dimension lines with extension lines and arrow ticks.

### Validated before writing — no broken DXF, ever
`dxfplan build` validates first and writes nothing when the plan has errors: rooms that overlap, openings that run off their wall or overlap each other, openings pointing at a wall that does not exist, duplicate room names, zero-size geometry, non-finite numbers. `dxfplan validate` prints every issue with a code, a message and a fix suggestion (JSON with `--json`).

### Built for AI agents first
MCP server with five tools (`dxfplan_validate`, `dxfplan_build`, `dxfplan_report`, `dxfplan_template`, `dxfplan_benchmark`). A two-bedroom plan that used to cost an agent 1,500 tokens of hand-written DXF group codes now costs 402 tokens of plan-spec JSON (3.7× saving, measured — see the repo README for the full benchmark and how the hand-written DXF was counted).

### What it is not (read this before you build anything)
dxfplan is a draft, visualisation and validation tool for 2D floorplans. It is NOT a substitute for CAD software or a licensed architect, and its output is NOT construction-ready, permit-ready, architect-grade, and makes NO claim about building-code compliance. It reads and writes DXF only — never DWG. Always have a qualified professional review any plan before building anything.

### Free, offline, MIT
Single static binary, no cloud, no account. Free core is the full 2D floorplan generator; Pro (coming later, $10–29/month) adds template packs, batch/CI features and a Cloud API.

## FAQ (for the page + AI search)
- **Is dxfplan really free?** Yes — MIT licensed, free core forever. Pro is a separate paid tier for template packs/batch/API features.
- **Does it work offline?** Yes. 100% local; no network calls at all in the free build.
- **Can it read or write DWG files?** No — DXF only, by design. DWG is a proprietary format.
- **Is the output construction-ready?** No — this is a draft/visualisation/validation tool. Its output is not construction-ready, permit-ready or architect-grade, and it makes no building-code claims. Have a qualified professional review any plan before building.
- **Which CAD programs open the DXF?** Any program that reads DXF R12 (AC1009): AutoCAD, LibreCAD, QCAD, LibreOffice Draw, and others. `$INSUNITS` is set from the plan's units and `$DWGCODEPAGE` is UTF-8.
- **How do I use it with Claude Code?** Add the MCP server block from the repo README to your MCP config; the agent gets `dxfplan_validate`, `dxfplan_build`, `dxfplan_report`, `dxfplan_template`, `dxfplan_benchmark`.

## Screenshots / media to capture for the page
- Terminal: `template` + `validate` + `build` + `report` on the two-bedroom sample (demo GIF in the repo).
- The rendered PNG preview of the two-bedroom plan (walls, door swings, windows, room areas, dimensions).
- Terminal: `benchmark` output (88 ms, 3.7× token saving).
