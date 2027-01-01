# D-1254. Mandatory blight

Sources [CR 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [Lorwyn Eclipsed release notes](https://magic.wizards.com/en/news/feature/lorwyn-eclipsed-release-notes).

- **701.68a–c, 608.2d, 609.3.** To blight N, the affected player chooses
  one creature they control for all N -1/-1 counters. Any creature eligible
  for those counters is legal regardless of toughness. This choice does not
  target. If no creature is eligible, no counter placement occurs.
- **101.4, 608.2e.** For a simultaneous instruction collect public choices
  in APNAP order before applying any placements. Attribute the placement
  to the player who blights. Use the counter replacement pipeline, then
  check state-based actions at the usual point (704.3–4).
- **701.68d.** This step covers the instruction. Listeners for a blight
  event, references to the blighted creature and optional costs require
  distinct tracking or payment checks and stay outside this step.
