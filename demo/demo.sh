#!/bin/sh
# Demo: build the sample two-bedroom floorplan end to end. Run from the repo root:
#   ./demo/demo.sh
# Requires a debug or release build: cargo build (or cargo build --release)
set -e
BIN="${BIN:-./target/debug/dxfplan}"
if [ ! -x "$BIN" ]; then
  echo "building first..."
  cargo build --quiet
fi
cd "$(dirname "$0")/.."
echo "\$ dxfplan template two-bed > /tmp/plan.json"
"$BIN" template two-bed > /tmp/plan.json
echo
echo "\$ dxfplan validate /tmp/plan.json"
"$BIN" validate /tmp/plan.json
echo
echo "\$ dxfplan build /tmp/plan.json -o /tmp/plan.dxf --svg /tmp/plan.svg --png /tmp/plan.png"
"$BIN" build /tmp/plan.json -o /tmp/plan.dxf --svg /tmp/plan.svg --png /tmp/plan.png
echo
echo "\$ dxfplan report /tmp/plan.json"
"$BIN" report /tmp/plan.json
echo
echo "\$ dxfplan benchmark /tmp/plan.json | head -20"
"$BIN" benchmark /tmp/plan.json | head -20
