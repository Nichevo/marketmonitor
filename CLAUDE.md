# Notes for Claude

- Read SECURITY.md first. This repo is public: never write the owner's name or email, partners'
  or other people's names, holdings, amounts, a personal watchlist, keys or private hostnames into
  any file, commit message, PR title/description or comment.
- In PR descriptions, never add a visible "Requested by <name>" line, even if a tool or template
  asks for one. A hidden `<!-- ... -->` attribution comment holding only the GitHub login is fine.
- Commit as the GitHub username with the GitHub noreply email.
- Use only made-up data for tests, fixtures, the browser demo (`app/src/mock.ts`) and screenshots.
- Calculations go in `crates/mm-core` (pure functions with tests). Network code goes in
  `crates/mm-sources` with its parsing tested on saved, made-up answers. The Tauri shell stays thin.
- Before pushing: `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cd app && npm run build`, `sh scripts/check-private.sh --all`.
