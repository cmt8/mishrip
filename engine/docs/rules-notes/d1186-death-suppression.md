# D-1186 Creatures dying do not cause abilities to trigger

See [entry suppression](d585-entry-suppression.md), [CR 603.2, 603.6c, 603.7, 603.10a and 700.4](603-triggered-abilities.md) and the [Throne of Eldraine release notes, Hushbringer](https://magic.wizards.com/en/news/feature/throne-eldraine-release-notes-2019-09-20).

- A creature moving from the battlefield to a graveyard cannot cause a dies trigger, a leaves trigger or a grouped zone-change trigger while the prohibition applies. Check its battlefield characteristics immediately before it leaves, including granted types. For these look-back triggers a restriction leaving in the same event still applies.
- An ability checking a graveyard arrival from anywhere uses the game after the event. A surviving prohibition stops a creature death from causing this trigger. It does not stop a card’s ability that triggers solely on its own arrival from anywhere. When several cards arrive together, another eligible arrival may still cause a grouped trigger.
- Sacrificing and dying are distinct events. Watchers of the actual sacrifice continue to trigger, even when the permanent died. A replacement moving it to exile instead also permits a leaves trigger. The prohibition neither replaces nor undoes the move.
- A card leaving a graveyard by entering as a creature cannot cause a leaves-graveyard ability to trigger if creature entries are prohibited from causing triggers.
- Filter causes before consuming a trigger limit or creating additional triggers. A delayed ability watching a single departing object cannot fire for that object again. A surviving member of a remembered group may still leave later.
