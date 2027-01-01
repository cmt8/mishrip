# D-189. Scheduling extra turns

[Comprehensive Rules (2026-11-06)](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
lines 298, 313, 1723–1725, 2474–2476, 5244–5247, plus the extracts
for [603.7](603-delayed.md), [614–616](614-616-replacement-prevention.md),
[800.4](800.4-leaving-the-game.md) and [608](608-resolution.md).

* **500.7, 101.4.** Insert each extra turn immediately after the
  specified turn. Insert in APNAP order for multiple players. Take
  the last turn inserted first. Turns granted while taking an extra
  turn go before already scheduled ones. Regular turn order resumes
  where it left off.
* **800.4j–m.** The current turn continues when its player leaves.
  A turn belonging to an absent player never begins. Effects that
  would expire as that turn began expire at that point. In particular,
  an intervening extra turn need not cross any absent seat in the
  ordinary rotation.
* **500.6, 603.7a–e.** A delayed trigger for an extra turn's end step
  belongs to that turn alone. Keep its controller and source as they
  were when creating the turn. The trigger goes on the stack normally
  and can be countered.
* **104.2a, 104.3e, 800.4a.** Losing the game by instruction happens
  during resolution. The player leaves at once. If one player remains
  they win immediately.
* **614.10, 614.10a, 616.1.** An effect skipping a particular extra
  turn's untap competes with other step replacements. The turn-specific
  effect cannot carry over if another skip applied instead. A separate
  effect skipping the next untap can wait until the next occurrence.

Forge evidence: docs/forge/effects.md, cached AddTurnEffect.resolve.
Compile the number of turns and player set, with exact variants for
the skipped untap step and an end-step loss. Never collapse an extra
turn's delayed ability into the next end step of the game.

Tests in forge_extra_turns.rs exercise insertion order, multiplayer,
consecutive and nested turns, expiry, skipped steps, delayed triggers,
save and restore, public schedule and unsupported variants.
