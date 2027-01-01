# D-1072 Ignore defender only against a player who attacked you last turn

See [CR 508.1, 508.4 and 608.2i](d275-attack-history.md),
[CR 609.4 and 702.3](d272-attack-defender.md)
and [Forge static abilities](../forge/triggers-statics-replacements-keywords.md).

At the turn boundary, record all players attacked directly
during the outgoing player's turn. Use declarations across all
combats. Exclude attacks against battles and planeswalkers and
creatures put onto the battlefield attacking. A completed extra
turn replaces the same player's previous record, even when that
player never attacked. Skipped turns do not replace the record.

The permission applies when proposing an attack against a player
who attacked the creature's controller in that player's most
recent turn. Retain defender itself. Filter attack destinations
before maximizing requirements. An independent permission may
ignore defender for other destinations, while separate attack
prohibitions continue to apply.
