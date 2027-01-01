# D-238 — Soulshift

Rules effective November 6, 2026. [CR 702.46a,b](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[triggers](603-triggered-abilities.md),
[double-faced cards and mana value](712-double-faced-cards.md) and
[Forge keywords](../forge/triggers-statics-replacements-keywords.md).
Tests in `crates/harness/tests/forge_soulshift.rs`.

- CR 702.46a, 603.6c, 603.10a. A permanent with soulshift N moving
  from the battlefield to a graveyard triggers using its last known
  abilities and controller. Exile instead of dying does not trigger it.
- CR 702.46a, 603.3d. Its controller targets a Spirit card with mana
  value at most N in their own graveyard when putting the trigger on
  the stack. All Spirit cards qualify, including noncreature Kindred
  cards and cards with changeling. The card that just died can itself
  be targeted if it qualifies.
- CR 603.5, 608.2b,d. The return to that player's hand is optional
  on resolution. Recheck that same target first. A card that has
  moved since being targeted is a new object (CR 400.7).
- CR 702.46b. Two instances trigger and choose targets separately.
  They may target the same card, in which case returning it on the
  first resolution leaves the second with no legal target.
