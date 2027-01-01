# D-608 — Optional mana at the beginning of each main phase

Comprehensive Rules effective November 6, 2026.
[CR 500.6–12, 505.1](d194-extra-phases.md),
[CR 603.2b, 603.3d, 603.4–5](603-triggered-abilities.md),
[CR 106.4, 605.1b, 608.2h](d413-land-mana-events.md),
[CR 113.2c, 400.7, 707.10](d346-once-per-turn-action.md),
[Forge Phase and ResolvedLimit](../forge/triggers-statics-replacements-keywords.md).

- A trigger at the beginning of a main phase with a target goes
  on the stack even though its effect can produce mana. Choose
  the opponent as the ability goes on the stack. Zero matching
  lands does not make that opponent an illegal target.
- An intervening condition about mana produced this turn
  applies as each main phase starts and again as the trigger
  resolves. Include extra main phases and copies on the stack.
  A different permanent has its own history.
- The controller decides whether to add mana on resolution.
  Count lands with the named basic land type under the
  targeted opponent's control at that point. Include nonbasic
  lands with that type. Use one color for the entire amount.
- A countered ability, a decline, or an amount of zero leaves
  a later main phase eligible. Record an action only on actual
  positive production by that ability and player this turn.

Invented games in `tests/forge_main_phase_mana.rs`.
