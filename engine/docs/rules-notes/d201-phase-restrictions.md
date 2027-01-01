# D-201. Timing restrictions on spells and activated abilities

[Comprehensive Rules (2026-11-06)](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
lines 1803–1811, 1998 and 2044–2051, together with
[601–602](601-casting-602-activating-605-mana.md),
[608](608-resolution.md), [D-109](d109-cast-and-activation-rules.md),
[D-173](d173-turn-limits.md) and [D-194](d194-extra-phases.md).

* **601.3, 602.5.** Check the prohibition before offering an
  activation or a cast. A permission to cast during resolution
  does not remove the spell's own restriction. A phase restriction
  does not require an empty stack.
* **506.8a–b, g.** The relevant boundary is the turn-based action
  of declaring attackers or blockers, including an empty declaration.
  A player with priority in the declaration step is past that point.
* **506.8c–e.** During combat means during any combat of the turn.
  Without that qualification, a restriction to before a point in
  combat refers to the first combat only. If the first combat skips
  blockers and combat damage, the last opportunity before either is
  during the declare attackers step.
* **500.8–10, 503, 505, 511.** Added upkeeps and combats count for
  ordinary phase restrictions. A restriction to the first combat
  does not reopen on a later added beginning phase.
* **800.4j.** A departed active player leaves no active player.
  A restriction to your turn or an opponent's turn fails then.

Forge evidence in docs/forge/script-format.md and the cached
SpellAbilityRestriction. Interpret ActivationPhases and
ActivationFirstCombat only at the root spell or activation. Keep
resolution conditions and trigger-only payment instructions separate.

Invented gameplay and refusal tests in forge_phase_restrictions.rs.
