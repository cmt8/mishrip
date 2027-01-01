# D-1217. Cast spells under a shared mana value limit

[CR 107.3b, 118.9, 202.3e, 400.7, 601.2, 601.3e, 608.2c,
608.2g, 614.1a, 707.10, 709.3 and 716.3](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective 2026-11-06).

- A resolving spell can allow its controller to cast a limited number
  of instant and sorcery spells from hand and/or graveyard. These are
  casting decisions during resolution. Nobody receives priority between
  them. The controller can stop after any number of casts.
- Check the spell as proposed, including its chosen face. Sum mana values,
  not amounts spent. Casting without paying the mana cost leaves mandatory
  additional costs and restrictions in force. An X in the mana cost with
  no defined value is zero. A spell with mana value zero can fit even
  after the entire allowance was used.
- The first cast changes the stack and may move other cards while paying
  costs. Check the available cards and legal targets again before the
  next cast. Keep unchosen cards in hand private.
- Attach the graveyard-to-exile replacement to each spell actually cast
  through the permission. This includes spells subsequently countered,
  but excludes copies put directly on the stack. Sending the spell to
  another zone does not engage this replacement. Exile the resolving
  spell itself after the last choice even when no spell was cast.
