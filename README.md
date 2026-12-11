# dxfplan

**dxfplan — AutoCAD-style 2D floorplan drafting for AI Agents: Turn one JSON spec into a valid DXF 2D floorplan — walls, doors, windows, rooms and dimensions, validated before writing — with 3.7× fewer tokens than hand-written DXF. Offline, fast, and free.**

[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](https://opensource.org/licenses/MIT)

dxfplan is a free, open-source, fully offline Rust CLI that generates **2D floorplans as DXF R12 files** from a single JSON spec — plus SVG/PNG previews and a room-area report. It is built for AI agents: instead of hand-writing hundreds of DXF group-code lines (and getting them wrong), an agent writes one small JSON plan and gets a valid, validated floorplan back.

![dxfplan demo](demo/demo.gif)

> **What dxfplan is NOT.** This is a **draft, visualisation and validation tool for 2D floorplans**. It is NOT a substitute for CAD software or a licensed architect. Its output is NOT construction-ready, permit-ready, architect-grade, and it makes NO claim about building-code compliance. It reads and writes **DXF only** — never DWG (a proprietary format). Always have a qualified professional review any plan before building anything.

Product page: https://creatorops-studio.com/products/dxfplan/

## Install

```sh
cargo install --git https://github.com/creatorops-studio/dxfplan
```

Or download the Linux x86_64 binary from the [v0.1.0 release](https://github.com/creatorops-studio/dxfplan/releases/tag/v0.1.0) and put it on your `PATH`.

Requires no network, no API key, no account. The binary is a single static executable.

## Quickstart (1 minute)

```sh
# 1. Get a template plan (studio, two-bed, office)
dxfplan template two-bed > plan.json

# 2. Validate it — machine-readable issues, exit 2 when invalid
dxfplan validate plan.json

# 3. Build the DXF (+ SVG and PNG previews)
dxfplan build plan.json -o plan.dxf --svg plan.svg --png plan.png

# 4. Room-area report
dxfplan report plan.json
```

```
Plan: Two-bedroom apartment
Rooms: 2  Walls: 5  Doors: 2  Windows: 3
Room                          Width     Height    Area (m²)
Living                       5000.0     4000.0        20.00
Bedroom                      3500.0     4000.0        14.00
Total area: 34.00 m²
```

Open `plan.dxf` in AutoCAD, LibreCAD, QCAD or LibreOffice Draw — it is a plain DXF R12 (AC1009) file with `$INSUNITS` set from the plan's units and `$DWGCODEPAGE` UTF-8.

## The plan spec

One JSON file. Units are `mm` (default), `m`, `ft` or `in`.

```json
{
  "name": "Two-bedroom apartment",
  "units": "mm",
  "rooms": [
    { "name": "Living", "x": 0, "y": 0, "w": 5000, "h": 4000 },
    { "name": "Bedroom", "x": 5000, "y": 0, "w": 3500, "h": 4000 }
  ],
  "walls": [
    { "x1": 0, "y1": 0, "x2": 8500, "y2": 0, "thickness": 200 },
    { "x1": 8500, "y1": 0, "x2": 8500, "y2": 4000, "thickness": 200 },
    { "x1": 8500, "y1": 4000, "x2": 0, "y2": 4000, "thickness": 200 },
    { "x1": 0, "y1": 4000, "x2": 0, "y2": 0, "thickness": 200 },
    { "x1": 5000, "y1": 0, "x2": 5000, "y2": 4000, "thickness": 120 }
  ],
  "doors": [
    { "wall": 0, "offset": 600, "width": 900, "swing": "left" },
    { "wall": 4, "offset": 1500, "width": 800, "swing": "right" }
  ],
  "windows": [
    { "wall": 2, "offset": 1000, "width": 1500 },
    { "wall": 2, "offset": 5500, "width": 1500 },
    { "wall": 3, "offset": 1000, "width": 1200 }
  ],
  "dimensions": [
    { "x1": 0, "y1": 0, "x2": 8500, "y2": 0, "offset": 400 },
    { "x1": 8500, "y1": 0, "x2": 8500, "y2": 4000, "offset": 400 }
  ]
}
```

- **Rooms** are axis-aligned rectangles with unique names; the report gives each room's area in m².
- **Walls** are segments with a thickness (default 200). Doors and windows cut openings in them.
- **Doors** sit on a wall at an `offset` from the wall's start, with a `width` and a `swing` (`left`, `right`, `none`) — drawn as a 90° swing arc + leaf.
- **Windows** sit on a wall the same way, drawn as two parallel lines inside the opening.
- **Dimensions** measure between two points; the dimension line is drawn parallel to the measured segment, `offset` units away on the side farthest from the plan's centre, with extension lines, arrow ticks and a label (custom `label`, or the measured distance).

## Validation (the build gate)

`dxfplan build` validates the plan first and **writes nothing** when the plan has errors — no broken DXF, ever. `dxfplan validate` prints every issue with a code, a message and a fix suggestion (JSON with `--json`).

Checks include: rooms that overlap, openings that run off their wall or overlap each other, openings pointing at a wall that does not exist, duplicate room names, zero-size rooms/walls/openings, non-finite numbers, coordinates beyond ±1,000,000 units, control characters in names, and count caps (1,000 rooms / 10,000 walls / 10,000 openings / 10,000 dimensions). A plan over a count cap is refused immediately, without running the (quadratic) overlap checks on it.

## MCP server (for AI agents)

```sh
dxfplan mcp
```

A JSON-RPC 2.0 server over stdio (one object per line), protocol version `2024-11-05`. Five tools:

| Tool | What it does |
|---|---|
| `dxfplan_validate` | Validate a plan object (or `plan_path`) and return the issue report |
| `dxfplan_build` | Build a validated plan and return the DXF text (and SVG with `format: "both"`) |
| `dxfplan_report` | Return the room-area report as JSON |
| `dxfplan_template` | Return a built-in template (`studio`, `two-bed`, `office`) |
| `dxfplan_benchmark` | Run the benchmark below and return the numbers |

The server writes nothing to disk. Input lines are capped at 1 MiB; an over-long line is answered with an error and the server keeps serving.

> **Trust boundary:** the MCP server runs with your privileges, and `plan_path` lets the MCP client read any local file you can read (through the regular-file guard + 10 MB cap; only the plan contents are reflected in responses). That is the normal shape of a stdio-local MCP server — the client is your own agent harness — but do not expose this server to a less-trusted client, and do not run it as a network service.

## Benchmarks (measured, not claimed)

`dxfplan benchmark examples/plan.json` on the sample two-bedroom plan (Linux x86_64, release build):

| | Measured |
|---|---|
| Build (DXF + SVG + PNG), mean of 3 runs | **88.0 ms** |
| Peak RSS | **17.4 MB** |
| DXF output | 6,409 B (70 LINEs, 2 ARCs, 6 TEXTs, 5 layers) |
| SVG output | 4,435 B |
| PNG output | 137,626 B (1,600 × 858 px) |
| Plan-spec JSON | **402 tokens** |
| Hand-written DXF for the same plan | **1,500 tokens** |
| **Token saving** | **3.7× fewer tokens** |

Token estimate: characters / 4, the same approximation used across our tools. The hand-written DXF is the complete, valid R12 file for the same floorplan (header, tables, all 78 entities — stored as compact tuples in `src/bench.rs` and expanded to full group-code text; the token count is measured on the expanded text, and the test suite verifies its entity counts match the tool's own output). A hand-written Python ezdxf script for the same plan would be roughly 1,500–3,000 tokens by the same measure.

## Security

- No network access anywhere in the code (no HTTP client, no sockets). Fully offline.
- Every input file is opened through a regular-file guard (no FIFOs, devices or symlinks to either), reads are size-capped (10 MB plan spec), and the output is never allowed to overwrite its own input (including through symlinks/hardlinks).
- All plan numbers are checked finite and in range before any geometry runs; DXF text is sanitised (`%` can never trigger DXF's `%%c`/`%%d` control sequences; control characters are stripped); SVG text is XML-escaped.
- The MCP server caps input lines at 1 MiB and drains over-long lines instead of dying on them.
- Full audit: `~/workspace/security-audits/dxfplan/run-1/` (Gate 1 secret scan + Gate 2 manual review with an independent hunter). One medium finding was fixed before release (quadratic validation: a 100,000-room plan took 53 s; now refused in 0.04 s).

## Anti-REA

The free core is open source (MIT), so there is nothing to hide in it. The binary itself ships stripped (`strip = true`, `lto = "fat"`, `codegen-units = 1`), contains no secrets, and any future Pro assets/license checks live server-side — never in the free build. No measure makes a binary invulnerable; the goal is to make automated reverse engineering cost more than cloning is worth.

## Commercial use

The free tool is MIT licensed. A separate Commercial License (closed-source Pro, per-seat subscription) is drafted at `docs/COMMERCIAL-LICENSE.md` — it is a **draft, not legal advice**, and needs a lawyer's review before any Pro sale.

## License

MIT — see [LICENSE](LICENSE).
