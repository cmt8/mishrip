# D-1609 Price extra targets and divide X damage on resolution

See [strive](d736-strive.md), [CR 107.1, 115.3, 118.9d, 120.8,
601.2b–h, 608.2b and 707.10](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and the [2017-11-17 rulings on even damage division](https://www.mtg.wtf/card/m12/131/Fireball).

- Choose X before targets. Each distinct target beyond the first
  adds one full instance of the specified mana cost. Apply reductions
  to the combined cost. A later illegal target does not refund mana.
- An automatic even division involves no assignment choice. Zero
  targets is legal and X can be smaller than the number of targets.
  Divide by the number still legal at resolution and round down.
  Deal all nonzero shares simultaneously. A copy retains X and does
  not pay the extra costs again.
- For investigations based on a group of targeted players, count the
  creatures controlled by the legal players once, then investigate that
  many times. Each investigation creates its own Clue.

Tests in `crates/harness/tests/forge_extra_target_cost.rs`.
