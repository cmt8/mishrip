# D-2529 · Use the same rule queries during Forge translation

The [linked-ability rules](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(CR 607), delayed triggers (CR 603.7) and options at resolution
(CR 608.2d) are already modeled. This changes how the compiler decides
whether the model can express a script.

Follow actual choice fields, delayed indices, and nested effects when
checking a chain. Keep a note read for each player in its own scope.
A search leaving cards in the library must be followed by a search
that really shuffles that library. A later step mentioning a library
and an unrelated shuffle do not together supply that operation. Continue
to reject generic options that can demand an impossible payment, discard
or sacrifice. Keep free text, including literal card names, out of those
decisions. Use the published names of basic land types for wording and
compare typed sets for printed characteristics.
