# D-2562. Perform a simultaneous batch in event order

CR 400.7, 603.2, 603.10, 608.2h. Snapshot departures before the first
move. Apply the ready list in its existing order after all replacement
and entry choices. A move retains the old and new identities and the
cards actually exiled, including components of merged permanents.
Finish attachments, damage history, losses and entry designations
before detecting triggers. Finish the same batch before processing
a new one.

CR 111.2, 614.12, 704.5k. Card and token arrivals share the same
entry decisions and world timestamp. Keep each index in the original
batch, including past events which caused no change. Grouping events
by type would change the association.

CR 120.3, 119.9, 702.15. Read applicable global wither and combined
lifelink amounts before dealing damage, and preserve first-hit order.
The local records used during performance have no suspension points
and do not enter a game save.
