# D-2119 — Checking excluded origins on entry

CR 111.1, 400.3, 603.2c and 603.6a (2026-11-06). An entry condition
excluding a zone checks the actual zone immediately before the event.
A freshly created token has no prior zone. It can trigger an entry from
anywhere except a named zone. Check all other characteristics, including
current control, on the resulting permanent.

A hand belongs to its cards' owner. Thus an entry from outside a hand and
one from the hand of a different owner under your control are disjoint
events. Together they cover entering from anywhere other than your hand,
including if a card was put on the battlefield without being played.
A separate spell cast watches the casting event and its own origin under
CR 601.2i. All branches can use the ordinary composite trigger and preserve
one trigger per associated event.
