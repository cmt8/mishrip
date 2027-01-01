# D-592 — An opponent's choice to allow a draw or take damage

Comprehensive Rules effective November 6, 2026.
[CR 603.3d, 608.2b–d, 608.2h](608-resolution.md),
[CR 701.17, 400.7](d375-milled-return.md),
[CR 101.2, 121.4](d438-draw-limits.md).

- Choose the opponent as the triggered ability goes onto the
  stack. The same opponent chooses which instruction to perform
  at resolution. A prohibition on drawing can remove that option.
  An empty library alone does not make drawing illegal.
- If the opponent declines, mill first. Sum mana values only
  for cards milled in this instruction. Use all cards milled if
  fewer than the specified count remain. A replacement moving
  them to another public zone still permits counting them.
- The source of the ability deals the damage to the same opponent
  without another target choice. It can do so even after leaving
  the battlefield. Process damage replacements normally.

Invented games in `tests/forge_opponent_mill_damage.rs`.
