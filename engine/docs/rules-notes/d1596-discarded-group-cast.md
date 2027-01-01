# D-1596 Cast one exiled card from a discard event

CR effective 2026-11-06. See [grouped discards](d349-discard-groups.md)
and [casting and activation](601-casting-602-activating-605-mana.md).

- CR 701.9, 603.2, 400.7. Trigger once per qualifying batch. Keep only
  the public graveyard objects for nonland cards that player discarded in
  this event, after replacements. A card in another zone, another player’s
  card or a new object from a later move cannot pay this cost.
- CR 118.12, 608.2d. On resolution the player can decline or exile one
  remaining card in this group. Each copy gets its own choice and the
  original set of identities. No card in a hidden zone is a candidate.
- CR 400.7, 601.3, 611.2a, 611.2c. Replace the original group with the
  result of the exile when granting permission. Normal timing, costs and
  restrictions apply. A land face cannot be played. The card leaving
  exile or the turn ending makes the permission unusable.

Tests in `crates/harness/tests/forge_discarded_group_cast.rs`.
