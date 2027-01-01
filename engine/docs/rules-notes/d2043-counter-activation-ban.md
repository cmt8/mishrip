# D-2043 Counter an ability and temporarily prohibit activations

See [CR 113.7a, 400.7, 602.5, 605.3b, 611.2a, 701.6 and 702.61](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- Target an activated or triggered ability on the stack. Its
  source is not a target. Activated mana abilities never go on
  the stack. Split second allows mana abilities while the spell
  is pending.
- Only if the ability is countered and its source is still a
  permanent, bar activations of that permanent until end of turn.
  This prohibition includes mana abilities. Static and triggered
  abilities still work, as do abilities already on the stack.
- The restriction follows the object through changes of control.
  It ends at cleanup. A returned source is a new object.

Tests in `crates/harness/tests/forge_counter_activation_ban.rs`.
