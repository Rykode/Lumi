#!/bin/sh
# Turns on the hooks in .githooks for this clone (git does not carry this setting with the repo).
cd "$(dirname "$0")/.." || exit 1
git config core.hooksPath .githooks
echo "Git hooks are on: pre-commit, commit-msg, pre-push."
