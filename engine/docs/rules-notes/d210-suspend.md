# D-210 — Suspend

Rules effective November 6, 2026. [CR 702.62a–d and 116](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[priority](117-priority-101.4-apnap.md), [casting restrictions](d109-cast-and-activation-rules.md),
[alternative costs](118.9-alternative-costs.md), [counters](122-counters.md),
[triggers](603-triggered-abilities.md), [play during resolution](d103-play-permission.md)
and [layers](613-layers.md). Tests in `crates/harness/tests/forge_suspend.rs`.

## Rules applied

- CR 702.62a,c, 116, 117.3c. A special action from hand checks whether its
  owner could **begin** casting the spell now, including timing and
  prohibitions. It does not choose targets or pay the spell cost. Pay the
  suspend cost, move to exile with N time counters, then the acting player
  gets priority again after state checks and triggers.
- CR 702.62a,b, 603.3–4. Two ordinary triggered abilities function in exile.
  At the owner's upkeep, if still suspended (exiled, has suspend and a time
  counter), remove one time counter. When removal takes the last counter,
  if the same card is in exile, the controller of this second ability may
  play it. Recheck each intervening condition at resolution. The second
  ability doesn't require zero counters at resolution. A zone change breaks
  the link (400.7). A skipped step has no beginning.
- CR 702.62a,d, 601.2b,f–h, 608.2g. Cast without paying the mana cost if
  possible. Targets, additional costs and restrictions still matter. If
  declined or impossible, the card stays exiled. A creature spell cast
  this way gains haste. This effect follows the spell to the permanent
  it becomes and ends upon loss of control. It uses layer 6 and isn't
  among copiable values (613.1f, 707.2).

Forge's `K:Suspend:N:mana` spelling is documented in
[the keyword survey](../forge/triggers-statics-replacements-keywords.md).
Scope is fixed positive counts and mana payments on one-face nonland cards.
Variable counts, bare suspend and nonmana costs stay blocked.
