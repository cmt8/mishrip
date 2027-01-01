# D-1657. A triggered ability with one random mode

See [CR 603.3b–d, 700.2b,c,f,g and 707.10](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective 2026-11-06).

- A modal trigger gets its mode when put onto the stack. Apply
  the same legality test to every candidate before selecting one
  uniformly at random. If no mode is legal, remove the trigger.
- Only the chosen mode supplies targets. Keep the controller's
  ordinary choice of targets, including a choice of zero for
  an optional group. A required target must have a legal candidate.
- Copying the triggered ability preserves the announced mode.
  Changing its targets cannot randomize that choice again.
