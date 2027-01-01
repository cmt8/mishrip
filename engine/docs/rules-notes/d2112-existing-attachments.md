# D-2112 — Protection that preserves existing attachments

CR 702.16c–d, 702.16m–p, 704.5m–n. A protection ability with the
specified exception lets the granting Aura and qualifying Auras and
Equipment remain attached. Capture these objects when the grant
begins, using the Aura controller's perspective. The [Commander
Legends release notes](https://magic.wizards.com/en/news/feature/commander-legends-release-notes-2020-11-06)
for Benevolent Blessing specifically include Auras that attach at the
same time. Finish simultaneous attachment before taking the snapshot.

I read “when the protection effect starts to apply” in CR 702.16p as
fixing membership at that moment. A later control change does not
reselect the objects. Unattaching ends that object's exception. A new
attachment or reattachment must be independently legal. A separately
granted instance of the same protection still applies, so intersect
exceptions across grants rather than combining them.

Other parts of protection are unaffected, including targeting,
damage prevention and blocking. Other attachment conditions such as
enchant restrictions still apply.

D-007. A default-empty map records each granting permanent's exempt
objects. Omitting it from ordinary saves adds a skipped-field tag to
state hashes. Recording the exception itself emits no event. The
catalog check for this mechanic is cached and not serialized.
