# D-785 — A second exile conditional on casting during a main phase

See [Time Spiral Remastered release notes](https://magic.wizards.com/en/news/feature/time-spiral-remastered-release-notes-2021-03-23)
under Return to Dust, [cast history](d175-cast-zones.md)
and [CR 115.3, 500.2, 601.2c, 608.2b–d, 707.10](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

* Choose a first target and optionally a different second target
  when casting. The release notes explicitly allow the second
  choice outside the caster's main phase. This matters for abilities
  that trigger when something becomes a target.
* Check all chosen targets when resolution begins. Exile the first
  if legal. Only offer the optional second exile if that target is
  legal and the controller cast this spell during their own main
  phase. A spell copy on the stack has no such cast event.
* Forge uses Count$IfCastInOwnMainPhase.2.1 to vary the maximum.
  Preserve the second target in every phase and use the main-phase
  test to gate just its exile as the rulings require.
