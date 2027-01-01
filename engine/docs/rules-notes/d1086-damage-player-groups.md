# D-1086 One trigger for damage dealt to a group of players

[CR 109.2, 120.4, 120.9, 510.2, 510.4, 603.2c, 603.7b, 608.2h and 615.6](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

Use the damage actually dealt in one batch. Multiple matching sources
hitting the same player still count that player only once. Two players
damaged at the same time contribute two to the count but generate one
trigger. First strike and ordinary damage occur in separate steps.
Prevented damage, damage to permanents and unrelated loss of life do
not create a player in this event.

A permanent type filter can use last known characteristics when that
permanent deals damage after it has left the battlefield. A spell of
that subtype isn't such a permanent. Stated durations apply to every
matching event during the duration, including damage from a creature
the player already controlled when the listener was created.

Forge `DamageAll` uses `TriggeredPlayersTargets$Amount` for the number
of qualifying players. There is no unique target or source. The
engine supports up to eight players, so one byte can preserve the
recipient set independently of future eliminations and save/restore.

See `forge_damage_player_groups`.
