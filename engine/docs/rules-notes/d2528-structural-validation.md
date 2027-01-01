# D-2528 · Validate abilities and links by structure

This change concerns importing rules. It adds no new gameplay rule.
The existing [linked-ability rules](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(CR 607.1–2 and 607.5) require the actual matching pair of abilities.
CR 201 distinguishes a name from the ability or effect that uses it.
A name, token key or other string containing the spelling of an internal
variant cannot establish a link, introduce an effect, or create a reference
to a triggering object.

Read the typed script before play. Count actual occurrences, including
nested conditions, optional costs, effects, and quoted abilities. Keep the
checks for a whole face distinct from those for a single ability. Use
numeric indices directly, including invalid indices and repeated references.
Do not inspect formatted text, field order, or serialization names to
infer the presence or contents of a rule. No changes to state or replays
are needed.
