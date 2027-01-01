# D-353 — Landwalk and restrictions mentioning a specific landwalk

Comprehensive Rules effective 2026-11-06. See
[702.14c](702-evasion-protection-keywords-701-actions.md),
[508.1c and 509.1b](508.1cd-509.1bc-701.15-requirements.md),
[613](613-layers.md) and [D-145](d145-tap-or-untap.md).

* Determine whether a creature with landwalk can be blocked from
  the defending player's lands as they exist when declaring blockers.
  Check the land's current card type, supertypes and basic land types.
  A land that is an Island can still be nonbasic. A snow Swamp must be
  a single land satisfying both conditions.
* An attack restriction involving a particular landwalk tests whether
  the creature has that ability, independently of any lands in play.
  An effect removing all landwalk abilities removes all variants.
* Forge CardFactoryUtil.java turns Landwalk into a CantBlockBy rule
  with a ValidDefender filter. CardProperty.java uses hasKeyword
  for exact keyword tests. DebuffEffect.java removes all landwalk
  variants on AllSuffixKeywords$ walk.
