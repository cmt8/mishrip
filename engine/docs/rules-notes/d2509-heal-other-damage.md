# D-2509 — Heal prior damage while taking new damage

The [Marvel Super Heroes release notes](https://magic.wizards.com/en/news/feature/marvel-super-heroes-release-notes)
identify Wolverine's last ability as a replacement effect. Under CR 120.4,
614.1, 614.5, 616.1 and the heal action (CR 701.69), apply it during
replacement processing. Remove the damage already marked on the recipient
and leave the incoming damage event, including its dealer and combat status,
in the batch. Multiple dealers hitting simultaneously still add up.

This does not prevent damage, remove counters, clear deathtouch history
or undo a damage trigger. An event already prevented in full cannot carry
this replacement. A later separate event can remove the first event's marks.
State-based actions check lethal damage after the batch (CR 704.5).
