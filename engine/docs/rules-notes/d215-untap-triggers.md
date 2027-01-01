# D-215 — Becoming untapped

[Comprehensive Rules, 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See [other players' untap steps](d196-untap-others.md) and
[untap restrictions](d179-untap-static.md).

- CR 502.3–4. After applying restrictions, untap the chosen permanents
  simultaneously. The step gives nobody priority. Keep triggers pending
  until priority would next be given, normally in the upkeep.
- CR 701.26b, 122.1d, 603.2e. Only a tapped permanent can become
  untapped. Removing a stun counter instead gives no such event.
  Entering untapped and remaining untapped also do nothing here.
- CR 603.2c, 603.10. Check the abilities and filters after the whole
  action. Each applicable permanent is one occurrence, even when more
  than one alternative of the same ability matches it.
- Forge TriggerUntaps tests ValidCard and identifies the changed
  permanent as TriggeredCard. The same applies to an untap caused
  by a spell or ability. A step-specific restriction or a count for a
  single trigger covering the whole group requires separate handling.
