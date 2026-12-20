---
name: zuno-performance-motion
description: Improve or review Zuno Launcher animation smoothness, frame scheduling, and CPU or GPU performance in its native GPUI Windows application.
---

# Zuno performance and motion

Read AGENTS.md and the relevant motion decisions in docs/decisions.md; inspect the existing interaction before tuning it. Favor smooth, responsive movement consistent with Zuno's existing design, not decorative continuous animation.

## Find the existing mechanism

Start with crates/zuno-ui/src/motion.rs, crates/zuno-app/src/dock/motion.rs and dock/tokens.rs, then trace the affected dock, hub, or widget interaction. Reuse existing transition and motion tokens and verify their actual behavior; do not assume a CSS or wgpu stack. The dock and hub already request animation frames while motion runs. GPUI's patched Windows backend sleeps without frame demand.

## Improve and validate

- Measure the current interaction and identify whether visible stutter comes from frame cadence, UI-thread work, rendering, or timing/easing before changing it. Compare on the same machine and release configuration, recording refresh rate and frame timing when available.
- Use elapsed time and existing animation primitives to avoid frame-rate-dependent speed; avoid restarting transitions on ordinary rerenders and preserve continuity when an animation reverses or its target changes.
- Schedule frames only for active, visible work and stop when transitions finish. Keep costly work off the UI thread and avoid repeated allocations or GPU resource recreation in frame paths.
- Honor Zuno's full, reduced and disabled motion choices and Windows animation settings as resolved by existing code. Preserve useful state changes when motion is disabled.
- Inspect the actual interaction at normal and high refresh rates when available, including rapid reversals, hide/show and idle after completion. Compare CPU use at rest as well as visual smoothness; do not claim unmeasured GPU or frame improvements.
- Run targeted tests for changed motion logic and verify relevant behavior manually when possible. ZUNO_PERF=1 enables existing timing logs; use appropriate Windows profiling tools if needed.
