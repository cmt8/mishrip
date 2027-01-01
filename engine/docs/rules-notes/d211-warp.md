# D-211 — Warp

Comprehensive Rules effective November 6, 2026.
[CR 702.185a–b](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[alternative costs](118.9-alternative-costs.md), [resolution](608-resolution.md),
[delayed triggers](603-delayed.md), [spell copies](707-spell-copies.md),
[play permissions](d103-play-permission.md) and
[Forge keywords](../forge/triggers-statics-replacements-keywords.md).
Tests in `crates/harness/tests/forge_warp.rs`.

> 608.3g If the object that’s resolving has a static ability that functions on the stack and creates a delayed triggered ability, that delayed triggered ability is created as that permanent is put onto the battlefield in any of the steps above. […]

- CR 702.185a, 601.2b,f–h. Warp is an alternative cost when casting
  from hand. Normal timing, restrictions and additional costs apply.
  A copy of a spell copies its alternative-cost decision (707.10).
- CR 608.3g, 603.7b–d. On resolution with that cost paid, the spell
  creates a delayed trigger controlled by the spell's controller. At
  the beginning of the next end step, exile the permanent the spell
  became. A skipped step has no beginning. A phase change preserves
  identity, but a phased-out object at resolution is absent (702.26b).
  A blink leaves a different permanent (400.7).
- CR 702.185a–b. Only exile by that delayed ability makes the card
  warped. Its **owner** may cast that same card from exile after the
  turn in which exile happened ends. The permission changes neither the
  cost nor the timing of casting, and expires if that object leaves exile.
  Another permission may allow casting the card sooner.
