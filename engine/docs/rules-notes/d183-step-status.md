# D-183 — Conditional abilities at the beginning of a phase or step

See the November 6, 2026 rules excerpts for [triggers and main
phases](603-triggered-abilities.md), [resolution](608-resolution.md),
[status, phasing and the source of an ability](d108-phasing.md),
[ability zones](d091-zones.md), [copies](707-spell-copies.md) and
[departing players](800.4-leaving-the-game.md). The
[Forge grammar](../forge/triggers-statics-replacements-keywords.md)
distinguishes `PhaseCount$`, `PresentDefined$` and `IsPresent$`.
Invented games in `crates/harness/tests/forge_step_status.rs`.

> 110.5. A permanent’s status is its physical state. […]

> 603.2b When a phase or step begins, all abilities that trigger “at the beginning of” that phase or step trigger.

> 608.2a If a triggered ability has an intervening “if” clause, it checks whether the clause’s condition is true. […]

> 113.7a Once activated or triggered, an ability exists on the stack independently of its source. […]

- CR 110.5, 113.6, 702.26b. A tapped or untapped permanent functions
  on the battlefield. A phase trigger on a permanent card with no
  explicit zone can test its own tapped status only there. An
  already phased-out permanent is absent.
- CR 603.4, 608.2a,h. “At the beginning of [step], if this
  permanent is tapped” has an intervening condition. Check it when
  the step begins and again on resolution. An ability already on
  the stack can resolve after its source leaves. Use the last
  known status from immediately before departure. Status is not
  a characteristic. This applies to pending and copied abilities,
  to phasing out and to a permanent leaving with its owner while
  another player still controls the ability.
- CR 505.1a–b, 500.8, 603.2b. Survival uses the second main
  phase. All main phases after the first are postcombat, even
  when an extra main phase has displaced the usual one. Only
  the first of those postcombat phases is the second main phase.
  See [additional phases](d194-extra-phases.md) and D-222.
