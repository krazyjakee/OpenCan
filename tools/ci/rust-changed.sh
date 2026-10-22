#!/bin/sh
# Set the step output `rust` to false for a pull request that changes only
# Markdown or docs/, so its Rust jobs skip their work; true otherwise. Needs a
# checkout with fetch-depth 2: the PR merge commit's first parent is its base.
set -eu
rust=true
if [ "$GITHUB_EVENT_NAME" = pull_request ] && git rev-parse -q --verify HEAD^1 >/dev/null &&
  ! git diff --name-only HEAD^1 HEAD | grep -qvE '(\.md$|^docs/)'; then
  rust=false
  echo "Only Markdown or docs/ changed; skipping the Rust checks."
fi
echo "rust=$rust" >> "$GITHUB_OUTPUT"
