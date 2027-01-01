# D-1041 — Change land types and mana abilities while a counter remains

[CR 305.6–7, 605.4a, 611.2a–c, 613.1d,f and 613.7](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See [counter duration](d1025-counter-duration.md).

- In layer 4 a land gaining an additional basic land type retains
  its old land types and abilities. It gains the intrinsic mana
  ability of that type. Removing all land types leaves the card
  type, supertypes and subtypes of other card types intact.
- Apply the explicit removal and grant of abilities in layer 6.
  Removing land types alone does not remove printed abilities.
  After loss of all abilities the same effect grants the specified
  mana ability. A mana trigger on another permanent can see that
  land tap for the specified mana and resolve immediately.
- The duration starts only if the target has the matching counter
  at that point. Track the recipient regardless of control or the
  fate of the source. The last counter disappearing ends the effect
  permanently. A new counter alone does not restart it.
