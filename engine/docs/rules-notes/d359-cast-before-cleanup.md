# D-359 — Casting outside sorcery timing with delayed sacrifice

[Comprehensive Rules effective 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See [delayed triggers](603-delayed.md) and [resolution](608-resolution.md).
Paraphrases follow.

* CR 117.1a, 307.5a and 609.4. A permission to cast a card as
  though it had flash changes timing only. It neither grants the
  keyword nor permits casting from additional zones. Prohibitions
  still apply. Check actual timing when the spell was cast. A
  casting player without priority, outside their own main phase
  or with another object on the stack meets the condition. Another
  timing permission doesn't change that fact.
* CR 601.2i, 603.7a,g and 707.10. Once that spell has actually been
  cast, the ability's delayed trigger exists. A copy put directly
  onto the stack wasn't cast. The player who cast it controls the
  delayed trigger even if control of the permanent changes.
* CR 400.7d, 603.7b–c, 701.21. Follow the spell only to the permanent
  it becomes. The permanent's current controller sacrifices it when the
  trigger resolves. If it never entered, left or left and came back,
  there is nothing to sacrifice.
* CR 514.1–3a. Detect the next cleanup trigger as that step begins.
  Discard, remove damage, expire turn effects and check state-based
  actions before putting it on the stack. The active player receives
  priority, and then another cleanup begins. This can be the same
  turn's next cleanup if the spell was cast during cleanup.

Forge's CardFactoryUtil.java encodes MayFlashSac as a timing-only
permission paired with a SpellCast watcher creating a delayed phase
trigger for Cleanup with one remembered object and SacrificeAll.
