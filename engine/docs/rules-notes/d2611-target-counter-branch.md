# D-2611. Check a counter threshold on an attacking target

[CR 115.1d, 122.1, 508.2b, 508.3d, 603.3d, 608.2b, 608.2h, 611.2a, 702.4, 702.7](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and the [Urdnan card record](https://mtg.wtf/card/j25/34/Urdnan-Dromoka-Warrior).

- A trigger for its controller attacking fires once per declaration with
  one or more attackers. A creature entering attacking does not cause
  another declaration. Choose a legal target when putting the ability
  on the stack.
- Recheck the attacking status and minimum counter requirement on
  resolution. If the sole target fails, neither branch applies.
- Otherwise compare the current number of the specified kind of
  counter, including any changes in response. Apply just the selected
  branch. A temporary grant lasts through the turn even if the number
  changes later. First strike assigns damage in the first damage step.
  Double strike can assign in both.
