# Security policy

## Reporting a vulnerability

Do not open a public issue. Email the maintainer via the contact listed on
https://creatorops-studio.pages.dev and describe the issue, the affected
version, and steps to reproduce. We will acknowledge within 5 business days.

## Scope notes

- This tool reads a plan-spec JSON file you point it at and writes DXF,
  SVG and PNG files you point it at. It never uploads anything anywhere:
  the free build makes zero network calls.
- It reads and writes **DXF only** — never DWG.
- It never executes code from a plan file. Plan names and labels are
  treated as untrusted text and sanitised before they reach DXF, SVG or
  the terminal.
- The MCP server runs over stdio with your privileges; see the trust
  boundary note in the README's MCP section.
- Audit history: `~/workspace/security-audits/dxfplan/run-1/` (5 confirmed
  findings, all fixed before the v0.1.0 release; 5 needs_validation items
  open).
