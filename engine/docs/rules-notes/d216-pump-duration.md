# D-216. Duration of changes from resolving instructions

Comprehensive Rules effective 2026-11-06. See [continuous
effects](611.2-lasting-effects-615-prevention.md), [turn
boundaries](d109-cast-and-activation-rules.md) and
[additional phases](d194-extra-phases.md).

* **611.2a–c.** An effect from resolving a spell or ability lasts for
  its stated duration. No stated duration means the rest of the game.
  The set of objects whose characteristics change is fixed when the
  effect begins. The source can leave without ending the change.
* **400.7.** A change applied to a permanent cannot follow its card to
  another zone or a later incarnation of that permanent. Forge's
  Perpetual is a different operation and stays blocked.
* **500.4, 514.2, 800.4m.** The default Pump duration ends at cleanup.
  Until your next turn ends as the controller's next turn starts, even
  an extra turn, or as it would have started if that player left.
* **113.12, 611.2c.** A rule such as a restriction on blocking is
  distinct from a change to a characteristic. Only accept a duration
  where the engine tracks it for that kind of effect.

Invented tests in forge_pump_duration.rs.

* **511.3, 500.4.** End-of-combat changes survive through priority
  in the end of combat step, then expire before a following phase.
  In particular a second combat has a fresh set of attackers,
  blockers and restrictions.
