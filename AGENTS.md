# AGENTS.md

Guidance for AI agents working on Zuno Launcher.

## Project
Windows app hub + widget layer (see `README.md`). Product decisions live in
`docs/decisions.md` — read it before any feature work and keep it updated when a decision changes.

## Core constraints
- Branches: `main` (releases) and `development` (integration) only. Branch tasks from
  `development` as `feature/`, `fix/`, `refactor/` or `chore/`. Never commit to `main`.
- Conventional Commits in English. **Never** add `Co-authored-by` or AI/tool attribution.
- Code, identifiers and comments in English. Comment only non-obvious logic.
- Never hardcode user-facing strings: use the localization dictionaries (`en` default, `es`).
- Performance is a feature: keep idle CPU near zero and memory low; heavy work in Rust.
- Run only the tests/linters related to the code you changed.

## Layout
- `design/` — OpenPencil design files (source of truth for the visual prototype).
- `docs/` — decisions and technical notes.
