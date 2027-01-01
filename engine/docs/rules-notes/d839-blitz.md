# D-839 Blitz

See [CR 608.3g, 702.152](608-resolution.md),
[alternative costs (CR 118.9)](118.9-alternative-costs.md),
[delayed triggers (CR 603.7)](603-delayed.md),
[the dash precedent](d199-dash.md) and
[spell copies (CR 707.10)](707-spell-copies.md).
Forge models blitz in CardFactoryUtil as an alternative cost
and a continuous grant of haste and a dies trigger.

- Announce the alternative cost for the spell before payment.
  Ordinary casting permissions and timing remain in force.
- As the spell resolves, schedule a sacrifice for the next end
  step, remembering the permanent the spell became. This ability
  is independent of abilities the permanent later loses. A
  countered spell never creates it. A spell copy inherits the
  cost choice, a permanent copy does not.
- CR 701.21. The controller of the delayed trigger sacrifices
  that permanent only if still able to do so. Changing zones
  breaks the link. Control of the delayed trigger stays with
  the controller of the resolving spell.
- CR 603.10a and 613.1f. While on the battlefield, the permanent
  gains haste and a dies trigger through its own static ability.
  When it dies by any means, check the ability immediately before
  it left. Its controller then gets the draw trigger. Moving
  elsewhere instead of dying does not trigger the draw.
