# D-1548. Exile a hand source, grant a land mana until the card is cast

[CR 113.6, 400.7h, 400.7j, 601.2g–i, 602.2, 608.2b, 611.2a–c, 613.1f](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt) and [Reality Fracture release notes, Emrakul, the Exigent Doom](https://magic.wizards.com/en/news/feature/reality-fracture-release-notes).

* Pay mana and exile the source from hand during activation. The resulting exile object is public. If the land is illegal on resolution, both the grant and the permission fail. Countering the ability also leaves the cost paid.
* Give that particular land the tap ability, regardless of controller. Separately the ability's controller can cast that particular exiled card at normal timing and cost. A copy follows the same paid exile object and can have a different target.
* A completed cast of that card ends every linked grant after costs, even if that spell is subsequently countered. The new land ability can pay for this very cast. Removing the card from exile another way ends the casting permission but leaves the land ability intact. Neither follows a newly exiled object or a different copy of the same card.
* CR 113.7a, 602.2a and 608.2h. After a revealed source leaves hand, a later ability targeting that activation can still check the former source’s characteristics. No other hand card becomes public.
