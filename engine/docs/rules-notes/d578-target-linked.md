# D-578 — Gain life and return a card exiled by a replacement

See [CR 113.7a, 115, 400.7, 607.2b, 608.2b, 614, 616](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [Final Fantasy release notes](https://magic.wizards.com/en/news/feature/final-fantasy-release-notes)
on The Darkness Crystal.

* Test the departing permanent's types, token status and controller.
  Each applicable replacement chosen causes one exile and one life
  gain for the replacement's controller. It works even when the source
  is leaving in the same batch. A creature going to exile did not die.
* The activated ability targets a creature card still in exile with
  the matching link. A noncreature card that had been animated on the
  battlefield cannot be targeted. Losing the source after activation
  does not erase the identity of the exiled card for this ability.
* Put the card onto the battlefield under the ability controller's
  control, using ordinary entry status and counter replacements.

Forge combines ChangeZone and GainLife in the replacement. Its
activation selects a creature in exile using ExiledWithSource.
