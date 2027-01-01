# D-509 — The sources of mana spent on a spell

[CR 106.3–6, 109.2, 113.7, 601.2g–i, 603.2, 608.2h–i](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(November 6, 2026). Forge records a source snapshot during
production in Mana.java and compares it per unit in
SpellAbilityProperty.java.

- The source of mana produced by an ability is the source
  of that ability. Use its characteristics at production
  and last known information if it already left, including
  a permanent sacrificed to pay the mana ability’s cost.
  Under CR 109.2 a creature card exiled from hand is
  not a creature permanent.
- Track the relevant types of that source with each unit,
  including units with restrictions or riders. Mana added by
  a triggered ability uses its own source. Mana multiplied
  by a replacement retains the source that produced it.
- Spending mana on a mana ability does not make that mana
  count toward casting a spell paid for with the result.
  Direct payments like convoke do not spend mana.
- A trigger on casting checks the units used to pay for
  that spell. Count units, including several from the same
  source. A creature Treasure is both kinds of source.
