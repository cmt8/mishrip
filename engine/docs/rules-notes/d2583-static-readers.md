# D-2583. Static ability readers

Try the full-record forms first. For the rest, dispatch on the static
mode in a single ordered match. The record reader tracks the parameters
consumed by guards and handlers. Finish the same reader when a handler
returns. This catches unread and repeated parameters, including on
an ability that converts mana for its own activation and on a static
ability active from the graveyard. Either form could previously return
a rule before checking the rest of the record. On an already rejected
record, diagnostics can include further unconsumed parameters.

The generic continuous form first binds its subjects. AffectedZone
specifies the recipients' zones. EffectZone specifies where the source
functions (CR 113.6b). Read characteristic changes and losses before
adding grants, then apply conditions and validate which changes can
reach the affected zones. One record can contribute several rules.
Keep their original order and scope, including any attachment checks.

The split leaves the rules model, replay schema and the order of
printed abilities unchanged. Regression tests pair working fixtures
with additional restrictions and duplicate fields.
