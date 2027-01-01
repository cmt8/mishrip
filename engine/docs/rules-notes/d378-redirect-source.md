# D-378 — Changing a target to the source

[CR 115.3, 115.7a–f, 115.9, 400.7, 608.2b](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[Modern Masters 2015 notes](https://media.wizards.com/2026/downloads/MM2_Release_Notes/EN_MTGMM2_RELEASENOTES.pdf#page=30),
[Time Spiral Remastered notes](https://magic.wizards.com/en/news/feature/time-spiral-remastered-release-notes-2021-03-23).

- Check the stack target at announcement and again on resolution.
  A spell *with a single target* made exactly one target choice.
  A spell *that targets only a single creature* may target that
  creature several times. Forge's SpellAbilityProperty distinguishes
  singleTarget from numTargets in the same way.
- A redirect with no condition on the spell or ability can target one
  even if nothing can change. When it resolves, the same source must
  still be on the battlefield. Test it against the original spell's
  targeting rules and controller. Keep every other target, mode, slot
  and division. A single instance of a plural target cannot include the
  same object twice.
- If several slots can change, the redirect's controller chooses one.
  If the instruction instead changes the sole creature targeted by the
  spell, change all its occurrences together or none. Fire target
  triggers once for a new object, never for an unchanged target.
