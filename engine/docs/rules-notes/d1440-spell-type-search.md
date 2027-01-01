# D-1440 — Exile a spell and offer a card sharing a card type

* CR 601.2i, 603.2 and 608.2h. Capture the actual caster and check
  the hand at the cast event. Use the original spell’s card types on
  the stack, or its last known types if the spell left. An Adventure
  cast as an instant is an instant spell (CR 716.3). Even if that spell
  has left the stack, the library instruction still happens.
* CR 205.2a, 400.7j and 406.3. The original spell is separate from
  the cards exiled publicly one at a time from the top. Compare each
  card in exile. Any common card type suffices, including artifact on
  an artifact land. Check the chosen spell separately, so a matching
  modal card can be cast on another legal face (CR 601.3e, 712.8c).
* CR 608.2g, 118.9a, 107.3b. The caster may cast that card during
  resolution. Apply the free alternative cost and every additional
  cost. Only cards this instruction actually exiled and left there
  return to the bottom, including the original when present. Apply
  command-zone replacement before randomizing the hidden order.
* See [2013-04-15 rulings](https://mtg.wtf/card/dgm/34/Possibility-Storm)
  and [the Comprehensive Rules](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
