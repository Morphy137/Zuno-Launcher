---
name: zuno-gpui-windows
description: Implement or review Zuno Launcher GPUI components and Windows shell integration, including windows, DPI, input, and rendering.
---

# Zuno GPUI and Windows

Read the repository AGENTS.md and relevant entries in docs/decisions.md before changing behavior. Zuno is native Rust, not a browser app. Inspect current code and Cargo.toml for pinned GPUI APIs rather than assuming current upstream APIs apply.

- Keep UI-independent logic in zuno-core, GPUI and Win32 integration in zuno-shell, reusable components in zuno-ui, and product composition in zuno-app.
- Respect the patched GPUI Windows backend in vendor and its reproducible patches. Do not replace or upgrade it casually; frame_waker is essential to idle behavior.
- Reuse resource theme tokens and localize user-facing text in en and es. Match the design files and existing components.
- For native window changes, check per-monitor DPI, focus, hit testing, monitor geometry and lifetime of Win32 resources where relevant. Keep blocking work off the UI thread.
- Verify the affected interaction on Windows where feasible and run only relevant tests; do not claim unperformed mixed-DPI or accessibility validation.
