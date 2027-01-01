# D-726 — All permanents and legendary spell restrictions

Read [CR 205.4d–e, 601.2, 608.2h and 707.10](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[loyalty costs](306-planeswalkers.md) and
[mana value](d190-mana-value-filters.md).

* Before casting an instant or sorcery with the legendary supertype,
  its caster must control a legendary creature or legendary
  planeswalker. A legendary land or artifact without one of those
  card types is insufficient. A rule that disregards the legend
  rule for permanents leaves this restriction intact.
* Apply this when offering the cast, regardless of zone or timing.
  Paying additional costs can remove that qualifying permanent.
  Losing it before resolution does not counter the spell. Putting
  a copy of a spell on the stack does not cast that copy.
* A negative loyalty cost with X is paid at activation and can be
  zero. The number is still available when the ability resolves,
  including if its source is gone. Consider all permanents across
  controllers, using their current characteristics. Colorless is
  no color. A permanent with multiple colors qualifies as colored.

Forge ChangeZoneAllEffect uses the whole origin when neither targeting
nor Defined specifies a player. UseAllOriginZones also requests the
whole origin explicitly. Only accept this equivalence on unscoped
battlefield moves.
