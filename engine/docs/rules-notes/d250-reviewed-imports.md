# D-250 — Checked source corrections at import

The [November 6, 2026 Comprehensive Rules](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
apply to the card's Oracle text (CR 108.1). Forge is a way to describe that
behavior. Where a script has different semantics the compiler normally refuses
it. A correction requires both the reviewed source and the independently
reviewed Oracle wording. It changes only the specified field in the input to
the ordinary compiler. A missing source, wording change, source change, or
field mismatch leaves the discrepancy blocked.

> 903.3 […] The card retains this designation even when it changes zones.
>
> 115.1 […] The targets are object(s) and/or player(s) the spell or ability will affect.

- CR 109.2, 205.3, 308.2, 702.73 and 611.3a. Creature subtypes can appear on
  noncreature kindreds. Check for a creature only when that type is required.
  An object with both subtypes, including via changeling, receives a single
  effect once. An exclusion local to one alternative leaves the other intact.
  See [subtypes](205.3-subtypes.md), [unions](d186-permanent-unions.md) and
  [layers](613-layers.md).
- CR 108.3, 110.2, 400.3, 603.6a and 903.3. Commander status is attached to
  the card, while control can change. A commander entering under another
  player's control is checked under that control, as is an attacker. A card in
  a graveyard can be identified with that graveyard's owner. See
  [commander filters](d126-counter-commander-filters.md).
- CR 115.1, 601.2c, 602.2b and 608.2b. A player can target themself with a
  player target but cannot target themself as an opponent. Restrictions apply
  to the specified target at announcement and resolution. Equipment can
  have an activated ability with no requirement that it be attached.
- CR 603.1, 603.3d, 608.2c–d, 608.2h and 700.1. Use the triggering object
  and event quantity where the text refers to that event. A later change in
  which attacker is equipped or the source's power cannot redirect the
  trigger or change damage already dealt. Mandatory choices must be made
  when possible. See [triggered abilities](603-triggered-abilities.md) and
  [resolution](608-resolution.md).
- CR 614.1 and 615.1. Damage modification and prevention follow the stated
  source and recipient restrictions, including color or combat status only
  where required.

Invented games in `crates/harness/tests/forge_reviewed_imports.rs` check the
semantics independently of the source fingerprints. Import tests exercise the
source and wording checks without storing real scripts or Oracle text.
