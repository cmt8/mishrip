# D-910 Expand graft into entry counters and an optional transfer

See [CR 702.58a–b (November 6, 2026)](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[CR 603.4, 603.6a](603-triggered-abilities.md),
[CR 122.5, 122.6](122-counters.md) and
[CR 614.16, 616.1](d316-move-counters.md).

- Every graft instance independently modifies how this
  permanent enters, adding the specified number of +1/+1
  counters. A creature's own entry does not trigger its graft.
- A different creature entering under any player's control
  triggers each instance if the source has a +1/+1 counter.
  Check again when the trigger resolves. The ability has no
  targets. Its controller chooses whether to move one counter.
- If either permanent is absent or the recipient cannot
  receive the counter, the transfer cannot be made. Ordinary
  placement replacements apply on the receiving permanent.

Forge's `CardFactoryUtil` expands `Graft` into the same pair,
using `MoveCounter` for the transfer.
