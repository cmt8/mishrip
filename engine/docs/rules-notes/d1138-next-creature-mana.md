# D-1138 Setting up the next cast while tapping for mana

See [D-654](d654-next-creature-entry.md) for the spell link.

* **CR 605.1a, 605.3b, 601.2g–i.** The activation resolves immediately
  and creates a delayed trigger before the current spell becomes cast.
  The current spell qualifies if it is a creature spell. If the player
  floats mana or uses it for another purpose the trigger still waits
  for that player's next creature spell this turn.
* **CR 603.7a–e, 514.2.** The delayed ability has its own lifetime,
  independent of the mana and the source. Each activation creates a
  distinct ability. Casting consumes it once. If unused it expires
  this turn.
* **CR 400.7, 614.1c, 614.12, 616.1.** The trigger resolves on the
  stack. A replacement created on resolution applies exclusively to
  the identified spell moving from the stack to the battlefield.
  Counters from other replacements still apply, subject to the
  ordinary ordering and prohibitions. No marker carries to a new
  object after a zone change.

Forge encodes a command-zone one-shot trigger and explicit self removal
after the entry replacement. Check the entire instruction chain.
Exercise cast timing, use for a noncreature, turn expiry and saves
in `forge_next_creature_mana.rs`.
