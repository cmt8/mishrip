# D-1618 Count opponents who lost life or have less life

See [CR 119.2–5](d104-life-this-turn.md), [CR 800.4i](800.4-leaving-the-game.md),
[CR 608.2c,h](608-resolution.md) and the
[Commander Legends rulings for Belbe and Rakdos](https://magic.wizards.com/en/news/feature/commander-legends-release-notes-2020-11-06).

- An opponent who lost life this turn contributes one, even after
  several losses or after regaining life. Count actual loss after
  replacements, including payment. The separate total-loss
  expression sums all points lost, including multiple events.
- Both measures retain losses before an opponent left the game.
  D-104 originally counted only current players. The turn record
  includes departed players and clears with the next turn.
- In contrast, count opponents with less life than the controller
  using current totals for players still in the game. Take this
  measurement when instructed, including any earlier loss in the
  same resolution. A tie does not qualify.

Tests in `crates/harness/tests/forge_opponent_life_counts.rs`.
