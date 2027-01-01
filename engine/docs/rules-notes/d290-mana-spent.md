# D-290 — Actual payment totals and cast-trigger amounts

[CR 601.2f–i](601-casting-602-activating-605-mana.md),
[CR 603.2–3](603-triggered-abilities.md),
[cast payments and copy rules](d288-cast-mana.md) and
[spell mana value](d204-spell-mana-value.md).

- The total mana spent to cast a spell includes colorless units and
  repeated colors. The cost can exceed or fall below the mana value.
  An announced X and a spell's mana value are separate facts.
- A cast trigger sees the payment on the casting event. Preserve that
  payment with the other event facts. If someone counters the spell in
  response, the trigger still sees the same quantity and colors (CR
  608.2h). A copied trigger carries the original event's facts.
- An ability that triggers when a spell is copied sees a spell with no
  actual payment even if the original had one (CR 707.10).
- A permanent spell's own entry replacements can count the mana spent
  to cast it (CR 400.7d). Other arrivals have no such payment.
- The source that produced each mana unit is a different question.
  Expressions filtered by the producing source require that information.

Invented games in [forge_mana_spent.rs](../../crates/harness/tests/forge_mana_spent.rs).
