# D-2584. Assemble a face in printed order

CR 113.2c allows a single object to have multiple abilities,
including repeated instances. Preserve them even when a keyword expands
to several abilities. The order matters to replayed choices, links and
interned ability identifiers.

A single translation context owns the record usage checks, links and
diagnostics for a face. Read printed characteristics and inherent
abilities first. Recognize each keyword once in the previous precedence
order. A recognized but malformed line must report its blocker and stop,
even if a later reader could accept a weaker form. Defer equip and keep
the printed line number with each other ability.

Read spell and activation records before evaluating the triggers and
static or replacement rules that depend on them. Finish by checking
class levels, ordering the abilities, installing grants and validating
links and stars. Check unconsumed records and compare against the source
text only after the final definition is available.

Moving the stages to private functions reduces the size of the stack
frame kept alive while a nested grant compiles. No new card metadata,
rules identifiers or choices are introduced.
