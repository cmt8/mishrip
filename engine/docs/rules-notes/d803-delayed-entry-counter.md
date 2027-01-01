# D-803 — Check the controller of a delayed return before adding counters

See [delayed triggers](603-delayed.md), [Forge effects](../forge/effects.md)
and CR effective 2026-11-06.

- CR 603.7a–c, 603.7e and 400.7. The delayed ability created
  as an ability resolves has the same source and controller. It
  refers to the specific card just exiled until that card changes
  zones. A token cannot return (CR 111.8).
- CR 110.2a and 400.7j. By default the returning card enters under
  its owner's control. An effect that changes where it goes can
  leave no permanent to inspect. The later instruction can find
  the new permanent if the card did enter.
- CR 608.2c, 608.2h and 113.7a. Check that permanent immediately
  after the move, before other triggered abilities can resolve.
  If its controller is the controller of the delayed ability,
  put counters on the original source. The return still happens
  if the source has left, and a new object represented by the
  same source card receives no counters.
