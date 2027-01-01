# D-1329. First casts of several kinds

CR 601.2i, 603.2, 603.4. The ability checks a fact about a
particular cast. Use the caster's history up to that event, even
for casts before the observer entered, even when the original was
countered. Keep the instant, sorcery and creature subtype tests
separate. One cast can satisfy two of them but produces one trigger.
A later cast does not change which spell was first.

CR 400.7, 707.10. Exclude the cast that became this source from
the subtype test. Another spell with the same name counts normally.
Store the original stack object in the existing cast record for this
purpose. A copy placed directly on the stack has no cast record.
An older mid-turn save lacks this identifier and cannot recover
this exclusion retroactively.

CR 121.3, 608.2b, 608.2h. The opponent must be a legal target when
the trigger resolves. Choosing the optional draw requires permission
to draw. The original spell need not still be on the stack to make
the copy. See the [Bloomburrow release notes for Alania](https://magic.wizards.com/en/news/feature/bloomburrow-release-notes).
