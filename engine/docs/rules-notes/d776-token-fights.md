# D-776 A new token fights each opposing creature

See [fight](d133-fight.md), [created tokens](d113-created-tokens.md),
[simultaneous damage](d121-damage.md) and
[CR 101.4, 111.2, 115.10, 608.2c–d, 608.2h, 614.6, 701.14, 704.4](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- Snapshot the opposing creatures before creating tokens.
  Each of those creatures participates in at most one fight.
  No target is chosen. Shroud and hexproof do not change the
  number of tokens created.
- Creation is one event. Resolve its replacements before
  matching creatures. The controller chooses which new token
  fights each opposing creature. Extra tokens do not fight.
  No player receives priority and no state-based actions are
  checked between these instructions. This follows the
  [November 2015 release rulings](https://www.mtg.wtf/card/c15/36/Ezuris-Predation).
- Recheck creature status at the fight. Use current power and
  damage abilities. Process all fights in one damage batch,
  before any participant can die from that damage. Queue the
  resulting triggers normally.
