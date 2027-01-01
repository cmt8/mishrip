# D-192 — Choosing X targets and any number of targets

[Comprehensive Rules, effective 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See [activation costs](d185-activation-x.md) and [dividing a fixed
total](d174-division.md).

- CR 107.3a, 601.2b–c, 602.2b. Choose modes and announce X before
  selecting targets. For exactly X targets the controller must be able
  to choose that many legal targets. For up to X they can choose fewer,
  including none. The amount paid for X does not change.
- CR 115.3, 601.2c, 603.3d. Each instance of the word target needs
  distinct choices within that group. The same target can be chosen
  again for another such instance. Triggers use the same target rules.
- CR 608.2b. A spell or ability with one or more targets fails to
  resolve if all are now illegal. If it resolves, ignore an illegal
  target for the affected instruction. Choosing no targets when
  permitted leaves subsequent instructions intact.
- CR 707.10, 115.7d–e. A copy preserves X and the number of targets
  actually chosen. Permission to choose new targets changes their
  identities, keeping the count and each group's restrictions.

Use invented cards in `crates/harness/tests/forge_variable_targets.rs`
to check the decisions, payments, state after a save and resolution.
