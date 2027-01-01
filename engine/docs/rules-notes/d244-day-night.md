# D-244 — Day, night and transforming immediately

[Comprehensive Rules effective November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See [transforming permanents](701.27-transform.md), [double-faced
cards](712-double-faced-cards.md), [entry replacements](614-616-replacement-prevention.md)
and the [previous turn](d243-spells-last-turn.md).
Tests in `crates/harness/tests/forge_daybound.rs`.

- CR 732.1–1a. Day or night is a public game designation. It starts unset.
  Once established it persists even after the permanent that introduced it
  has left. The initial designation is distinct from a switch.
- CR 702.145a–g. Daybound and nightbound occur on the front and back of
  a double-faced card. If no designation exists and a permanent has
  daybound, it becomes day. With only nightbound present, it becomes
  night instead. As night starts, front faces with daybound transform.
  As day starts, back faces with nightbound transform. A mismatched
  permanent transforms immediately even outside a switch. This does
  not use priority, a trigger or state-based actions. Neither ability
  permits transforming that permanent by an unrelated effect.
- CR 502.1–3, 732.2a–c. After phasing and before deciding which permanents
  untap, a day switches to night for zero casts by the preceding active
  player. A night switches to day for two or more casts by that player.
  Spells of the other players are irrelevant in ordinary multiplayer.
  Skipping the untap step skips this check. The engine has no shared
  team turns.
- CR 702.145b, 614.12, 616.1. At night a double-faced card with daybound
  enters transformed. Check the ability as it would exist upon entry and
  re-evaluate replacements after applying one. It enters with the back
  face up, never as a front-face permanent that subsequently transformed.
- CR 701.27c–e, 707.8–8a. An ordinary single-faced copy cannot transform.
  A double-faced token copy can. Transforming keeps the permanent's
  identity and applicable effects.
