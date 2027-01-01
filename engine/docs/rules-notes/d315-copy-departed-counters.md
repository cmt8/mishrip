# Copying counters from departing permanents (D-315)

[Comprehensive Rules, 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[departure information](d218-departed-counters.md) and
[life history](d104-life-this-turn.md). Paraphrases follow.

- CR 122.8, 400.7, 603.10a and 608.2h. An instruction triggered
  by a permanent leaving the battlefield to put its counters on
  another permanent uses the old number of each kind. Each such
  trigger gets all those values. No counters need to be removed
  from the card in its new zone.
- CR 608.2b, 614.16. A recipient must still be present and, if
  targeted, legal. Counter placement is by an effect. Apply the
  usual placement replacements to each kind.
- CR 119 and 603.4. Track the controller's gains and losses
  separately. A static ability can check whether life was lost
  this turn. An intervening condition can require both a gain
  and a loss, even when they exactly offset.

Tests in `forge_copy_departed_counters.rs` cover competing
triggers, zone changes, replacement amounts and turn history.
