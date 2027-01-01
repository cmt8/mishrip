# D-271 — Conditions on combat restrictions

Comprehensive Rules effective November 6, 2026. See the extracts in
[declarations](508.1-509.1-declarations.md), [evasion and combat
keywords](506-511-combat-keywords.md), [defending players](306-planeswalkers.md),
and [the monarch](d141-monarch.md). Tests in
`crates/harness/tests/forge_combat_conditions.rs`.

- CR 508.1a–f, 509.1a–c. A conditional prohibition is evaluated using
  the game state at that declaration. Conditions may change before
  blockers are declared. A creature actually declared as an attacker
  can be tapped at the blocker check even when it was untapped as
  attackers were selected.
- CR 509.1b, 506.4. Restrictions are cumulative. A legal block stays
  legal if an evasion ability later changes. Check allowed blockers
  before requirements, including forced blocks.
- CR 508.5–5a, 802.4a–b. A check on the defending player counts what
  the individual defender controls, including attacks on one of their
  planeswalkers. A check on the attacking player compares to the active
  player, not the combined forces of all opponents.
- CR 613.1, 611.3. Check the abilities a source currently has and use
  the completed layers to test characteristics at declaration. These
  restrictions do not modify power, toughness or types in the layers.
- CR 400.1, 402.3, 404.1, 111.6. A maximum over opponents compares
  their individual graveyards, omitting players who have left. Count
  cards, excluding tokens. The number of cards in hand is public and
  does not identify those cards. See [hidden information](400-hidden-information.md).
