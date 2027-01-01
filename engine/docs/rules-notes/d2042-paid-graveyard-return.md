# D-2042 Pay X to return creatures from a damaged player's graveyard

See [CR 107.3, 115.3, 115.7, 118.5, 118.12, 601.2c, 603.3d, 603.12, 608.2b](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[reflexive X](d503-reflexive-x.md) and
[combined target costs](d844-total-value.md).

- Damage identifies the player. The initial trigger has no
  targets. Its controller may pay X on resolution. Paying zero
  is a payment, which can still trigger the reflexive ability.
- Keep the recipient of the damage and the amount paid separately.
  As the reflexive trigger goes on the stack, restrict all targets
  to creature cards in that player's graveyard and their combined
  mana value to at most X. A copy carries both facts.
- Resolve legal targets together under the trigger controller's
  control. The movement of one target doesn't invalidate the rest.

Tests in `crates/harness/tests/forge_paid_graveyard_return.rs`.
