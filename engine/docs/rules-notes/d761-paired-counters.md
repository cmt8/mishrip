# D-761 — Two kinds of counters on the same target

Comprehensive Rules effective November 6, 2026.
[CR 603.12, 603.3d](d106-reflexive-and-lasting-triggers.md),
[CR 107.14, 122.1](d096-player-counters.md),
[CR 122.1b](d101-rule-counters.md),
[CR 608.2b](d133-fight.md),
[Forge PutCounterAll](../forge/effects.md).

- An attack trigger can offer an energy payment as it resolves.
  Only paying creates the reflexive trigger. Choose its target
  when putting that trigger on the stack.
- Recheck legality at resolution. Two kinds of counters on the
  same target are one instruction. No player gets priority
  between them. The two kinds can have different quantities.
- A keyword counter grants its keyword while it remains on
  the creature. An instruction that adds a subtype after placing
  counters affects the same target. It can last beyond the turn.

Invented games in the harness test forge_paired_counters.rs.
