# D-1870 Copy a card found by a library search

* [D-250](d250-reviewed-imports.md) and [CR 205.3, 308.2](205.3-subtypes.md). A creature subtype alone includes kindred instants and sorceries. Scion of the Ur-Dragon requires a Dragon permanent card. Correct only the ChangeType field when the full script and independent Oracle fingerprints agree.
* [CR 701.23–24](701-search-scry-surveil-library.md), [118.12](601-casting-602-activating-605-mana.md), [400.7j](400-hidden-information.md). The search may fail to find a card. A replacement that sends the chosen card to exile leaves it available as the model. A hidden destination does not. Shuffle in all cases.
* [CR 707.2, 707.4](707-copies.md) and [611.2](611.2-lasting-effects-615-prevention.md). Only the original permanent becomes a copy. Its zone and identity stay the same and no entry abilities fire. Expire the copy effect at cleanup.
