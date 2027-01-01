# D-2585. Bound the stack used to describe nested instructions

Generated text serves two purposes. A client can display it, and the
Forge compiler checks for otherwise unaccounted words in the supplied
text. Preserve both the visible words and the internal markers for
targets, tokens, linked abilities, delays and emblems.

Keep the ordered special cases and exhaustive match in one place.
More involved descriptions receive the same mode, effect and bindings
they originally read. Child instructions still call the same dispatcher.
A sequence can describe a combination of instructions as one sentence,
so apply the recognizers for the whole sequence before rendering its
parts. A call describing one child need not retain the local variables
of every unrelated effect variant.

No changes to card structures, costs, effect order, views, or replay
data are intended. Compare every available compiled card and token,
its generated text, and all blockers. Check nested effects and builds
without optimization in addition to normal tests and no_std builds.
