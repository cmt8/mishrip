# D-602 — Total power of creatures that died together

Comprehensive Rules effective November 6, 2026.
[CR 603.2c, 603.6c, 603.10a](603-triggered-abilities.md),
[CR 608.2h](608-resolution.md),
[CR 107.1b, 111.3, 614.16](d206-sized-tokens.md),
[CR 704.5f, 704.8](704-sba.md).

- A group death trigger counts matching creatures from one
  simultaneous event. Check type, token status and controller
  immediately before the move. A source that leaves during the
  same event still sees those creatures. A creature whose death
  was replaced with exile never joins this group.
- Add powers as those creatures last existed on the battlefield,
  including bonuses, counters and negative values. Apply the
  floor of zero only to the final token size under CR 107.1b
  and D-206. The cards in graveyards do not supply these values.
- Fix the token's printed power and toughness before token
  creation replacements. Extra copies have the same base size.
  A zero-toughness token can enter before state-based actions.

Invented games in `tests/forge_group_power.rs`.
