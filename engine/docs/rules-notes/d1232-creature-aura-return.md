# D-1232 — Returning Auras that can enchant creatures

Comprehensive Rules effective November 6, 2026.
See [CR 303.4a–g, 702.5](303-auras-613-control.md),
[CR 608.2c,d,h](608-resolution.md), and
[the entry attachment rules](d1090-enter-attached-to-source.md).

- On resolution, find the Aura cards currently in the controller's
  graveyard. For each, the entering Aura's controller chooses one legal
  host on the battlefield. This instruction further requires the host
  to be a creature. A broader enchant permission cannot waive that
  restriction. The host must also satisfy every enchant ability.
- These choices do not target. Shroud does not prevent choosing a
  creature. Protection can prevent it. A player, graveyard creature
  card or noncreature permanent cannot be chosen this way.
- A card without a legal host stays in the graveyard. Make all the
  choices before any cards enter. The rest enter together attached
  to the chosen creatures. Several Auras may enchant the same creature.

Invented games in `tests/forge_creature_aura_return.rs`.
