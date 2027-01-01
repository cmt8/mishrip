# D-270 — Defending players and attack restrictions

Comprehensive Rules effective November 6, 2026. See the extracts in
[declaring attackers and blockers](508.1-509.1-declarations.md),
[planeswalkers](306-planeswalkers.md), [poison](122-counters.md),
[the monarch](d141-monarch.md), and [entering combat](d107-enters-attacking.md).
Tests in `crates/harness/tests/forge_attack_destinations.rs`.

- CR 508.1b–d. Test each proposed attack against all restrictions
  before maximizing the number of requirements a declaration obeys.
  An attack that breaks a prohibition is unavailable even if a creature
  must attack, is goaded, or could pay an attack cost. Keep all legal
  alternatives, including declining to pay an optional tax.
- CR 508.5–5a, 802. A prohibition on attacking a player alone leaves
  their planeswalkers legal. A condition on the defending player uses
  that player's information for an attack on them or on one of their
  planeswalkers. Check defenders separately in multiplayer.
- CR 122.1f, 726.1. One poison counter suffices for a poisoned player.
  Use the actual monarch designation. A game may have no monarch.
- CR 508.1c,f, 508.4c, 506.4. Check continuous effects and tapped
  status at declaration, before attacking taps anything. Gaining or
  losing a restriction afterward does not retract a declaration.
  Putting a creature onto the battlefield attacking bypasses the
  declaration and its restrictions. Battles remain unsupported.
