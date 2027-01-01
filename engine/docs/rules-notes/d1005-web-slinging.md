# D-1005 — Web-slinging payments

Comprehensive Rules effective November 6, 2026.
[CR 702.188a, 601.2b, 601.2f–h](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[CR 118.9](118.9-alternative-costs.md),
[mana planning for tapped permanents](d534-untap-payments.md).

- Announce the alternative cost before targeting. It replaces
  the printed mana cost and supplies no separate permission to
  cast the card. The total includes both mana and returning a
  tapped creature you control to its owner's hand.
- At payment choose a tapped creature. It may have just tapped
  for mana during casting. It is not a target, need not have
  been under the caster's control since the turn began, and may
  belong to someone else. Countering the spell does not refund it.
- Use D-534's scope for predicting future taps. A creature that
  sacrifices itself for mana cannot also be returned.

Invented games in `tests/forge_web_slinging.rs`.
