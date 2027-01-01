# D-1241 — A graveyard activation returning a card of mana value X

Comprehensive Rules effective November 6, 2026. See
[CR 107.3, 601.2b–h, 602.2b and 608.2b](d546-exact-x-target.md),
[CR 202.3 and 400.7](d788-graveyard-value.md),
[CR 122.1h](d1236-creature-entry-permission.md),
[Saga cards](715-sagas.md) and
[CR 118.3, 302.6, 606.6, 611.2a, 702.10](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- When an activation requires one graveyard card of mana value X,
  offer only values with an eligible target and affordable payment.
  A Saga can also be a creature. Its mana value in the graveyard
  uses zero for an X symbol. Check the same value on resolution.
- A loyalty payment also needs enough counters for the lowest
  eligible X. Paying the last counter can remove the source without
  stopping the ability. An instruction exiling a creature card from
  any graveyard admits opponents' cards at that same X.
- If the target moved, the ability fails. Otherwise apply instructed
  entry counters and the Saga's own lore replacement at entry.
  Grant haste to the entering object for the specified duration.
- The first chapter triggers after the entire activation resolves.
  If the Saga would later go to the graveyard while it still has a
  finality counter, exile it instead, including a sacrifice after
  the final chapter.

Invented games in `tests/forge_graveyard_x_return.rs`.
