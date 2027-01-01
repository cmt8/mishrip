# D-918 Damage that cannot be prevented

Use [CR 101.2, 120.4, 122.1c, 510.2, 611.3, 615.5–13 and 616.1](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- Use the current battlefield abilities and controllers for each proposed
  damage event. Combat restrictions also cover blockers. A creature dealing
  damage by an ability during combat still deals noncombat damage. Losing
  the static ability ends the prohibition immediately.
- An applicable prevention effect can apply once (615.12a). Protection,
  static reductions and ordinary prevention do nothing to such damage.
  No damage is prevented, no prevention trigger fires and existing shields
  retain their capacity. Allocate a shared shield only among preventable
  hits. Other replacement effects, including multipliers, still apply.
- Independent actions still happen. Remove one shield counter for simultaneous
  damage, preserving the separate destruction rule. Record other independent
  instructions at the point the affected player orders the effect, then carry
  them out immediately after damage per 615.5. Instructions based on the
  amount **prevented** get zero. Instructions based on the amount that
  **would be dealt** get that amount even though it continues to be dealt.
  See [D-268](d268-prevention-counters.md), [D-269](d269-prevention-actions.md)
  and [D-911](d911-player-prevention.md).
- Forge's `PreventionEffect` with `AlwaysReplace$ True` indicates an
  independent action. This slice accepts no stack, conditional or temporary
  damage prohibition.
