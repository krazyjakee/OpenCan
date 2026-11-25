## Summary

<!-- Briefly describe what this pull request changes and why. -->

Closes #

## Checklist

- [ ] **Clean-room assets:** No original Worms 2 binaries, artwork, audio, movies, decoded caches, or screenshots containing original game artwork are included (`docs/RELEASE_ALLOWLIST.md`).
- [ ] **Policy & docs checks:** `python3 tools/reference/client_policy.py` and `python3 tools/reference/doc_links.py` pass (and `python3 -m unittest discover -s tools/reference/tests` when changing tools or docs).
- [ ] **Rust checks:** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` pass (including `cargo test --locked -p w2-client desktop_workflow` for desktop/UI flows).
- [ ] **Changelog & compatibility:** `CHANGELOG.md` is updated if this change is user-facing, and rules/protocol versions are bumped if gameplay or network compatibility changed.
