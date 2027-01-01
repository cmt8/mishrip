# D-1244. A cast from among exiled cards with counters

[CR 108.3, 115.3, 118.9a,d, 122.2, 400.7, 406.3,
601.3e, 603.2, 608.2b–c,g](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective 2026-11-06). See also [D-965](d965-marked-exile.md).

- Announce up to one target in each opposing graveyard, even when
  another instruction like drawing comes first. If every chosen target
  has become illegal the entire ability fails. Choosing no targets lets
  the untargeted instruction happen. Otherwise resolve against the
  remaining legal targets.
- Exile each chosen card with the stated counters. A different ability
  can cast a spell from among all public cards with counters of that
  kind in exile. It does not require the same source or owner. Check
  the marks on the exiled card and the legality of the proposed spell
  before casting. A card leaving exile loses its counters.
- The offer is during resolution and optional. Waiving the mana cost
  leaves additional costs in force. The caster controls the spell.
  Its owner is still the owner of the card, which matters to triggers
  looking for spells cast by a player other than the owner.

Tests in `tests/forge_cast_marked_exile.rs`.
