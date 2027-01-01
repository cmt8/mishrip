# D-2033 Counters on the source of player damage prevention

See [CR 615.5, 615.12, 603.8 and 603.10a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- A source dealing damage to the protected controller creates one
  additional instruction for this prevention effect. Apply that
  instruction immediately after the damage event and only once for
  that dealer. Distinct simultaneous sources count separately.
- Unpreventable damage still produces the extra instruction. If a
  different effect prevented all the damage first, this rule has
  nothing to apply to.
- Put the counter on the permanent supplying the prevention. Use
  the ordinary counter pipeline. A state trigger checks the resulting
  count and a leaves trigger uses the permanent's previous controller.

Tests in `crates/harness/tests/forge_prevention_source_counter.rs`.
