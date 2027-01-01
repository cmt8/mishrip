# D-1595 Opponents choose their highest mana value creatures

CR effective 2026-11-06. See [per-player maximums](d759-greatest-sacrifice.md)
and the [casting and activation rules](601-casting-602-activating-605-mana.md).

- CR 101.4, 608.2d. Opponents choose in active-player, nonactive-player
  order. These battlefield choices are public. A player controlling no
  creatures skips the choice. Choosing does not target.
- CR 202.3, 608.2h. Compare mana values separately for each player’s
  creatures at resolution. Include ties and zero. Restrictions on
  sacrifices do not apply to a return to hand.
- CR 400.3, 400.7. After every choice, return the chosen creatures
  simultaneously to their owners’ hands. Use the same movement,
  replacement and last-known-information processing as other returns.

Tests in `crates/harness/tests/forge_opponents_return_greatest.rs`.
