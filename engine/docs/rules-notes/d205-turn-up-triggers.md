# D-205 — Triggering on turning face up

[Comprehensive Rules, 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [the D-203 special action](d203-face-down.md).

- CR 603.2–2c, 603.10. Check the battlefield immediately after
  the event, including the newly visible abilities and characteristics
  of the permanent itself. A single ability matching it through more
  than one alternative triggers once.
- CR 708.8, 708.11, 702.37b. A turn-up event differs from entering.
  Apply an as-turned-up replacement, including a megamorph counter,
  while turning up, before testing post-event trigger conditions.
- CR 116.2b, 117.5, 603.3b. The action is complete before its
  triggers go on the stack. Run state checks and put all waiting
  triggers on the stack in the usual order before returning priority.

Forge's TriggerTurnFaceUp tests ValidCard and optionally ValidCause.
It records the card as TriggeredCard. Only the former filter is
supported. Explicit cause conditions stay blocked.
