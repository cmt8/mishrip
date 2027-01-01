# D-631. Checking for toxic

[CR 702.164, 120.3f–g, 613.1f and 613.8](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
An instruction looking for a creature with toxic checks whether at
least one toxic ability exists. It does not compare a particular
number or add poison itself. Infect and poisonous are distinct.
Preserve the numeric abilities for the existing combat calculation.

Use the current layer's keywords. A permanent granting lifelink to
creatures with toxic can depend on an effect adding or removing
toxic in layer six. Recheck the affected set in dependency order.
The poison threshold tests the greatest individual opponent total.
It ignores the controller and does not sum multiple opponents.

The pinned script for Compleat Devotion lacks the Oracle controller
restriction. D-250 verifies both input fingerprints and corrects
the one target field before translation. Only the controller’s own
creature is eligible. Having toxic determines the additional draw.
