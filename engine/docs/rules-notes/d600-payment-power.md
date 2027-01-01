# D-600 — Mana spent compared with the trigger source's power

Comprehensive Rules effective November 6, 2026.
[CR 601.2f–i, 603.4, 608.2h](d340-cast-payment-checks.md),
[CR 107.1b, 613.1, 613.4](d383-cast-mana-value.md),
[CR 601.3, 609.4](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- Count the mana actually spent on the spell. Keep this amount
  even if the spell is countered before the trigger resolves.
  A free spell can qualify when the source has negative power.
- An intervening condition compares this amount to the source's
  signed power at trigger time and again at resolution. Recheck
  power after changes to that permanent. Use its last known
  characteristics after departure.
- Permission to cast colorless spells and artifact spells as
  though they had flash accepts either category. Timing permission
  does not waive costs or override casting prohibitions.

Invented games in `tests/forge_payment_power.rs`.
