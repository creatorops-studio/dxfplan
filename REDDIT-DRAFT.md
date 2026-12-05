# Reddit drafts — dxfplan
# DRAFT ONLY. DO NOT POST. Posting needs the boss's approval (Reddit
# account u/IKnowSecretOfLife — main chat handles posting).
#
# Rules VERIFIED 5 Dec 2026 by a read-only browser check of the rule
# pages (verbatim) for the subs below. Re-check at posting time; rules change.
# - r/opensource: ALLOWED with conditions (self-promo <10% of posts;
#   repo must have an OSI LICENSE file — MIT, OK; take part in the
#   discussion afterwards; flair "Promotional"). TIMING: the account
#   already has ONE combined promo post for the first 3 tools — do NOT
#   post this dxfplan post until that post has aged AND the account has
#   made community contributions in between, or the <10% rule breaks.
#   Check the account's promo ratio at posting time. The combined post
#   stays as the first 3 tools only (boss approved it as such) — dxfplan
#   gets its own LATER post, it is NOT added to the combined post.
# - r/rust: NO standalone showcase now. No "Showcase" flair exists; Rule 7
#   (No Code Dump) + the 4-month rule: this tool launched 5 Dec 2026, so
#   it fails the 4-month condition. Use the combined comment in the
#   weekly "What's Everyone Working on This Week?" thread instead — see
#   REDDIT-DRAFT-COMBINED.md (add dxfplan to that comment if it is still
#   the same week, otherwise its own short comment). Revisit a standalone
#   post after 4 months of regular development + a full write-up
#   (README does not count).
# - r/architecture, r/AutoCAD, r/floorplan, r/cad, r/Floorplans: RULES
#   NOT CHECKED YET — do NOT post until verified the same way as the
#   others. No draft post below for these subs until then.
#
# The old pattern (r/rust Showcase post, standalone r/opensource post
# right after the combined post) is DROPPED — it breaks the rules above.
# Do not use it.

## r/opensource — LATER post (flair: Promotional; only after the combined 3-tool post has aged + community contributions in between)

**Title:**
dxfplan — free open-source 2D floorplan generator: one JSON spec in, a valid DXF out, offline, Rust + MCP

**Body:**
I built this — a free (MIT) offline 2D floorplan generator in Rust. Write one JSON spec (rooms, walls, doors, windows, dimensions) and get a valid DXF R12 floorplan out, plus SVG/PNG previews and a room-area report. It validates the plan first and writes nothing when the plan has errors (overlapping rooms, openings off their wall, bad wall references). MCP server with 5 tools for Claude Code / Cursor / Codex.

dxfplan — AutoCAD-style 2D floorplan drafting for AI Agents: Turn one JSON spec into a valid DXF 2D floorplan — walls, doors, windows, rooms and dimensions, validated before writing — with 3.7× fewer tokens than hand-written DXF. Offline, fast, and free. (3.7× measured on the two-bedroom sample in the repo: 402 tokens of plan-spec JSON vs 1,500 tokens of hand-written DXF group codes for the same floorplan.)

Two things to be explicit about: this is DXF only, never DWG; and it is a draft/visualisation/validation tool — NOT construction-ready, NOT permit-ready, NOT architect-grade, and it makes no building-code claims. The README says so prominently. Have a professional review any plan before building anything.

Quickstart:
```
cargo install --git https://github.com/creatorops-studio/dxfplan
dxfplan template two-bed > plan.json
dxfplan build plan.json -o plan.dxf --svg plan.svg --png plan.png
```

Repo: https://github.com/creatorops-studio/dxfplan

## r/rust — weekly thread comment ONLY (no standalone post)

**Where:** the current week's stickied "What's Everyone Working on This Week?" thread in r/rust. Post as ONE short comment (do not post a separate comment per tool — the first 3 tools share one combined comment in the parent file; add dxfplan to that comment if it is still the same week, otherwise its own short comment).

**Comment:**
This week I also shipped dxfplan — AutoCAD-style 2D floorplan drafting for AI Agents: a tiny Rust CLI that turns one JSON spec into a valid DXF R12 floorplan (walls, doors, windows, rooms, dimensions), validated before writing, with SVG/PNG previews and an MCP server, offline, 3.7× fewer tokens than hand-written DXF (measured). DXF only, never DWG — and a draft tool, not construction-ready. https://github.com/creatorops-studio/dxfplan

**Why a comment, not a post:** r/rust Rule 7 + the 4-month rule — this tool launched 5 Dec 2026, so a standalone showcase post would fail the rules (no "Showcase" flair exists; apps are "not on-topic" unless they are libraries/tools for Rust programmers developed regularly for 4+ months with a full write-up). Revisit a standalone r/rust post after 4 months of regular development + a full write-up.
