# D-291 — Was specified mana spent to cast this spell?

[Cast payments](d288-cast-mana.md), [cast trigger facts](d290-mana-spent.md),
[trigger timing](603-triggered-abilities.md).

- CR 601.2f–i and 608.2c. Evaluate an instruction's payment test using
  the mana actually paid. Each specified symbol needs a separate unit.
  A red unit spent on a generic cost counts. A reduced cost or an
  alternative payment method may leave no mana of that color. Test each
  instruction independently, in order. Copies have no such payment
  (CR 707.10).
- CR 400.7d, 603.4, 608.2a and 608.2h. An intervening if about mana
  spent to cast the permanent is checked on entry before choosing
  targets and again on resolution. If the source left, the trigger uses
  its last known payment.
- A sacrifice instruction with an unless clause is different. It always
  triggers. Only sacrifice the permanent on resolution if the specified
  mana wasn't spent. If it returned before resolution, the new object
  cannot be sacrificed to that trigger (CR 400.7, 701.21a).

See [invented games](../../crates/harness/tests/forge_mana_predicates.rs).

When one verb deals damage to two disjoint groups under separate
payment conditions, evaluate both against the same state and apply
all the damage simultaneously (CR 120.3, 608.2c,
[damage maps](d258-damage-map.md)). Require disjoint recipients and a
single instruction. Overlap needs the recipient amounts combined.
