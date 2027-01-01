# D-1556 Counters from a target's excess power

See [CR 107.1b, 113.7a, 508.5, 608.2b,h and 613](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- The attack declaration identifies the defending player. A target must
  be a legal creature controlled by that player at selection and again at
  resolution. If the only target is illegal, no part resolves.
- Read power after the tap instruction, including then-current effects
  and negative power. An already tapped creature still supplies power.
  A difference of zero or less places no counters.
- Forge's `ParentTargeted$CardPower` refers to the preceding tap target.
  `Count$CardPower` refers to the source of the ability, which may be
  different from the permanent granting it. Require the two exact inputs
  and a single unambiguous parent target.

Tests in `forge_power_gap.rs`.
