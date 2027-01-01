# D-800 — Total the mana values of other spells cast this turn

Read [cast history](d466-first-spell.md),
[mana value](d204-spell-mana-value.md), [cascade](d171-cascade.md),
[resolution](608-resolution.md) and
[Forge card lists](../forge/script-format.md).

- CR 202.3e, 601.2i, 608.2h–i (2026-11-06). At the damage
  instruction sum the resolving controller's actual casts this turn.
  Use each spell's mana value as cast, including announced X,
  even when it has since left the stack. Exclude the resolving
  spell itself only when that player cast it.
- CR 702.85a,c and 707.10. Resolve separate cascade triggers in
  order. A spell cast without paying its mana cost still adds
  its mana value. Copying a spell directly on the stack adds
  nothing. The copy can count the original among its other spells.
- CR 120.4 and 608.2f. Deal that amount to every matching
  creature in one batch, with normal replacement and prevention.
