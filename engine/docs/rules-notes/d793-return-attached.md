# D-793 — Target and return attachable graveyard cards

See [the Mantle of the Ancients notes](https://magic.wizards.com/en/news/feature/adventures-forgotten-realms-release-notes-2021-07-09)
and [CR 115.3, 301.5, 303.4, 608.2b,h, 701.3, 702.5, 702.16, 702.151](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

* Only the cards in the ability controller's graveyard are
  targeted. They must be Auras or Equipment that could legally
  attach to the current host. Check enchant restrictions,
  protection and Equipment-creature restrictions. The host
  itself does not need to be targetable.
* A single target group permits any number of distinct legal
  cards, including zero. Check each again when resolution
  begins. Use the Aura's current host or, if the Aura left,
  its last known host. It need no longer be a creature for
  an enchant ability that can legally enchant it otherwise.
* The legal cards enter attached together. Do not choose
  fresh hosts for Auras during that entry. Replacement effects
  can still change or prevent individual moves.
* Forge CardProperty checks the candidate against the source's
  attachment using CanEnchantEquippedBy. The graveyard count
  supplies an upper bound over the same filter.
