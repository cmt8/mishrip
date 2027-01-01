# D-2825. Retain the paid trigger across reflexive copies

See the [Comprehensive Rules, 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt) and
[Modern Horizons 3 release notes](https://magic.wizards.com/en/news/feature/modern-horizons-3-release-notes)
under Aurora Shifter.

- CR 107.14, 120.4 and 603.2. Use the actual combat damage dealt to a player to determine energy gained. Each energy symbol in a cost requires removing one energy counter.
- CR 603.12, 603.3d, 117.5 and 608.2b. Offer the payment as the beginning-of-combat trigger resolves. Paying creates a separate reflexive trigger. Choose its other controlled creature as that trigger goes onto the stack. A missing or later illegal target cannot undo payment.
- CR 707.2, 707.9a, 113.2c. Copy the target's copiable values without entering. Retain both the original ability offering the payment and the specified damage trigger as part of the new copiable values. A later copy of an ordinary model starts over with those two exceptions. Any abilities of the new model are copied independently, even where their text matches.

A retained ability on a reflexive copy needs a unique printed parent pointing directly to that reflexive definition on the paid branch. An isolated reflexive trigger cannot watch future combats. Reject an ambiguous or indirect parent. Further granted triggers use the existing copy exception reader with its own verified variable set.
