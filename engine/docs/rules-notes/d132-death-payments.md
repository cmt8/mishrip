# D-132 — Exiling the card that died as a payment

Rules effective 2026-11-06, with extracts in
[400.7e](d112-zone-change-triggers.md),
[603.3d, 603.5, 603.6c and 603.10a](603-triggered-abilities.md),
[118.3 and 118.12](601-casting-602-activating-605-mana.md)
and [701.13a](508-701-attack-triggers-keyword-actions.md).

- The ability belongs to the controller immediately before the death. The
  card goes to its owner's graveyard, which can belong to someone else.
  Its ability can find the new object only in that first zone. Moving it
  again, even back to the same graveyard, breaks the connection.
- The ability goes on the stack and takes its targets before the payment is
  considered. Check that the precise card is still there when the payment
  comes due. A replacement that sent it straight to exile prevented the
  death. A token that has ceased to exist cannot be exiled.
- The decision to pay is the only choice about that particular object. A
  normal replacement batch processes the payment. The paid branch follows
  it, including any new reflexive trigger and that trigger's own targets.
  See also [CR 603.12](d106-reflexive-and-lasting-triggers.md).

The [Forge cost reference](../forge/script-format.md) and the pinned
`Cost.java` specify any graveyard for `ExileAnyGrave`. In the narrow
`Card.TriggeredNewCard` form the event supplies the whole candidate set.
Other amounts, additional costs and unrelated deaths remain blocked.
