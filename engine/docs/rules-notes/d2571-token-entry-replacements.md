# D-2571. Entry replacements on token templates

[CR 111.2–3, 614.12–13, 702.63 and 702.82](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

A token enters with its template's abilities, including devour or
vanishing. Apply token quantity replacements first. Each resulting
token then receives its own entry event. A copy uses its copied
values in place of the template. The prospective battlefield still
determines which of those abilities can actually apply.

A player may sacrifice creatures separately for each instance of
devour. The same creature cannot be used twice and a simultaneous
entrant cannot pay. Actual sacrifices through the replacement
pipeline happen before the tokens enter. Counter bonuses are subject
to the usual entry counter replacement and prohibition checks.

A positive fixed number of time counters works before the token has
an ID. Vanishing upkeep and last-counter triggers use the resulting
permanent's ID. Keep rejecting entry actions that need other
unverified token behavior.
