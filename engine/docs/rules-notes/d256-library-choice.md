# D-256 — The owner chooses a library position

[Resolution choices](d113-choose-one.md), [moving cards](d116-zone-moves.md)
and [the Comprehensive Rules effective 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- CR 108.3, 400.3. The owner of the targeted permanent makes the
  choice even when another player controls it. The card is put into
  that owner's library.
- CR 608.2b,d. Check the target as resolution begins. If it is legal
  the owner chooses an instruction now. Neither position is chosen
  while casting. There is one move and one instance of targeting.
- CR 401.7. An instruction to put a card a specified distance from
  the top can still be performed on a short library. The card goes
  as far down as possible.
- Forge's ChangeZoneEffect uses a zero-based primary position, a
  second destination of Library, an alternate position of -1 for
  bottom and a defined player for the chooser. Other destinations,
  multiple targets, shuffles and conditional alternatives are outside
  this translation.
