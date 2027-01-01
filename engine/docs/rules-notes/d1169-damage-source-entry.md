# D-1169 Check the damage source’s entry this turn

CR 400.7, 603.2, 608.2h and 702.49 (2026-11-06). The object put onto the battlefield attacking by ninjutsu has entered this turn. A permanent attacking normally might have entered earlier. Changing controllers, copying or transforming does not create a new entry. The damage trigger continues to refer to that object after it leaves, including if the same card returns as a different object.

Forge uses `TriggeredSource$Valid Card.!ThisTurnEntered` for a count of zero or one. Support the positive test too, only on the permanent’s own damage trigger. `Cost$ Draw<1/You>` on a trigger uses the existing optional payment on resolution. Declining skips both actions. Accepting still draws when no card must be discarded. Test the history before and after removal and through a saved game in `forge_damage_source_entry`.
