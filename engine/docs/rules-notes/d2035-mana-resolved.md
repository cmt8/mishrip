# D-2035 Triggers after resolving a mana ability

See [CR 106.3, 106.12a, 113.2c, 603.2–3 and 605.1–5](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [the March of the Machine: The Aftermath release notes](https://magic.wizards.com/en/news/feature/march-of-the-machine-the-aftermath-release-notes).

- A mana ability may be activated or triggered. Check for the
  resolving source's trigger once at the end of the ability.
  A tap is unnecessary. A spell or ordinary ability adding mana
  is insufficient. Use actual production after replacements,
  including zero, and count separate mana abilities separately.
- The trigger that adds counters is an ordinary trigger. During
  casting it waits for the next priority check, above the spell.
  The relevant source must still have that trigger as the
  ability resolves. An ability that cost sacrificing the source
  can add mana without this trigger occurring.
- A limit applies to each granted instance on each recipient.
  A new grant from a returning source has its own limit.

Tests in `crates/harness/tests/forge_mana_resolved.rs`.
