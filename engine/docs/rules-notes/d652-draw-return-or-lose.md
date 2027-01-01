# D-652. Return a creature in place of a draw

See [D-650](d650-draw-instead.md), [the Commander release notes](https://media.wizards.com/2022/downloads/40K_Release_Notes/EN_40K%20Commander%20Release%20Notes_20220830.pdf#page=23)
and [CR 104.3e, 121.2, 121.6, 608.2c–d, 609.3 and 614.6](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

Check for an empty library before each draw, including within a
multi-card instruction. The replacement is mandatory. Choose a
creature card from the affected player's graveyard without targeting
and try to put it onto the battlefield. Success depends on the actual
arrival. A player unable to return a creature loses as a direct
instruction, subject to effects that prohibit losing. Neither the
return nor the loss counts as drawing from an empty library.
