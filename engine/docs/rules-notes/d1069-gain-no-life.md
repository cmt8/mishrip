# D-1069 Replace a life gain with zero

See [CR 119.5, 119.10](d104-life-this-turn.md),
[CR 119.7](d111-modes-and-life.md),
[CR 614.1a, 614.5 and 616.1](614-616-replacement-prevention.md)
and [Forge replacement fields](../forge/triggers-statics-replacements-keywords.md).

The word "instead" creates a replacement effect. Forge encodes it
with Prevent on a gain event. At the time a gain would happen,
the affected player orders applicable effects. Once the gain is
zero, there is no gain event to modify or to trigger abilities.
This includes gains from lifelink. The damage still happens.

A rule prohibiting life gain entirely can preclude an action or
exchange. Preserve that distinction by changing the amount on the
proposed gain. Keep the normal restrictions on who can gain life.
Do not generate a damage prevention event.
