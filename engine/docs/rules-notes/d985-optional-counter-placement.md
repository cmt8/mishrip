# D-985 — Optional counter placement within a resolving trigger

Read [CR 608](608-resolution.md), [CR 122](122-counters.md),
[modified creatures](d191-attachment-status.md),
[counter prohibitions](d819-permanent-counter-prohibitions.md) and
[Forge Pump and PutCounter](../forge/effects.md).

- CR 603.3d and 608.2b,d (2026-11-06). "You may put a counter
  on target creature" still requires a target when the ability is
  put on the stack. Recheck legality before asking whether to
  place the counter. If the only target is illegal, skip the whole
  ability. Do not offer a choice that a prohibition makes impossible.
- CR 608.2c, 611.2c and 700.9. The optional placement is one
  instruction. Check the set of modified creatures after it, including
  any creature newly modified by the placement. Declining it does
  not skip a later instruction or another independent choice.
- Forge Optional on the triggering chain's PutCounter or Pump
  applies to that link. Keep the distinct activation, payment,
  choice-of-recipient and no-target semantics separate.
