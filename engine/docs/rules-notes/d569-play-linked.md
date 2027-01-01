# D-569 — Play cards exiled by the same permanent

See [exile](d360-linked-exile.md), [linked abilities](d567-exiled-abilities.md),
[player permissions](402-305-401.5-rules-about-players.md), and
[CR 305.1–3, 400.7, 406.3, 601.3, 607.2a, 611.3](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

* A printed instruction to exile cards and a printed ability
  referring to cards exiled with that permanent form a link.
  Keep each card while it remains in exile. Another permanent,
  including the same card after a zone change, has different links.
  The cards are face up unless an effect says otherwise.
* The controller of the permanent can use a play permission during
  the specified turns and while any other required conditions hold.
  Losing and regaining life are separate events. Regaining life
  does not reverse the loss.
* Playing a card this way follows normal timing and cost rules.
  Playing a land still uses a land play. Casting a spell moves it
  out of exile and is subject to casting prohibitions.

Forge CardProperty checks ExiledWithSource against both the recorded
cards and the host's game timestamp. StaticAbility.checkConditions
checks turn and amount independently.
