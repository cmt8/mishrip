# D-2581. Recognizing complete modes

The compiler can recognize a complete instruction sequence before
building an ordinary chain. Scope each recognizer to the APIs it can
accept and keep the earlier recognizers first on every shared path.
For example, a sequence that starts with either a look or an effect
uses one recognizer from both dispatch arms. Each recognizer still
checks the actual root, context, fields and links.

Some checks depend on the fields regardless of which parameter came
first. A cast trigger can refer to the spell's targets. A token offer
can start with a per-player choice. The total mana value limit for
battlefield targets can apply to a return instruction as well as
destruction. Preserve their precedence across instruction families,
including malformed records that must produce a blocker.

Only a miss permits further matching. A recognized but unsupported
form stops translation of that mode, even if a generic chain could
read part of the script. An ordinary chain starts after all recognition
frames have returned. It owns its temporary memory bindings and restores
the enclosing bindings before checking the resulting mode.

The regression fixtures cover target limits, exact fields in alternate
orders and unsupported extra operations. Supply the referenced token
to both positive and negative token-offer fixtures so an absent token
cannot cause the intended rejection.
