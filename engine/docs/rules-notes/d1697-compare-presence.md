# D-1697. Comparing permanents against one opponent at a time

See [CR 102.2–3, 109.5, 608.2h, 701.20, 701.23 and
701.24](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective 2026-11-06).

- Check a condition on a resolving instruction when that instruction
  is reached. Compare the controller's permanents with each opponent's
  permanents individually. An opponent must have strictly more matching
  permanents. A tie or a greater collective total is insufficient.
- With a satisfied condition, follow the ordinary search, reveal, move
  and shuffle instructions. The search permits finding fewer cards of
  the stated quality, including none. Without a satisfied condition
  there is no search or shuffle.
- One pinned input uses a combined opponent count despite the individual
  comparison in the card wording. Correct that count only under both
  D-250 fingerprints. An unreviewed combined count remains unsupported.
