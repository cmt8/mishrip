# D-982 — Reflexive triggers for putting a counter on the source

Read [CR 603.12](d106-reflexive-and-lasting-triggers.md), [CR 603.4](603-triggered-abilities.md),
[CR 608.2a,h](608-resolution.md), [CR 122](122-counters.md) and
[Forge PutCounter and ImmediateTrigger](../forge/effects.md).

- CR 603.2c, 603.12–12a (2026-11-06). "Put a counter ... When
  you do" checks the number actually put. If a replacement doubles
  one counter into two there are two occurrences. See the analogous
  one-token ruling for Ajani, Nacatl Avenger in the
  [Modern Horizons 3 release notes](https://magic.wizards.com/en/news/feature/modern-horizons-3-release-notes).
  The exception for paying a cost multiple times does not apply.
  A prohibition or a departed source means no counters and no trigger.
- CR 603.3d, 603.4, 608.2a,h. Check the source's counter threshold
  after the placement, then again when each trigger resolves. Use
  last known information if the source has since left. Choose targets
  as the reflexive trigger goes on the stack, after the original
  ability finishes.
- Forge RememberAmount and TriggerAmount count the same placement.
  Matched IsPresent and ConditionPresent encode the intervening if.
  Reject unmatched thresholds and unconsumed remembered data.
