# D-171 — Cascade

Comprehensive Rules effective November 6, 2026. See
[CR 702.85a–c](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[casting and copies](707-spell-copies.md),
[applied costs and choices](d103-play-permission.md),
[double-faced cards](712-double-faced-cards.md),
[split cards, Omen and Adventure](716-adventurers-721-omens-709-split.md)
and [resolution](608-resolution.md).
Tests in `crates/harness/tests/forge_cascade.rs`.

> 702.85a […] “When you cast this spell, exile cards from the top of your library until you exile a nonland card […]”

> 202.3e When calculating the mana value of an object with an {X} in its mana cost, X is treated as 0 while the object is not on the stack, and X is treated as the number chosen for it while the object is on the stack.

> 709.4. In every zone except the stack, the characteristics of a split card are those of its two halves combined.

> 709.3a Only the chosen half is evaluated to see if it can be cast. Only that half is considered to be put onto the stack.

> 716.3a When casting an adventurer card as an Adventure, only the alternative characteristics are evaluated to see if it can be cast.

- CR 702.85a,c and 707.10. Each printed instance on a cast spell
  triggers separately. A spell copy isn't cast. Countering the original
  doesn't remove its triggers. A copied trigger uses the same threshold.
  Use the source's mana value on the stack, including each X (202.3e,
  608.2h). Costs paid or reduced don't affect it.
- Exile from the library top, one card at a time. Test the actual
  card in exile against the strict bound. Skip lands and cards of
  greater or equal mana value. Stop at the first match, including
  if that card can't be cast, or when the library is empty.
- CR 601.3e, 608.2g and 702.85a. The trigger's controller may cast
  the matching card without paying its mana cost. Check the resulting
  spell's mana value separately for each legal casting choice. On a
  split card test the combined cost in exile. For a modal double-faced
  card use its front in exile, then evaluate spell faces separately.
  An Adventure or Omen uses only its own spell characteristics for the
  second comparison. Never play a land this way.
- Put the uncast cards still in exile on the library bottom in random
  order. Preserve other cards' order. Finish the entire ability before
  placing triggers caused by the new cast on the stack.
