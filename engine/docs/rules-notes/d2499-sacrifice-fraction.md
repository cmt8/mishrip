# D-2499. Sacrificing a fraction of a targeted player’s nonlands

See [CR 107.1a, 603.3d, 608.2b,h, 701.9a, 701.17a and 701.21a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt), [Lord Xander, the Collector](https://www.mtg.wtf/card/snc/315/Lord-Xander-the-Collector) and [D-1766](d1766-targeted-fractions.md).

- Each targeted instruction checks legality and measures the relevant group at resolution. A target's hand, the defending player's library, and a target's nonland permanents are independent counts. Round each down where specified.
- Count every nonland permanent that player controls, even a permanent that cannot be sacrificed. The player chooses the required number from those they can actually sacrifice. A permanent that is also a land is excluded.
- Reuse the per-player fraction calculation only for a matching count, sacrifice group and mandatory player target. Test a response changing the total, odd counts, protected objects and saved state in `forge_sacrifice_fraction`.
