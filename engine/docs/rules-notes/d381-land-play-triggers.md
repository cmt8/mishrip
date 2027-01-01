# D-381 — Land-play triggers

Comprehensive Rules, November 6, 2026.
[CR 116.2a, 305.1–2](402-305-401.5-rules-about-players.md),
[playing from other zones](d103-play-permission.md),
[CR 603.2, 603.3, 603.10](603-triggered-abilities.md), and
[Forge LandPlayed](../forge/triggers-statics-replacements-keywords.md)
§1.7.25.

- A special action that plays a land moves the land onto the
  battlefield without using the stack. The same land-play event
  occurs if an instruction allows the player to play a land while
  that instruction resolves. An instruction merely putting a
  land onto the battlefield never supplies this event.
- Test the land as the play happens. Preserve the playing player
  independently of the card's owner or later controller. Use
  the played face and actual origin for restrictions. “Another”
  excludes the source itself when that land is played.
- A triggered ability watches the completed event. It goes on the
  stack before the next priority. When an ability covers both
  casting a spell and playing a land, these are alternatives of
  one ability and never two triggers for the same action.
- When a player may put a land from a hidden hand onto the
  battlefield, declining has no effect. The selection stays private
  until movement reveals the chosen permanent. It uses no land play.

Invented games in `tests/forge_land_play_triggers.rs`.
