# D-2045 A creature deals its power to itself and another target

See [CR 115.3, 115.7, 120.3–4, 120.7, 608.2b, 608.2h and 702.15](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- “Other” excludes the first target from the second choice. Check the
  two slots separately, including after changing targets. The second
  target may be a player, creature, planeswalker or battle.
- If the first target is illegal, it cannot deal damage. If only the
  second target is illegal, the first still deals damage to itself.
  The first target must still be a creature the caster controls.
- Use the creature's power during resolution for both amounts, with
  the creature as the source. A single simultaneous event preserves
  lifelink, replacement and prevention effects and lethal damage on
  both recipients before state-based actions.

Tests in `crates/harness/tests/forge_power_damage_pair.rs`.
