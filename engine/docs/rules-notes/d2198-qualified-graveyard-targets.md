# D-2198 — Mana value with additional graveyard restrictions

Read the [Comprehensive Rules, 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
the [Assassin’s Creed release notes](https://magic.wizards.com/en/news/feature/assassins-creed-release-notes)
on Havi, the All-Father, and the [War of the Spark release notes](https://magic.wizards.com/en/news/feature/war-spark-release-notes-2019-04-19)
on Dreadhorde Arcanist. See [D-456](d456-lower-mana-value.md) and
[D-748](d748-graveyard-mana-limit.md).

* CR 603.3d, 601.2c, 608.2b,h. A trigger targeting a card in its
  controller's graveyard must have a legal target before it can stay
  on the stack. Check every qualifier again on resolution. Only the
  later cast is optional.
* CR 202.3e, 400.7e, 603.10a. Compare to the mana value of each dying
  permanent immediately before it left. Check the supertype of the card
  in the graveyard independently. A legendary creature that had copied
  something more expensive can itself be a legal target when its own
  death is the event and the wording permits it. A tie cannot qualify.
* CR 107.1b, 608.2b,h. The same inclusive power limit applies to either
  card type in a union. Use the attacker's current power, or the last
  known power when it has left. A reduction below zero can make every
  candidate illegal, even a card with mana value zero.
* CR 118.9, 608.2g, 614.6. If the player casts the card during resolution,
  use the alternative cost, perform required additional costs, and link
  the graveyard replacement only to the resulting spell. A countered
  spell headed to the graveyard is also exiled. A declined cast leaves
  the card where it was.
* CR 700.6. The independent historic-card test counts each artifact,
  legendary card or Saga once. Preserve that qualification in the
  rendered condition as well as in the actual graveyard count.
