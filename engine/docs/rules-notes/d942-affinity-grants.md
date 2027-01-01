# D-942. Granted affinity and casting at a modified permanent

[CR 113.2c, 115.9b, 601.2a,f–i, 603.2, 611.3, 613.1f, 700.9, 702.41](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective 2026-11-06). See [affinity](702-evasion-protection-keywords-701-actions.md),
[cast targets](d123-cast-targets.md) and [modified permanents](d191-attachment-status.md).

- Check the proposed face on the stack with the actual caster. For
  each matching static grant, give that spell a separate instance
  of affinity. Count matching permanents controlled by the caster
  when the total price is fixed. Each instance reduces generic mana
  independently, including any affinity printed on the spell.
- Affinity leaves colored requirements intact. Once the price is
  locked, the payer may tap or sacrifice the counted permanents
  for mana without changing the price.
- Test a cast trigger against the actual target at completion of
  the cast. A permanent is modified by a counter of any kind, an
  attached Equipment or an attached Aura with the same controller.
  The Aura spell still on the stack has not attached yet. A cast
  with one or more qualifying targets gives one trigger.
