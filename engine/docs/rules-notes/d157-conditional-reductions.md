# D-157 — Conditional reductions to the cost of a spell

Rules effective 2026-11-06. See the extracts for
[601.2a–i](601-casting-602-activating-605-mana.md) and
[118.8–9](118.9-alternative-costs.md).

- CR 601.2a, f. Judge a condition on the total cost with the spell on
  the stack. A card cast from hand no longer counts toward hand size.
  A card cast from the graveyard no longer contributes types to delirium.
  A check of spells already cast this turn excludes the proposed spell
  until 601.2i.
- CR 118.7a, 118.9d, 601.2f. Reductions to generic mana apply after
  increases, including commander tax, and can apply to an alternative
  cost. Multiple reductions can apply. They cannot remove a colored
  symbol or produce a negative cost.
- CR 601.2f–h. The total is locked before making mana. Tapping or
  sacrificing something for mana, or paying another cost, cannot undo
  an applicable reduction or add a new one.

In pinned Forge, `StaticAbility.checkConditions` checks a named
condition, a card count (`IsPresent`, defaulting to at least one on the
battlefield) or a numeric check (`CheckSVar`, defaulting to at least
one). `CostAdjustment.checkRequirement` checks the spell and caster.
`Secondary` lets separate reductions share a printed sentence. Each
has its own test. Leave target-based, relative and colored reductions
blocked until the announcement and payment choices model them.

## D-225. First matching spell each turn

CR 601.2f,i, 608.2i. Test the matching spells already cast by the
caster this turn, even before this permanent entered or came under that
player's control. Countering one of those spells later leaves the record
intact. An earlier copy put on the stack without casting is absent.
CR 708.4. Test the face-down status of the announced spell and of earlier
spells at the time they were cast. Their identity or status later in
the turn has no bearing. Forge's CostAdjustment checks OnlyFirstSpell
against the caster's this-turn history filtered with ValidCard. Additional
qualifiers such as ValidSpell must be supported independently.
