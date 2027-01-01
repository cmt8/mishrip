# D-671. Making decisions for another player

[CR 500.7, 608.2, 724, 800.4a–b](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [Innistrad Remastered release notes](https://magic.wizards.com/en/news/feature/innistrad-remastered-release-notes).

A resolved instruction waits for the specified player's next turn that
actually begins. A skipped extra turn does not consume it. When several
instructions name the same player, the last controls that turn. Each
independent grant of a follow-up turn still applies. Insert those turns
after the controlled turn, ahead of previously scheduled turns, leaving
room for later grants. Control expires when the next turn begins,
including another turn of the very same player. A player can control
themselves. A player who has left cannot control another player.

The active player, priority order, ownership, resources, abilities and
controllers of objects stay the same. At the suspend boundary, route
decisions for the affected player to the controlling seat. Restore the
original actor before handing the answer to the rules frame. A specific
search takeover applies for the search. Concession remains personal.

The controlled player still sees their own information. Their controller
also sees what they see in the game, including their hand, private looks
and face-down cards. Spectators and uninvolved seats receive only their
normal views. The same boundaries apply when restoring a save and when
redacting a batch spanning the start or end of control.
