# D-897. Triggering on a door and on fully unlocking a Room

[CR 603.2–3, 603.6a, 603.10 and 709.5h–j](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective 2026-11-06), [shared type line](d896-rooms.md)
and [merged trigger events](d131-trigger-alternatives.md).

- A particular door's trigger watches for that half to unlock,
  both as the permanent enters and while it is on the battlefield.
  Look at the abilities after the event. Match the print identity
  of the half on the current object, including on a copy.
- A separate trigger watches for its controller to fully unlock
  a Room, which requires that the event change it from fewer
  than two unlocked doors to two. Unlocking a single door of a
  previously locked Room is insufficient.
- An ability watching for an enchantment entering or its controller
  fully unlocking a Room sees two different events when the doors
  unlock separately. Unlocking the second door causes no new entry.
  Queue the occurrences with normal controller, target, ordering,
  intervening-condition and extra-trigger handling.
