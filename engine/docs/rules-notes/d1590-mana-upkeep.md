# D-1590 Cumulative upkeep paid by adding mana

[CR 118.3, 122.1, 603.4, 614.1a, 702.24](d113-cumulative-upkeep.md)
and CR 106.4, 605.1b (2026-11-06).

- Check the permanent is still on the battlefield when the upkeep trigger
  resolves. The trigger uses the stack even though it can add mana. An
  upkeep trigger does not meet the timing condition for a triggered mana
  ability.
- Place an age counter, then read the actual count, including counters
  placed earlier and changes from replacements. The trigger's controller
  can add the entire amount of the specified type without spending mana.
  Declining instead instructs the controller to sacrifice the permanent.
- The added mana is ordinary mana in the controller's pool. In the absence
  of an effect that preserves it, it empties at the end of the upkeep.
- Forge references are Cost.java and CostAddMana.java. Import a positive
  fixed count and a single mana letter. Mixed costs and variable choices
  remain unsupported.
