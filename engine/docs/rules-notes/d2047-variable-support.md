# D-2047 Support X and draw for different kinds of counters

See [CR 107.3m, 122.1, 509.1b, 603.3d, 608.2b,h and 701.41a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- A permanent's own enters trigger uses X as declared on the spell
  that became that permanent. Choose up to X distinct other target
  creatures as the ability goes on the stack. An instant or sorcery
  that supports X instead chooses up to X distinct target creatures
  when cast. Put one +1/+1 counter on each remaining legal target.
- Count each different kind of counter on the source once. Count
  the counters when the ability resolves, using last known information
  if the source has left. An ability granted to a creature uses that
  creature as its source and its controller for the draw.
- A restriction against blocking a specific attacker applies when
  declaring blockers. It does not remove existing blocks or follow
  the creature across a zone change.

Tests in `crates/harness/tests/forge_variable_support.rs`.
