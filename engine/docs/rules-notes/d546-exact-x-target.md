# D-546 — A target with mana value equal to X

Rules effective November 6, 2026. See
[activation and announcement](601-casting-602-activating-605-mana.md),
[mana value](d204-spell-mana-value.md) and
[resolution](608-resolution.md).

* CR 107.3a, 602.2b, 601.2b–c. Announce X before selecting the
  target. When an ability needs a target of mana value X, offer
  only quantities that can be paid and have a legal target.
  A range can contain gaps.
* CR 601.2f–h. Pay the announced cost. An ability requiring a
  tap cannot fund that payment by tapping its own source for mana.
* CR 608.2b, 707.10. Preserve X on the stack. A changed target or
  a target of a copied ability still has to match the same X.
  Check the current mana value again as resolution begins.
* CR 707.4. Becoming a copy changes the existing permanent.
  It remains tapped and does not enter again.

Forge CloneEffect.java obtains the target with normal restrictions,
including the cmcEQX property referring to xPaid.
