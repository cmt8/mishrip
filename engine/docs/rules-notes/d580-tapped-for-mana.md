# D-580 — Ordinary abilities triggered by tapping a permanent for mana

Comprehensive Rules effective November 6, 2026.
[CR 106.12–12b and 605.1, 605.3b, 605.4](d102-what-mana-abilities-make.md),
[CR 601.2g–i](601-casting-602-activating-605-mana.md),
[CR 603.2, 603.3](603-triggered-abilities.md)
and [Forge TapsForMana](../forge/triggers-statics-replacements-keywords.md).

- Require a mana ability with the tap symbol in its cost.
  Resolve it and produce mana before the trigger event.
  Merely tapping a permanent, including tapping it to pay
  for some other ability, cannot trigger this ability.
- Trigger once per activation that produces mana. Producing
  several units, including extra units from replacements,
  does not turn one activation into several.
- A triggered ability with targets or no way to produce mana
  is an ordinary triggered ability. If mana was produced to pay
  for a spell, finish casting the spell before putting the
  waiting trigger on the stack. Choose its targets then.
  Resolve that trigger before the spell if it remains on top.
- Distinguish the activator from the controller of the printed
  trigger. A separate triggered mana ability can resolve
  immediately without using the stack.

Invented games in `tests/forge_tapped_for_mana.rs`.
