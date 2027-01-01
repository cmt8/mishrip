# D-1126 — Spell colors and once-per-turn counter costs for mana

Read [spell characteristics](d204-spell-mana-value.md),
[activation limits](d403-mana-activation-limits.md) and
[mana from counters](d252-mana-counters.md).

- CR 105.2, 202.2, 608.2h. A cast trigger that counts the spell's
  colors counts each distinct color once, including both colors of
  a hybrid symbol. A colorless spell has zero colors. Use the
  characteristics of the spell on the stack when the trigger resolves,
  or its last known characteristics if it has already left. The colors
  of mana spent can be different.
- CR 118.3, 302.6, 602.5a, 605.3. An activated mana ability without
  a tap symbol can remove counters even from a tapped or newly
  controlled creature. Require all counters and an available activation
  on this object. A once-per-turn limit remains spent if counters
  are replenished. It resets on the next player's turn. This also
  applies while paying another cost.
- CR 603.2h. A once-per-turn restriction on the optional life
  gain applies to the choice. A declined trigger leaves that choice
  available, but an accepted one precludes a second gain when any
  earlier instance resolves. See [D-346](d346-once-per-turn-action.md).
