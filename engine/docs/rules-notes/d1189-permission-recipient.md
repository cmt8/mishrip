# D-1189 Explicit recipient of an exile permission

See CR 109.5, 400.7, 603.3a, 608.2h, 609.4b, 611.2a and 611.2c and the [Forge effect owner](../forge/effects.md).

- The controller of a triggered ability is fixed when it triggers. The permission belongs to that player even if someone else owns the source or the cards exiled. `EffectOwner$ You` gives the same result here as the default recipient.
- Count the matching permanents on resolution using their current types. In particular, count a creature that gained a qualifying subtype by changing controllers. Count each object only once.
- The permission tracks the resulting objects in exile and expires at the specified time. Casting still follows normal timing and any stated card restriction. See [D-526](d526-remembered-mana.md) for the spending option.
