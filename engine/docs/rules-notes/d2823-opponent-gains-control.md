# D-2823. Observe an opponent gaining control from a permanent’s controller

See the [Comprehensive Rules, 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[Zidane, Tantalus Thief ruling, 2025-06-06](https://mtg.wtf/card/fin/550/Zidane-Tantalus-Thief)
and [D-1662](d1662-lose-control.md).

- CR 603.2c, 603.3a and 603.10d. Check the previous battlefield,
  including its actual controllers and active abilities, when an
  opponent gains control from you. Trigger once per permanent,
  including the watcher if transferred at the same time. The
  watcher's controller immediately beforehand controls each trigger.
- CR 400.7 and 613.1b. A zone departure alone is not a transfer to
  an opponent. Neither is entering under a controller other than
  the owner. A change to a different opponent's control from someone
  else is irrelevant to your watcher. A copied ability on the old
  battlefield can observe the event.
- CR 514.2, 514.3a. Expiring temporary control can return a permanent
  to an opponent. Such triggers are handled before the next cleanup
  step. A temporary effect ending without changing the effective
  controller does nothing.
- Limit this script form to a printed trigger whose previous
  controller creates a fixed number of tokens. Retain the separate
  paired self-loss and departure trigger semantics in D-1662.
