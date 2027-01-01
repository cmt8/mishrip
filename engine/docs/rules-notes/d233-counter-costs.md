# D-233. Paying with counters from one or more permanents

Comprehensive Rules effective 2026-11-06. See [counters](122-counters.md),
[removing counters](d150-remove-counters.md),
[casting and activating](601-casting-602-activating-605-mana.md),
[mana payments](d239-tap-mana.md) and [resolution](608-resolution.md).

* **118.3, 118.12.** A cost to remove a given number requires payment in
  full. An optional payment during resolution can be chosen only if it
  can be paid. Declining the payment and being unable to pay both leave
  the corresponding “if you do” action undone.
* **122.1–3.** Pick the exact number of counters. Unless a kind is
  specified, any combination of kinds works. “From among” permits
  splitting that number over several permanents. Count a permanent
  only once even if it satisfies multiple alternatives. A zone change
  makes counters cease to exist and does not pay to remove them.
* **115.1, 400.7, 602.2b, 601.2c,g–h.** These are payment choices,
  separate from targets. “This” requires that same permanent. Other
  choices use the specified subset of permanents the payer controls.
  Retain enough eligible counters during mana production, then make
  the choice from the permanents still present. A permanent can tap
  and supply counters. If the cost also sacrifices the source, remove
  the counters before moving it.
* **704.3–5.** Check state-based actions after finishing the activation
  or resolution, including when a permanent loses its last loyalty or
  toughness boost.

The Forge cost RemoveAnyCounter specifies a quantity, a kind or Any,
and a source expression. The fourth field names it for display.
Invented gameplay and refusal tests are in forge_remove_counter_costs.rs.
