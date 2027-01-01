# D-372 — Copy effects lasting until end of turn

[CR 400.7, 514.2, 611.2a, 613.2a, 614.12, 616.1c, 702.26f,
707.2–5, 707.8](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(2026-11-06). See also [copying permanents](707-copies.md).

- Snapshot the target's copiable values on resolution. For a card in
  a graveyard use its front there. Require a legal target and the same
  source on the battlefield. For an entry replacement, choose from the
  battlefield before the permanent enters.
- Apply entry replacements and triggers with the copied values, including
  any exceptions. A copy of this object gets its current copiable values
  without inheriting the deadline.
- The first temporary copy remembers the underlying copy effect or the
  absence of one. Further effects ending at the same cleanup replace
  the visible copy only. A later permanent copy supersedes the previous
  one entirely. Leaving the battlefield ends the link to that object.
- End these effects in cleanup, including for phased-out objects.
  Changing form on the battlefield does not move the object, untap it,
  remove counters or cause an entry. Re-evaluate continuous effects.
- Other durations and effects changing a different permanent require
  separate support.
