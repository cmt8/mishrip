# D-1137 Rolling a die as part of a mana ability

See [D-181](d181-roll-dice.md), [the Commander Legends release notes](https://magic.wizards.com/en/news/feature/commander-legends-battle-baldurs-gate-release-notes-2022-06-01)
under Vexing Puzzlebox and Forge’s RollDiceEffect and TriggerRolledDieOnce.

* **CR 605.1a, 605.3, 601.2g–i.** A targetless, nonloyalty activated
  ability which can produce mana still qualifies when another instruction
  rolls a die. Add mana, then roll in the same resolution, including
  during payment. No player can respond in between.
* **CR 603.2c, 603.3, 706.2.** The counter trigger observes a single
  event, even for multiple dice. For ordinary numbered dice add the
  modified results together. This differs from taking the highest
  result or triggering for each die. Preserve the event amount on the
  waiting trigger until priority and through resolution.
* Keep ignored or planar dice out of this path. Restrict the mana
  continuation to one plain die after a tap, with no table or following
  instructions. Exercise saves before the roll and with a waiting stack
  item, manual activation, casting and a separate modified batch in
  `forge_mana_roll.rs`.
