#!/usr/bin/env bash
# Resolve oneworld's docs: take HEAD, correct the component row, add the bullet, re-quote.
set -e
cd "/c/Users/PASCAL/.vibe/worktrees/path tracing-7be3aab47ff2/untangle-yarn-duplicates"
export PATH="/d/rust/cargo/bin:$PATH"
git checkout HEAD -- README.md map/now.md
perl -0pi -e 's/her own Wheel/her own `Wheel`/' map/now.md || true
perl -0pi -e 's/\| `calendar::Wheel` and its entries \| `Flying` offline \| zero wake-ups, 100,000 ticks; `sim` holds two classes a tick, `MobWorld` one \|/| `calendar::Wheel` and its entries | `Flying` offline | zero wake-ups, 100,000 ticks; one `SimWorld`, three columns (`Cell`, `Fluid`, `Mob`) |/' map/now.md
grep -c "one \`SimWorld\`, three columns" map/now.md
