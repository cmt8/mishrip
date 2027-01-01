# D-1698. Comparing the defending player's permanents

See [CR 508.5, 508.7, 603.4, 608.2a, 608.2h,
701.23 and 701.24](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective 2026-11-06).

- Determine the defending player for the individual attacking creature.
  That can be a player being attacked, the controller of a planeswalker
  under attack, or the protector of a battle under attack.
- Recheck an intervening condition when the trigger resolves. Compare
  current counts against that creature's defending player, including
  reselection of its destination in the meantime. If it left combat,
  use its last defender. Reselection never changes whom it originally
  attacked and never creates another attack trigger.
- A failed comparison on resolution skips the entire instruction,
  including any search or shuffle.
