# D-856 Pair entry counters with the ravenous draw threshold

See [CR 702.156a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[CR 107.3m](d161-spell-x-in-enters.md), [CR 603.4](603-triggered-abilities.md)
and [CR 614.12](614-616-replacement-prevention.md).

- Ravenous grants two abilities. The entry replacement proposes X
  +1/+1 counters. The trigger draws one card if X is at least five.
- Both read the same X chosen on the spell. Cost reductions and
  multiple X symbols affect mana spent. Replacement effects or
  prohibitions affect counters. None of these changes X.
- Check the condition both as the permanent enters and when the
  ability resolves. Each occurrence carries the same value even
  if its source leaves. A new entry from the graveyard has no
  inherited X. A draw trigger can still resolve after the creature
  dies to state-based actions.
- Forge CardFactoryUtil supplies both parts independently. Keep
  them as separate abilities even though the catalog shows a
  single keyword and reminder.
