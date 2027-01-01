# D-2026 Devotion modifiers and conditional mana riders

See the [Comprehensive Rules](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- CR 700.5 and 700.5a. Count matching mana symbols once apiece, then
  add one per modifier to the single devotion value being queried.
  A two-color query therefore gains one per modifier. Use the
  controller after layer two and the copiable abilities including
  face-down values. Text changes supported here do not change this
  modifier. Calculate before type changes and ability loss, including
  when looking at devotion outside the layer walk (exception to 613.10).
- CR 605.1a, 605.3b, 608.2c and 119.3. A nontargeted life gain
  following mana production still resolves during the mana activation.
  Evaluate the control condition once at that point, including when
  several branches hold. Use the normal life gain instruction so
  replacement and prohibition effects apply.

Tests in `crates/harness/tests/forge_devotion_bonus.rs`.
