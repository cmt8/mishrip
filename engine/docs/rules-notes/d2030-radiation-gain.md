# D-2030 Gain life from radiation

See [CR 119.3, 122.1i, 603.4, 608.2c, 729.1](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[the Fallout release notes](https://magic.wizards.com/en/news/feature/magic-the-gathering-fallout-release-notes)
and [radiation](d678-radiation.md).

- A static rule changes the life instruction of the inherent
  radiation trigger. Check whether the affected player has this
  rule when that instruction resolves. Multiple grants of the
  same rule give no additional life.
- Propose ordinary life gain for the number of nonlands milled.
  Replacement effects and prohibitions apply to that gain. Mill
  and remove rad counters exactly as before, even if gain is
  prohibited. Unrelated life loss is unaffected.
- A damage trigger can grant rad counters even after its source
  leaves the battlefield. In that case the static ability will
  not apply when radiation resolves.

Tests in `crates/harness/tests/forge_radiation_gain.rs`.
