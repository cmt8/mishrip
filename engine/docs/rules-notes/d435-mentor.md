# D-435 — Mentor

Rules effective November 6, 2026. See
[CR 702.134](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [CR 608](608-resolution.md).

* CR 702.134a–b, 603.3d. Mentor triggers for each instance on
  a creature declared as an attacker. Choose an attacking creature
  whose power is less than that creature's power. Without a legal
  target the trigger cannot stay on the stack.
* CR 608.2b, 113.7a, 107.1b. Check targeting again at resolution,
  including whether the target is still attacking. Compare current
  signed power, using last known information for an absent source.
  The source need not still be attacking. If the target remains
  legal, put one +1/+1 counter on it through normal replacements.
* CR 702.134c. A trigger watching for a permanent mentoring another
  creature is a separate mechanic. No new event watcher is enabled.

Forge CardFactoryUtil.java creates an attack trigger with a mandatory
target, an attacking creature of lesser power, and evaluates the
source's power for that comparison.
