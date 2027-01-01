# D-815 — Exchange the source or sacrifice it

Read [resolution](608-resolution.md) and [control exchange](d814-exchange-control.md).

- CR 101.1, 603.3d and 608.2b (2026-11-06). A trigger with up to one
  target can go on the stack with no targets. An explicit instruction to
  resolve even if the target becomes illegal overrides the normal rule
  for an ability with no remaining legal targets. The illegal target
  still cannot be affected.
- CR 113.7a, 400.7, 701.12a–b and 701.21a. Attempt the exchange with the
  original source. On failure only the controller of the ability tries
  to sacrifice that object. It must still be a permanent they control.
- Forge combines CantFizzle on ExchangeControl with a conditional
  sacrifice of the source. Require that whole chain. A missing target
  must skip the exchange alone, leaving the sacrifice to resolve.
