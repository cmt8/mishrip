# D-811 — Resolve each opponent’s public or secret choice before the consequences

See [CR 101.4, 608.2c–h and 609.3](d115-for-each.md),
[secret choices](d777-secret-numbers.md),
[draws](d113-each-player-draws.md),
[token events](d542-mixed-token-creation.md), [control](d552-opponent-targets.md)
and [CR 111.2, 115, 121.2, 611.2c, 613, 704.4](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective November 6, 2026).

- Each opponent chooses one word during resolution in APNAP order.
  The words themselves are always possible choices. Public answers
  are known to later choosers. When a spell specifies secrecy, reveal
  all answers together after the last choice. Only then perform any
  consequences, in printed order. No player is targeted.
- For each member of a group, a spell may instruct its controller
  to take a creature that member controls. Choose using current
  control, with no targeting. A player without a creature contributes
  none. Gain control of the selected set together, untap that set,
  then give those same creatures haste. End both continuous effects
  during cleanup.
- Treat each instruction for a group as one action. A single token
  instruction produces a simultaneous batch with one count per
  creator. A shared reward gives the controller one per chooser and
  each chooser one. Perform draws one at a time in APNAP order, then
  continue to the next instruction. Check state-based actions after
  resolution.
- For damage conditioned on unanimous answers, check each answer
  against the complete group. With a split decision only the
  specified subset takes damage, all in one event.

Forge GenericChoice uses a temporary chooser, Pump notes its answer,
and RepeatEach filters by those notes. The secret form instead tests
the number of opponents with each answer. Validate note names, filter
references, continuations, branch comparisons and cleanup.
