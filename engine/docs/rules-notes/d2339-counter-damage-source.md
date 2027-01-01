# D-2339 — Testing the counters of a combat damage source

See [Comprehensive Rules](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [Marcus, Mutant Mayor](https://mtg.wtf/card/pip/109/Marcus-Mutant-Mayor).

* CR 603.2c, 603.4, 608.2c. Each instance of combat damage by
  a qualifying creature to a player triggers separately. The counter
  test follows the instruction to draw. It is evaluated on resolution
  and does not prevent a trigger from going on the stack.
* CR 608.2h, 608.2k. Check the counters on the specific source of
  damage. This is the same object even after a change of controller
  or card type. If it left the battlefield, use the last known
  information for the test. Do not recheck that it is a creature.
* CR 400.7, 609.3. A positive test draws for the ability's
  controller. Otherwise place the specified counter on that
  permanent if it is still present. A new object represented by
  the same card cannot receive that counter.
