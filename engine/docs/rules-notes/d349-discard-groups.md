# D-349 — One or more cards discarded by a player

Comprehensive Rules, November 6, 2026.
[CR 603.2c, 603.2g, 603.3](603-triggered-abilities.md),
[CR 608.2e, 101.4](d115-for-each.md),
[discard type information](d347-discard-types.md) and
[one trigger per turn](d112-zone-change-triggers.md).

- A single discard of several cards is one event for the
  discarding player. In a simultaneous group each player who
  discards has their own count. Two instructions that each
  discard cause two separate events even during one resolution.
- Determine the number of qualifying cards in that event after
  replacements. No matches means no trigger. The trigger keeps
  the count even when a card subsequently leaves its destination.
- A limit on triggering once each turn belongs to the source and
  ability. It is distinct from watching only the first time a
  player discarded cards that turn. Keep the latter blocked.
- A group has no single discarded card to bind. Recognizing
  the player and count does not identify a member of the group.

[Forge DiscardedAll](../forge/triggers-statics-replacements-keywords.md)
§1.7.17. Invented games in `tests/forge_discard_groups.rs`.
