# D-998 — Resolving spells that exile themselves with time counters

Read [suspend](d210-suspend.md), [moving a resolving spell](d586-another-named-spell.md),
[unspent mana](d400-persistent-mana.md) and
[CR 400.7, 608.2b–c,n, 702.62a–b, 707.10, 106.4–6, 500.5, 514.2](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- Follow the spell's instructions in order. Exile the resolving
  spell with its stated number of time counters. It has already
  left the stack when resolution ends. A countered spell or one
  whose only target became illegal doesn't perform this instruction.
  A spell copy that leaves the stack this way ceases to exist.
- Only a card with suspend and at least one time counter in exile
  qualifies as suspended. It need not have been suspended from hand.
  The number in the spell's effect can differ from its suspend cost.
  A fresh exile object gets fresh counters on each successful cast.
- Count cards in the targeted player's hand when the spell resolves.
  A spell can provide the same retention effect as a trigger. Track
  only the mana that spell produced, even after it leaves the stack.
  Other mana of the same type still empties normally.
