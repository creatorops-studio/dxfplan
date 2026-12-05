# Anti-REA notes — dxfplan

REA = an AI-agent framework (LLM + Ghidra/ILSpy + SMT solver) reversing
a binary into clean source in minutes.

## What applies here

The free core of dxfplan is open source (MIT) — there is nothing to
hide in it, and the source is public on GitHub. Anti-REA measures
therefore protect the **future Pro part** (license check, Pro
assets/templates), not the open core.

Free layers shipped in v0.1.0:

1. **Strip symbols** — release profile `strip = true`. Verified:
   `nm target/release/dxfplan` reports "no symbols", `file` reports
   "stripped".
2. **Release profile** — `lto = "fat"` + `codegen-units = 1` in
   `Cargo.toml`.
3. **No secrets in the binary** — checked by the `upload-security-audit`
   gate before every push: `rg` secret scan over source, staged files
   and the release binary, plus a `strings` scan of the binary.
4. **Online license check for Pro later** — not built yet (Pro starts
   only after all 20 free apps are done, per the department order).
5. **Pro assets server-side** — Pro templates/presets will live in the
   Cloud API or on the server, never in the free build.

## Honest limit

No measure makes a binary invulnerable. The goal is to raise the cost
of automated reverse engineering above the value of cloning the tool.
The free core is public by design; what is protected is the Pro
license check and Pro-only assets.
