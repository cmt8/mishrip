# D-981 — Partial damage prevention on emblems

Read [emblems](114-emblems.md), [partial prevention](d265-prevent-amount.md)
and [Forge Effect](../forge/effects.md).

- CR 114.2–5 (2026-11-06). The emblem belongs to the receiving player and
  functions in the command zone even after the original planeswalker
  has left. References to "you" on that emblem mean its controller.
- CR 615.6, 615.10 and 616.1e–f. A static prevention effect reduces each
  applicable source's damage to each applicable recipient separately.
  "All but N" prevents max(0, remaining damage − N) each time. It never
  adds damage and has no running shield balance.
- Forge replacement abilities on effect objects default to the command
  zone in this form. An explicit battlefield zone conflicts with that
  default and must be rejected.
