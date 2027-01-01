# D-194. Additional phases, steps and repeated attacks

[Comprehensive Rules (2026-11-06)](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
lines 1725–1734, 1760–1762 and 1879, together with
[declarations](508.1-509.1-declarations.md),
[attack triggers](508-701-attack-triggers-keyword-actions.md),
[attack history](d128-attackers.md), [combat](506-511-combat-keywords.md),
and [replacement effects](614-616-replacement-prevention.md).

* **500.8–12.** Insert after the specified phase. More recent
  additions after that phase come first. A step added after a
  phase creates its own phase with only that step. An instruction
  that *you get* an extra step or phase applies only on your turn.
  A skipped step never starts.
* **500.6, 502–504.** A full additional beginning phase runs
  untap, upkeep and draw as usual, with their triggers and
  replacements. An isolated additional upkeep after combat has
  neither untap nor draw. It can itself be skipped.
* **505.1a–b.** The first main phase is precombat. All other main
  phases, including added ones, are postcombat.
* **508.1k–m, 508.4, 508.8, 511.3.** After combat ends creatures
  leave combat. Each new combat declares attackers anew. A creature
  first declared in the second combat still attacks for the first
  time that turn. A creature put onto the battlefield attacking
  has not been declared. Finishing a combat with no attackers also
  ends the first combat.

Forge evidence in docs/forge/effects.md, docs/forge/script-format.md,
cached AddPhaseEffect.resolve and TriggerAttacks. Limit insertions
to identified current-phase boundaries. Check FirstAttack and
FirstCombat at declaration. ConditionFirstCombat on an instruction
checks the current combat when resolving that instruction.

Tests in forge_extra_phases.rs exercise nested, repeated and skipped
additions, attack history, trigger timing and unsupported forms.

**508.1k, 508.4, 608.2i, 400.7.** For an untap instruction that
refers to permanents that attacked this turn, intersect the current
permanents with the turn's declaration history, retaining a
declared attacker that left combat but excluding a returned card.
For the source plus a matching set, include a source still present
only once. See [D-128](d128-attackers.md) and [608](608-resolution.md).
