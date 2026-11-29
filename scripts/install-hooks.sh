#!/usr/bin/env bash
# Copies the committed git hooks into the repository's hooks directory (pre-push stays local: it
# names a private string). Asks git where that is, so a worktree installs them too.
cd "$(git rev-parse --show-toplevel)" || exit 1
hooks=$(git rev-parse --git-path hooks)
mkdir -p "$hooks"
cp scripts/git-hooks/pre-commit scripts/git-hooks/commit-msg "$hooks/" && chmod +x "$hooks/pre-commit" "$hooks/commit-msg" && echo "hooks installed in $hooks"
