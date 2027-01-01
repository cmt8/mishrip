# D-2029 Reserve the tap symbol alongside waterbend

See the [Comprehensive Rules](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [waterbend](d758-waterbend.md).

- CR 107.5 and 302.6. The source must be available to pay the
  tap symbol. This excludes using it for waterbend or tapping it
  for mana in the same payment. A creature with summoning sickness
  cannot pay its own tap symbol.
- CR 701.67a–b. Other untapped artifacts and creatures the player
  controls can each pay one unit of the waterbend component,
  including creatures with summoning sickness. Keep additions to
  the cost outside that allowance.
- CR 602.2b, 608.2g. This activation goes on the stack after
  payment. Any offer to cast a spell happens during resolution,
  with the normal restrictions on that spell.

Tests in `crates/harness/tests/forge_waterbend_tap.rs`.
