# D-1240 — From exile to attacking after blockers are declared

[CR 110.2a, 113.6m, 400.7, 406.3a, 508.4, 509.3g, 603.4, 608.2a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective November 6, 2026), [Assassin's Creed release notes](https://magic.wizards.com/en/news/feature/assassins-creed-release-notes),
[entries attacking](d107-enters-attacking.md) and
[unblocked attackers](d459-unblocked-attacks.md).

- A card moving itself from exile this way only watches from exile.
  Its owner controls the trigger. A face-down card has no such
  ability. It need not have been exiled by its own activation.
- Check each qualifying unblocked attacker immediately after its
  defender declares blockers. Include a creature put onto the
  battlefield attacking before that point. Later entry or loss of a
  blocker does not create another trigger.
- Recheck that same object's presence in exile as each instance
  resolves. If an earlier instance moved the card, the others fail
  the intervening condition even if the physical card returned.
- The trigger controller puts the card onto the battlefield attacking
  and chooses an attack destination independently. Entry does not
  tap the creature or declare it as an attacker. In the declare
  blockers step it enters unblocked.

Invented games in `tests/forge_exiled_attacker.rs`.
