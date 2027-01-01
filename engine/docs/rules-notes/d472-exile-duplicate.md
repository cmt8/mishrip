# D-472 — Repeated exile with a duplicate name stop

[Comprehensive Rules, November 6 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
rules 201.2a, 400.7, 406.3, 608.2c/d, 609.3, 614.6, 709.4 and 712.

- Exile only the current top card, face up. At that point everyone
  can identify it. No choice exposes the next card of the library.
  An empty library ends the process without attempting a draw.
- Compare only cards exiled by this instruction. Two objects with
  at least one shared name match. A split card contributes both
  halves. A double-faced card contributes its front name in exile.
- Stop immediately on the second occurrence. Otherwise the spell's
  controller may take this card. Declining leaves it in exile and
  repeats the process even when the next card would be the last.
- Zone changes are subject to replacement. Track the physical card
  from each proposed move and only count actual destinations. Stop on
  a successful move to hand or exhaustion. An unmodified library
  cannot cause an unbounded loop. Persist the history and pending
  card as part of this resolution, including across save and replay.
