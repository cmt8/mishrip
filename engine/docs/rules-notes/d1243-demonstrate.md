# D-1243. Demonstrate and casting a revealed card from exile

[CR 400.7, 601.3e, 603.2, 608.2c,g–h, 701.20a, 701.24a,
702.144a and 707.10](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective November 6, 2026). See also [D-1228](d1228-nonland-cast.md).

- Each instance of demonstrate triggers on casting. The trigger
  controller may copy the spell and choose new targets. After making
  that copy the controller must choose an opponent, without targeting.
  That opponent copies the original spell and may choose new targets.
  The opponent's copy is on top. A copied spell was never cast.
- Use the original spell's decisions, including X and its original
  targets, for each copy. If the spell has left the stack, use its
  last known information. Choices made during resolution are new
  for each copy.
- Where instructed, shuffle the controller's library before revealing
  through the requested match. Exile the found card and randomize
  the remaining revealed cards on the bottom of that library.
  A cast permission for that card applies to the new exile object
  during this resolution. If there was no match or the match cannot
  be cast, continue without casting it. Declining leaves it in exile.

Invented examples in `tests/forge_demonstrate.rs`.
