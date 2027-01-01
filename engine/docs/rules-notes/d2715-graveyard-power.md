# D-2715. Greatest power among creature cards in graveyards

- [CR 107.1b, 208.2a, 604.3, 611.3a–b and 613.4](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
  and the [Modern Horizons 3 release notes](https://magic.wizards.com/en/news/feature/modern-horizons-3-release-notes)
  for Coram, the Undertaker. An additive power bonus applies while
  the source is on the battlefield and tracks the current cards
  matching its graveyard filter. Losing the largest creature card
  can reduce the bonus immediately. A modifier to power gives no
  bonus when the set is empty or the greatest power is negative.
  It does not set power to a specific value.
- CR 109.5, 122.1a and 604.3. A creature card in a graveyard can
  have a characteristic-defining ability. Read its current power,
  using that card's owner for references to its controller, then
  account for counters on that object. An ordinary battlefield
  modifier no longer applies to the creature card.
- CR 613.4a,c. Evaluate those definitions using the ongoing layer
  calculation. The resulting maximum may feed a layer 7c modifier.
  Exclude that maximum from supported characteristic definitions
  themselves to avoid cyclic dependencies.
