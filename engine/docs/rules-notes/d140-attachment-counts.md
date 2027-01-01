# Attachments and a spell's casting zone (D-140)

The existing November 6, 2026 Comprehensive Rules extracts cover these
interactions.

- [301.5a, 303.4b and the layer walk](d125-qualified-statics.md).
  Distinguish an Aura or Equipment attached to the source from a permanent
  that the source is attached to. Judge current card types and control in
  the view of the relevant layer. A permanent satisfying both alternatives
  in a filter is still just one permanent.
- [608.2h, 113.7a and 400.7](d129-host.md). Count attachments when each
  instruction is reached. A source that has left supplies the count it had
  immediately before leaving. See also the [Commander Masters release notes,
  Kemba ruling on p. 59](https://media.wizards.com/2023/downloads/CMM_Release_Notes/EN_MTGCMM_ReleaseNotes_20230616.pdf#page=59).
  Phased-out objects are treated as absent ([702.26b](d108-phasing.md)).
- [603.4 and 603.10a](603-triggered-abilities.md). Test an intervening
  condition at trigger time and again at resolution. A leaves-the-battlefield
  event uses the relationship before the move, even if the attachment left
  at the same time.
- [601.2c, 601.2h](601-casting-602-activating-605-mana.md) and
  [608.2b](608-resolution.md). Check an attachment's target restrictions
  both when choosing it and again as resolution begins. A cost can sacrifice
  only a permanent the player controls ([701.21a](603-triggered-abilities.md)).
- [608.2c and 701.8a](608.2c-400.7j-those-cards.md). When one instruction
  destroys both hosts and attachments, determine the full set before
  performing any destruction. A filter for attachments of a targeted host
  makes only that host a target.
- [601.2a and 400.7d](d111-trigger-zones.md), [707.10](707-spell-copies.md).
  A spell that asks where it was cast from uses the zone from which casting
  began. A copy of that spell on the stack was never cast.

See [Forge filter and Count syntax](../forge/script-format.md).
