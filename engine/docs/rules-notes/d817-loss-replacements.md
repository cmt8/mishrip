# D-817 — Exile a permanent and set life instead of losing

Read [state-based actions](704-sba.md), [loss prohibitions](d807-game-outcome-prohibitions.md),
[setting life](d812-set-life.md) and [CR 400.6 and 704.7](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
The [Exquisite Archangel ruling of 2017](https://www.tcgplayer.com/product/126425/magic-aether-revolt-exquisite-archangel)
covers simultaneous lethal damage.

- CR 104.3, 614.1a, 614.6, 614.17 and 616.1. Determine whether
  the loss can happen first. If several replacements apply, the
  affected player chooses one. Replacing a loss also works for
  an explicit lose-the-game instruction.
- CR 704.3, 704.5a–c, 704.6c and 704.7. Only one replacement
  applies to all simultaneous losses for that player. The next
  check can find poison, commander damage or nonpositive life
  again. The failed draw is consumed in the first check.
- CR 119.5, 119.7–8 and 614.6. Apply the gain or loss through the
  ordinary replacement pipeline. The exile is independent of any
  changes to, or prohibition on, the gain or loss.
- CR 400.6. When lethal damage would send the same permanent to
  its owner's graveyard as the replacement would exile it, the
  permanent's controller chooses its destination. The life
  instruction still applies in either case.
- Forge GameLoss with ReplaceWith may lead to ChangeZone on Self
  followed by SetLife. Keep this form separate from CantHappen.
