# D-237 — Disturb

Rules effective November 6, 2026. [CR 702.146a–b](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[double-faced cards](712-double-faced-cards.md),
[alternative costs](118.9-alternative-costs.md), [copies](707-copies.md)
and [Forge keywords](../forge/triggers-statics-replacements-keywords.md).
Tests in `crates/harness/tests/forge_disturb.rs`.

- CR 702.146a, 712.6a, 712.8c–d. Disturb on the front face
  permits casting the card from its owner's graveyard transformed
  for an alternative cost. Evaluate the resulting spell using the
  back face, with the front-face permission as the exception. This
  affects timing, prohibitions, targets (including an Aura's enchant
  restriction), additional costs, mana restrictions and reductions.
- CR 702.146b, 712.6b,d, 712.10, 202.3b. The resulting spell and
  permanent have their back face up. The back face has no mana cost.
  Its mana value comes from the front face. Resolve copies with their
  own copied characteristics under CR 707.
- CR 113.6b, 614. Each back face's graveyard replacement works
  independently of how the card got that face up, including on the
  stack. A countered spell or a spell with no legal targets that
  would go to the graveyard goes to exile if the effect applies.
  A bounce still returns the card to hand with its front face up.
  The replacement is printed separately and is not granted by
  the disturb ability.
