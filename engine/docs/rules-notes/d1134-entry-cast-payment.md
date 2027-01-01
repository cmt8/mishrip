# D-1134 Cast status and mana spent on entering creatures

[CR 400.7d, 601.2, 603.4](d862-creature-graveyard.md),
[CR 603.2c, 603.6](603-triggered-abilities.md),
[CR 608.2h](608-resolution.md),
[Forge ChangesZone and ChangesZoneAll](../forge/triggers-statics-replacements-keywords.md).

- Distinguish being cast from having mana spent. A creature spell
  paid for without spending mana was cast. A creature put onto the
  battlefield from a graveyard was not. The spell's payment history
  follows the entering object, and later zone changes do not carry it
  to a new object.
- For a single entry, another creature can qualify if it was not
  cast. The source cannot be that other creature. Resolve a copy
  instruction using that creature's copiable values and any stated
  exceptions. If the creature left, use its last known information.
- For a group, first find the nontoken creatures entering under the
  ability controller's control. An explicit reference to the source
  includes it even when it is a token copy (CR 201.5). Other tokens
  do not count.
  Require at least one and no mana spent on any of their spells.
  Pay no attention to what was spent on a separate spell putting
  those cards onto the battlefield.
- Each check concerns facts of the entry event that cannot change
  while an ability waits to resolve.

Invented games in `tests/forge_entry_cast_payment.rs`.
