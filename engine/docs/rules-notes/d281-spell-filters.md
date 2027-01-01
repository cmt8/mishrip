# D-281 — Mana value tests on spells

[CR 202.3e, 601.2b, 601.2i, 608.2h, 707.10](d204-spell-mana-value.md)
and [copying spells](707-spell-copies.md), effective 2026-11-06.

* On the stack use each X in the spell's mana cost at the value
  announced for it, including for target legality and a cast trigger's
  spell test. Copies take that choice. A limited copy trigger must
  continue waiting after a spell above its limit.
* Remember the value with a snapshot taken on the stack so cast
  history and last known information give the same answer. Never
  change the printed symbols used by other selectors or the cost
  a player pays. Away from the stack X in a mana cost contributes zero.
* An X in an additional cost or an ability doesn't increase the
  card's mana value. A permanent that results from a spell, even
  a copy, has a new identity in its new zone.
