# D-423 — Vanishing and copies that gain it

[Comprehensive Rules effective November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See [counters](122-counters.md) and [copy effects](707-copies.md).

* CR 702.63a–c, 614.1c. Vanishing N gives an entry replacement
  placing N time counters on that permanent, an upkeep trigger
  and a sacrifice trigger. Vanishing without N gives only the two
  triggers. Each instance works independently.
* CR 603.4, 608.2a. At the start of its controller's upkeep the
  permanent must have at least one time counter to trigger. If
  that condition still holds at resolution, remove one.
* CR 122.2, 603.2, 603.6 and 702.63. Removing the final time
  counter from the permanent in any way triggers a sacrifice.
  No trigger occurs if there was no time counter to remove,
  the permanent enters with none, or counters cease to exist on
  a zone change. Adding a new counter in response doesn't undo
  the trigger. A player cannot sacrifice another player's
  permanent (CR 701.21a).
* CR 707.2, 707.9a and 616.1c. A copy exception adding
  vanishing only if absent checks copiable values. Keep an
  existing instance, even without a number. Newly added instances
  affect entry and survive copying.

Forge CardFactoryUtil.java builds the entry counters separately from
the upkeep and counter-removal triggers. CardFactory.java's IfNew keyword convention
on a copy checks whether the copied creature already has the keyword.
