# D-339 — The next spell this turn cannot be countered

[Comprehensive Rules](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(2026-11-06), CR 101.2, 514.2, 601.2i, 603.1, 611.2a,c, 614.17,
701.6a and 707.10.

* Resolving an instruction sets up a rule for the player. It applies as
  the specified spell becomes cast, before players can respond. Forge
  implements this with an immediate listener. There is no trigger to
  counter. The effect lasts independently of the source.
* Consult the spell on the stack at completion of casting. All applicable
  instructions protect the same next spell, even if already protected.
  No other player's spell or copy placed directly on the stack uses one.
  Cleanup expires unused instructions.
* The spell can be targeted. A counter instruction will fail to counter
  it, with any independent further instructions still performed. This
  protection belongs to that stack object and is not a copiable value.
* Accept the controller's next spell, or a simple list of matching card
  types, only with the complete stack-scoped prohibition. Other delayed
  triggers, attached effects and durations need separate translations.
