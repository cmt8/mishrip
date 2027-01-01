# D-429 — Permanents entering untapped

Rules effective November 6, 2026. See [as a permanent
enters](614.12-enters-tapped-unless.md) and [replacement
order](614-616-replacement-prevention.md).

* CR 110.5b, 614.1c–d. Modify the tapped status of the proposed
  entry. Entering untapped does not untap a permanent already on
  the battlefield, and does not trigger untap abilities.
* CR 614.12 and 616.1. An external replacement must be active
  before entry. Check the entering object's characteristics and
  controller as they will be on the battlefield, including copies.
  A replacement making the permanent enter untapped can apply
  before one making it enter tapped or vice versa. The affected
  player chooses the order and the last modification determines
  the tapped status.
* CR 614.5. Each applicable replacement modifies the event only
  once. An instruction putting a land onto the battlefield tapped
  gives the event its initial status, subject to replacement.

Forge UntapEffect.java handles ETB separately, setting tapped to
false and omitting the ordinary untap notifications.
