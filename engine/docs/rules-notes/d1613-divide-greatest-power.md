# D-1613 Divide damage using the greatest creature power at cast time

See [Aether Revolt release notes](https://magic.wizards.com/en/news/feature/aether-revolt-release-notes-2017-01-06)
and CR 107.1b–c, 115.3, 601.2c–d, 608.2b and 707.10.

- Count the greatest current power among creatures the caster
  controls, including continuous effects and counters. A missing or
  nonpositive power gives no damage to assign. X here describes the
  division and does not add an X symbol to the spell’s mana cost.
- Announce distinct targets and, if any were chosen, assign all
  damage with at least one per target. The spell is the source. Changes
  to the battlefield after announcement, including payment of costs,
  do not change the assignments.
- Apply the chosen shares simultaneously to legal targets. Skip the
  shares of any targets that became illegal. A spell copy retains each
  share, including when a target is changed.

Tests in `crates/harness/tests/forge_divide_greatest_power.rs`.
