# D-2034 Bonuses for declared attackers matching a filter

See [CR 508.3a, 508.3c, 603.2c–d and 611.2c](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [declared groups](d1087-declared-attack-groups.md).

- One declaration can trigger a group bonus for one or more
  matching attackers. Count and remember only the matching
  creatures at declaration, across all defenders. Use the same
  group for additional-trigger conditions.
- A creature entering attacking later does not qualify. A new
  object with the same name cannot substitute for a remembered
  attacker. Filter membership is tested when declared, so later
  type changes do not remove a remembered object.

Tests in `crates/harness/tests/forge_filtered_attack_groups.rs`.
