## What and why

<!-- What does this change, and why? Link the issue: "Fixes #123". -->

## How I tested it

<!-- Commands run, manual steps, screenshots for UI changes. -->

## Checklist

- [ ] `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings` pass
- [ ] `pnpm --dir ui lint`, `format:check`, `check` and `test` pass
- [ ] Tests added or updated (unit, integration or e2e)
- [ ] Docs updated (README, `docs/DECISIONS.md`) if behaviour or shortcuts changed
- [ ] Generated types in `ui/src/lib/api/generated/` committed if shared Rust types changed
- [ ] This touches authentication, `known_hosts` or the keyring (if yes, explain above)
