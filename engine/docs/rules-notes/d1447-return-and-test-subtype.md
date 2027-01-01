# D-1447 — Check the returned permanent’s subtype

* CR 400.7j, 608.2b,c,h. Only a legal graveyard target can be
  returned. The instruction checks what it is on the battlefield.
  A replacement that exiles it instead leaves no such permanent.
  Check after applying copy choices (CR 707.2) and type-changing
  continuous effects (CR 613.1d). A positive check may therefore
  succeed when no card with that subtype was originally targeted.
* CR 122.6, 614.1c, 704.4. Putting counters on the returned object
  is a separate instruction after entry. It is not an entry with
  counters. No state-based actions happen between the two steps, so
  even a 0/0 can survive by receiving those counters.
* [2012 Defy Death ruling](https://mtg.wtf/card/avr/16/Defy-Death)
  and [Kaldheim release notes](https://magic.wizards.com/en/news/feature/kaldheim-release-notes-2021-01-22),
  Return Upon the Tide. Both check the battlefield subtype.
