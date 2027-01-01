# D-135 — Counting properties of permanents

Use the [Comprehensive Rules, November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and the corresponding extracts below. Tests in
`crates/harness/tests/forge_counting.rs` play invented scripts.

- [CR 608.2h](508-701-attack-triggers-keyword-actions.md) asks about the
  objects that match as the resolving instruction needs the information.
  [CR 603.4](603-triggered-abilities.md) checks an intervening if twice.
  [CR 611.3a, 613.1, 613.4](613-layers.md) require a static modifier to
  use the objects as they are now, after prior layers. Count the
  characteristics in the current walk. Reject static counts depending
  on power or toughness, including the count of different powers.
- CR 107.1b uses negative values in calculations and comparisons. A
  creature with power −1 and one with power 0 have different powers.
  Apply the zero floor for an ordinary effect to the total, after addition.
- CR 201.2a–b compares names. No name never qualifies for either a group
  with a common name or objects with different names. Count the current
  names including those of tokens and copies. Supported permanents have
  one name at a time.
- [CR 105.2](d108-protection.md) gives a colorless permanent no color,
  and a multicolored permanent two or more. CR 205.2 and [205.3m](d119-type-setting.md)
  distinguish card types and creature types. A permanent can supply
  multiple values. A value shared among permanents counts only once.
  Changeling supplies every creature type (702.73a).
- CR 202.3 gives a permanent with no mana cost a mana value of zero.
  An X off the stack counts as zero. [CR 122.1](122-counters.md)
  distinguishes different kinds of counters and their numbers.
- CR 109.2, 108.4. A battlefield count includes matching tokens.
  [CR 111.6](614-doublers-603.2d-additional-triggers.md) excludes a
  token from card counts even before state-based actions. A
  graveyard count looks at matching cards. In a count across both zones,
  the controller on the battlefield and owner of a card in a graveyard
  can differ. Count the current objects in each zone once. CR 102.2–3
  distinguishes each opponent in a multiplayer game. The highest count
  of one opponent is independent of how many the others control.

[Forge expressions, §§6.3–6.5](../forge/script-format.md) describe
`Count$Valid`, the dollar-separated list expressions and `HighestValid`.
Forge's AbilityUtils.xCount evaluates `MostCardName` by grouping the
filtered permanents by name and taking the largest group size.

CR 107.1b also affects comparisons of two life totals. Use the signed
life of each player. [CR 102.3](d115-for-each.md) and the supported
free-for-all format make the opponents all other players still in the
game. For "an opponent controls more … than you", compare the count
of each individual opponent with yours. A tie is insufficient.
[CR 603.4](603-triggered-abilities.md) allows a different opponent to
satisfy the same condition on resolution. [CR 613.8a](613-layers.md)
requires considering a change in a counted color or type when checking
whether one effect depends on another in that layer.
