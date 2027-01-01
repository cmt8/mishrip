# D-300 — Mobilize

[CR 702.181a, effective November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See also [attacking tokens](d107-enters-attacking.md), [token
replacements](d224-token-instructions.md), [resolution and last known
information](608-resolution.md) and [delayed triggers](603-delayed.md).
Tests in `crates/harness/tests/forge_mobilize.rs`.

- CR 702.181a, 508.1m, 508.4. Each instance triggers on declaring
  the creature as an attacker. The ability creates the specified
  number of tapped and attacking 1/1 red Warrior creature tokens.
  Those creatures were never declared and their controller chooses
  independently what each attacks.
- CR 608.2h–i, 603.3a. A variable count reads the specified objects
  as the ability resolves. A granted instance refers to the attacking
  creature, including its last known power if it has left play.
- CR 603.7a–e, 701.21a. The resolution establishes one delayed
  sacrifice for its batch, including the actual tokens created after
  replacement. At the next end step its controller can sacrifice
  only members of that batch still on the battlefield under their control.
