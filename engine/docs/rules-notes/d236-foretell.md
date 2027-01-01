# D-236 — Foretell

Rules effective November 6, 2026. [CR 702.143a–f, 116.2h and 406.3–b](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[priority](117-priority-101.4-apnap.md),
[alternative costs](118.9-alternative-costs.md),
[casting restrictions](d109-cast-and-activation-rules.md) and
[Forge keywords](../forge/triggers-statics-replacements-keywords.md).
Tests in `crates/harness/tests/forge_foretell.rs`.

- CR 116.2h, 702.143a,b, 117.3c. With priority during their turn a
  player may pay {2} and exile a card with foretell from their hand
  face down, even with a nonempty stack. The player regains priority
  after state checks and triggers. Spell costs, spell targets and
  casting prohibitions apply to the subsequent spell.
- CR 406.3–b, 702.143a,d,e. A face-down exiled card has no
  characteristics. Its owner may see the card. All players may
  distinguish the face-down objects and when each was foretold.
  On a later turn the owner may cast that card for its foretell
  cost following usual spell timing. Assess legality using the
  prospective face-up spell. Turn it face up just before announcing
  the cast. A change of zones ends the permission (CR 400.7).
- CR 702.143f. Reveal the cards of a departing player before their
  objects leave and all remaining face-down foretold cards when
  the game ends.
- CR 702.143c–d. Effects that grant foretell or make a card foretold
  directly and references to spells that were foretold require
  separate translation.
