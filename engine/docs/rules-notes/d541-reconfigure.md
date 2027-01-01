# D-541 — Reconfigure

Rules effective November 6, 2026. See
[CR 301.5c, 702.151](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[attach](d114-attach.md) and [layers](613-layers.md).

* CR 702.151a. Each instance gives two separate abilities with the
  same cost. Activate either only as a sorcery. Attach targets
  another creature you control. Unattach is untargeted and requires
  the permanent to be attached to a creature when activated.
  These are distinct from equip abilities under CR 702.6.
* CR 301.5c–d. An Equipment creature with reconfigure can attach
  to another creature. The host can change controllers afterward.
  Losing Equipment or losing the host still leads to detachment.
* CR 702.151b, 613.1d. A successful attachment of an Equipment
  with reconfigure begins a type-changing effect. This works
  regardless of the way it became attached. Remove creature and
  the subtypes it no longer supports until this attachment ends.
  Losing abilities does not by itself end the type change.
* CR 704.5p. If another effect makes the attached Equipment a
  creature again, it detaches as a state-based action even though
  it still has reconfigure.
* CR 701.3b, 400.7. Attaching again to the same host is a no-op.
  A new attachment or a zone change ends the earlier effect.

Forge CardFactoryUtil.java expands the keyword into Attach and
Unattach activations. GameEntity.java checks the creature exception
and Card.java creates a separate removal of the creature type until
the attachment or the permanent ends.
