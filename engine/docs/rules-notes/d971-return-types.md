# D-971. Return a group with counters based on entry types

[CR 107.1c, 111.8, 115.3, 122.6, 400.7, 601.2c, 603.7a–c, 608.2b, 614.12, 616.1c–f](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective 2026-11-06), [the April 2021 card ruling](https://mtg.wtf/card/stx/27/Semesters-End)
and [D-1040](d1040-return-type-counter.md).

- One group of any number of targets may be empty. An object of
  both permitted types is one candidate and may be chosen once.
  Exile only legal targets on resolution. If all chosen targets
  are illegal, the spell does not resolve.
- The next end step's delayed trigger is unconditional. Track
  the objects that actually entered exile. Tokens cannot return
  and a card that left and reentered exile is a different object.
  Bring the remaining cards back together under their owners'
  control.
- Check each entering permanent after copy replacements. It gains
  a +1/+1 counter as a creature and a loyalty counter as a
  planeswalker. A dual-typed entrant gets both. A former creature
  returning with neither type gets neither. These are extra
  counters during entry, so apply ordinary counter restrictions
  and replacement ordering to each affected entrant.
