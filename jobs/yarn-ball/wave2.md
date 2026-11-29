# Wave 2: land the generators

Read this, `jobs/yarn-ball/prompt.md` and `jobs/yarn-ball/inventory.md` first. Wave 1 measured;
this wave reduces the code.

## Ownership

You own exactly the files named in your task. Nobody else edits them, and you edit nothing else —
in particular not `map/`, not `scripts/`, not `tests/data/*.tsv`, not another wave's files. If a
change needs a file you do not own, write it in your report instead of making it.

## How to work

- Keep every witness row unchanged. A row may not move: not one bit, not one tick, not one event
  in a write log. If a row moves, the fold is wrong — revert that hunk and report it.
- Run tests before you say done, with your own target dir:
  `cd engine && PATH=/d/rust/cargo/bin:$PATH RUSTUP_HOME=D:/rust/rustup CARGO_HOME=D:/rust/cargo CARGO_TARGET_DIR=D:/path-tracing-target/w2-<yourname> cargo test --offline -p law --lib`
  and any `--test jar <filter>` your files are witnessed by.
- Two attempts at a failure, then revert that hunk and report the exact row and delta. Do not
  weaken a test, do not add a tolerance, do not special-case a value to make it pass.
- Delete what your fold makes dead, in the same edit. No commented-out code, no re-exports of
  removed symbols, no `#[allow]` to silence a warning you caused.
- No new dependency, no `unsafe` that was not there, no change to a public signature outside your
  files.
- Do not commit, do not push, do not touch `map/`.

## What you return

Write `jobs/yarn-ball/<yourname>.md`: the generator in a form a programmer could write, every file
you changed with before/after code lines (`PER_FILE=1 perl scripts/law-lines.pl`), the rows that
prove each fold, and anything you found that a different wave should own.

Your reply: at most 15 lines — the generator in one sentence, lines before → after, which rows you
ran and their result, and the single riskiest thing you touched. No tables, no restating this file.
