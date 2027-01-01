# D-344 — Hand size as a condition

Comprehensive Rules, November 6, 2026. See
[hidden zones](400-hidden-information.md),
[triggered abilities](603-triggered-abilities.md),
[activations](601-casting-602-activating-605-mana.md)
and [resolution](608-resolution.md).

- CR 400.3, 402.3, 109.5. Count the cards in the ability
  controller's hand. Each card is in its owner's hand. The count
  is public, regardless of the cards' identities.
- CR 603.4, 608.2a, 104.2b. Test a hand-size intervention when
  the event happens and again on resolution. A change before
  resolution can prevent the win instruction from taking effect.
- CR 602.2, 602.5, 608.2c. An activation restriction checks
  the hand at activation. A subsequent change does not prevent
  an unconditional effect from resolving.

See [Forge trigger fields](../forge/triggers-statics-replacements-keywords.md)
and invented games in `tests/forge_hand_size_conditions.rs`.
