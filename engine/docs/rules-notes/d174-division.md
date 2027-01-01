# Dividing an effect among targets (D-174)

[Forge's DividedAsYouChoose](../forge/effects.md) can refer to
dividing damage, counters or prevention among targets. A card with
choices made during resolution instead of targets needs different
handling. D-174 covers fixed amounts and a single target group per
divided instruction.

- [601.2c–d and 602.2b](601-casting-602-activating-605-mana.md),
  [603.3d](603-triggered-abilities.md). Choose all the targets, then
  assign the amounts, then pay. This also applies when activating
  abilities and putting triggered abilities on the stack. Each chosen
  target must have at least one. If there's only one possible division,
  record it automatically. [107.1c (November 6, 2026)](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
  lets a player choose zero for “any number” of targets.
- [707.10 and 707.10c](707-copies.md),
  [115.7f](118.9-alternative-costs.md). A copy gets the assigned
  shares. If a target changes, its new recipient gets that slot's
  share. Copies and changes of target keep the original number of slots.
- [115.3 and 608.2b](d113-several-targets.md). One group requires
  distinct targets. Recheck them individually and lose the shares of
  any that became illegal. The remaining recipients are affected at
  once. Subsequent instructions still happen if at least one target
  remains legal or none were chosen. See also the [Electrolyze ruling
  in the Iconic Masters release notes](https://magic.wizards.com/en/news/feature/iconic-masters-release-notes-2017-09-11).
- [615.7](614-616-replacement-prevention.md). Preserve the shield
  of each recipient independently as damage is prevented later.

Invented games in `crates/harness/tests/forge_division.rs`.
