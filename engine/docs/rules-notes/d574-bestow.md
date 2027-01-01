# D-574 — Bestow

See [CR 118.9, 303.4, 601.2–3, 608.3b, 613.1, 701.3, 702.103a–g, 707.2, 707.10](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and the [Commander 2018 release notes](https://magic.wizards.com/en/news/feature/commander-2018-edition-release-notes-2018-07-27).

* Bestow supplies an alternative cost. As announced this way the
  spell is an Aura enchantment with enchant creature. Check timing,
  casting permissions, restrictions, targets, and costs using this
  proposed form. It requires one legal creature target. Its mana
  value still uses its mana cost including any X chosen.
* A spell copy inherits bestow. A copy of the permanent uses its
  ordinary copiable values. Bestow's changes apply in layers 4 and 6.
* Check the target as resolution starts. A legal target is the
  permanent it enchants on entry. An illegal target ends bestow on
  the spell before it enters. It resolves as a creature.
* As soon as it ceases to be attached, the bestow effect ends.
  An illegal attachment causes it to unattach in place of the usual
  Aura state-based action. If it phases in unattached, bestow ends
  too. The permanent keeps its identity, counters, and control history.

Forge Card.animateBestow and Card.unanimateBestow add and remove the
Aura type and enchant keyword as a pair. A separate bestow payment
distinguishes the ordinary creature spell from the Aura spell.
