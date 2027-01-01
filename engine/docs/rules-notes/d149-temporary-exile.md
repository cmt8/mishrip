# Temporary exile until the source leaves (D-149)

Rules summary based on [CR 610.3, November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and the [official examples in the Edge of Eternities release notes](https://magic.wizards.com/en/news/feature/edge-of-eternities-release-notes).

- **610.3 and 610.3a–b.** The first zone change does nothing if the
  relevant event has already happened since the spell or activated
  ability went on the stack, or since the ability triggered. In this
  implementation that event is the original source leaving the
  battlefield. A subsequent, independent instruction still happens if
  the ability resolved ([608.2b–c](608-resolution.md)).
- **610.3c–d.** Immediately after the event, a second one-shot effect
  returns the card under its owner's control. If several effects arise
  from simultaneous events, perform the returns together. There's no
  triggered ability to put on the stack and no priority between the
  source's departure and the return.
- **[400.7, 111.8](608.2c-400.7j-those-cards.md)** and
  **[903.9a](903-commander.md)**. Follow the new object in exile.
  If the commander goes to the command zone it can no longer return
  this way. Declining to move it leaves the effect intact. A token
  can't return.
- **[702.26d,k,n](d108-phasing.md)** and **[800.4a](800.4-leaving-the-game.md)**.
  Phasing preserves the source's identity and doesn't cause the
  event. If the player owning the source leaves, the card can still
  return. If the player owning the exiled card leaves, the card goes
  with them.
- **[712.11](712-double-faced-cards.md)** and
  **[303.4f–g](303-auras-613-control.md)**. Use the front face for a
  returning double-faced card. If it can't enter it stays in exile.
  An Aura's controller chooses a legal host as it enters. With none
  the Aura stays in exile. The effect has ended either way.
- **[614–616](614-616-replacement-prevention.md)** and
  **[603](603-triggered-abilities.md)**. Both moves go through the
  replacement pipeline, and only performed events can cause triggers.
  A trigger for a specific blocking pair ([509.3b,d](603-triggered-abilities.md))
  can refer to the other creature without targeting it. If that creature
  left the battlefield, there's nothing to exile.

See [Forge ChangeZone](../forge/effects.md) and the invented tests in
`crates/harness/tests/forge_temporary_exile.rs`.
