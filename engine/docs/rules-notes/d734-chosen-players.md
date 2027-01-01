# D-734 — A group of players loses life and sacrifices

* [CR 107.1c, 115.6, 601.2c, 602.2b and 605.1a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
  Any number of target players includes zero. A targeted activated
  ability uses the stack even if the controller chose no players.
  Drawing a card would independently exclude a mana ability.
* [Ravnica Allegiance release notes](https://magic.wizards.com/en/news/feature/ravnica-allegiance-release-notes-2019-01-16)
  confirm that targets need no creatures. With zero targets, the
  controller still gets mana and a card. With at least one chosen,
  losing every target prevents the ability resolving (CR 608.2b).
* [CR 101.4, 608.2c and 701.21](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
  After paying costs, apply life loss to the whole legal target set.
  Have those players choose among their own remaining creatures in
  active player order, then make the sacrifices together. A player
  who cannot sacrifice does what they can. Add mana and draw only
  after resolving both group instructions.

Forge's SacrificeEffect reads the affected players of the prior
target instruction via Defined Targeted. There is no second target
choice for the sacrifices.
