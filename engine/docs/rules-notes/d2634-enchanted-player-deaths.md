# D-2634. A creature controlled by the enchanted player dies

See [CR 400.7e, 603.2c, 603.10a, 608.2c, 700.4, 713.8c, 731.3c](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and the [Innistrad Midnight Hunt release notes](https://magic.wizards.com/en/news/feature/innistrad-midnight-hunt-release-notes)
for Curse of Clinging Webs.

- Check the dying permanent's controller and whether it was a token
  immediately before the event. Look back at the player enchanted
  by the Aura, including when it left in the same event. Count one
  occurrence per qualifying permanent.
- Resolve the exile for cards from that death still in the graveyard,
  including any components of merged and melded permanents. Whether
  or not any card moves, create one token for the trigger controller.
- In pinned Forge revision `3d5c95bcaa592f6df72538b63d5d2d890e46dbfd`,
  `CardProperty.java` lines 239–248 test the controller for the
  `EnchantedPlayer` prefix only with the suffix `Ctrl`. The script's
  truncated suffix `Ctr` instead tests the owner. Correct only that
  field when the complete script and Oracle fingerprints match.
