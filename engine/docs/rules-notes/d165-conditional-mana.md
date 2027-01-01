# D-165 — Mana based on permanents you control

Rules effective 2026-11-06. See the extracts for
[205.3](205.3-subtypes.md), [305.7 and type changes](d155-card-types.md),
[605.3b](d102-what-mana-abilities-make.md) and
[601.2g–h](601-casting-602-activating-605-mana.md).

- A space separates two land subtypes. A hyphen within a subtype
  does not separate it. A land with both specified subtypes satisfies
  one requirement. Two lands with one of the subtypes apiece do not.
  One land may satisfy several requirements.
- Check the current types and controller, including type-setting
  effects. Names, ownership and tapped status do not matter.
- A mana ability resolves immediately after activation. Use the same
  count to decide whether a payment is possible and to add the actual
  mana. A choice of one color for several mana applies to all of them.

Forge's `AbilityUtils` delegates `Count$UrzaLands` to
`Player.hasUrzaLands`. Each printed ability names the two complementary
pairs. Record those pairs on the ability so a change to the source's
types does not change the instruction. `Count$Compare` can also choose
a yield based on the number of qualifying permanents. Reject tests
that paying for the ability can change, such as counting tapped lands.
