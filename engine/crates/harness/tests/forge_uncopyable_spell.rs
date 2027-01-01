//! D-1383. See docs/rules-notes/d1383-uncopyable-spell.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Singular Reflection";
const MIRROR: &str = "Name:Test Singular Reflection\nManaCost:0\nTypes:Instant\n\
S:Mode$ CantBeCopied | ValidCard$ Card.Self | EffectZone$ Stack | Description$ Text.\n\
A:SP$ Charm | MinCharmNum$ 1 | CharmNum$ Count$Compare Y GE3.2.1 | Choices$ Magic,Animal | AdditionalDescription$ Text.\n\
SVar:Y:PlayerCountOpponents$HighestCardsInGraveyard\n\
SVar:Magic:DB$ CopySpellAbility | ValidTgts$ Card | TargetType$ Spell | MayChooseTarget$ True | SpellDescription$ Text.\n\
SVar:Animal:DB$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\n\
Oracle:Copy a spell and you may choose new targets for the copy, or copy a creature.";
const PAUSE: &str = "Name:Test Mirror Pause\nManaCost:0\nTypes:Instant\n\
A:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | MayChooseTarget$ True | SubAbility$ Back | SpellDescription$ Text.\n\
SVar:Back:DB$ ChangeZone | Defined$ Targeted | Origin$ Stack | Destination$ Hand\n\
Oracle:Copy a spell. You may choose new targets for the copy. Return the spell.";
const BEAR: &str = "Name:Test Mirror Bear\nManaCost:0\nTypes:Creature Bear\nPT:2/2\nOracle:";
const BOOST: &str = "Name:Test Mirror Light\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const ECHO: &str = "Name:Test Mirror Ward\nManaCost:2\nTypes:Enchantment\n\
T:Mode$ SpellCast | ValidCard$ Instant | ValidActivatingPlayer$ You | OptionalDecider$ You | TriggerZones$ Battlefield | Execute$ Echo | TriggerDescription$ Text.\n\
SVar:Echo:DB$ CopySpellAbility | Defined$ TriggeredSpellAbility | MayChooseTarget$ True\n\
Oracle:You may copy the spell. You may choose new targets for the copy.";
const WATCH: &str = "Name:Test Mirror Elf\nManaCost:1\nTypes:Creature Elf\nPT:2/2\n\
T:Mode$ SpellCast | ValidCard$ Instant,Sorcery | ValidActivatingPlayer$ You | IsSingleTarget$ True | TargetsValid$ Card.Self | Execute$ Echo | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Echo:DB$ CopySpellAbility | Defined$ TriggeredSpellAbility | Controller$ You | CopyForEachCanTarget$ Creature.YouCtrl\nOracle:Text.";
const COUNTER: &str = "Name:Test Mirror Stop\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const SONG: &str = "Name:Test Mirror Tune\nManaCost:0\nTypes:Sorcery\n\
A:SP$ ChangeZone | ValidTgts$ Instant.YouOwn,Sorcery.YouOwn | Origin$ Graveyard | Destination$ Exile | RememberChanged$ True | SubAbility$ Echo | SpellDescription$ Text.\n\
SVar:Echo:DB$ Play | Defined$ Remembered | ValidZone$ Exile | Controller$ You | CopyCard$ True | WithoutManaCost$ True | ValidSA$ Spell | Optional$ True | Amount$ All | SubAbility$ Depart\n\
SVar:Depart:DB$ ChangeZone | Defined$ Self | Origin$ Stack | Destination$ Exile | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nK:Overload:1 U\nOracle:Text.";
fn scene() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[MIRROR, PAUSE, BOOST, BEAR, ECHO, WATCH, COUNTER, SONG],
            &[],
        ),
        1383,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    sc.cards(
        A,
        Hand,
        &[
            NAME,
            "Test Mirror Light",
            "Test Mirror Stop",
            "Test Mirror Pause",
        ],
    );
    let id = sc.card(B, Battlefield, "Test Mirror Bear");
    (sc, id)
}
fn copies(s: &Script) -> usize {
    s.count(|e| matches!(e, Event::CopiedOnStack { .. }))
}
#[test]
fn a_legal_target_still_returns_when_the_copy_fails() {
    let (sc, id) = scene();
    let mut s = Script::new(sc.build());
    assert!(
        rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap()))
            .join(" ")
            .contains("can't be copied")
    );
    s.cast(NAME).mode(1).target_object(id).pay();
    let original = s.st.stack[0].id;
    s.cast("Test Mirror Pause")
        .target_object(original)
        .pay()
        .pass_all();
    assert_eq!(copies(&s), 0);
    assert!(s.find(A, Hand, NAME).is_some());
    assert!(s.st.stack.is_empty());
}
#[test]
fn a_single_opponent_must_meet_the_mode_threshold() {
    for (b, max) in [(2, 1), (3, 2)] {
        let (mut sc, id) = scene();
        sc.cards(A, Graveyard, &["Forest"; 3]);
        sc.cards(B, Graveyard, &vec!["Forest"; b]);
        sc.cards(C, Graveyard, &["Forest"; 2]);
        let mut s = Script::new(sc.build());
        s.cast("Test Mirror Light").pay();
        let original = s.st.stack[0].id;
        s.cast(NAME);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max });
        s.respond(Response::Pick((0..max).collect()))
            .target_object(original);
        if max == 2 {
            s.target_object(id);
        }
        s.pay().pass_all();
        assert_eq!(copies(&s), 1);
        assert_eq!(
            s.find(A, Battlefield, "Test Mirror Bear").is_some(),
            max == 2
        );
        s.pass_all().pass_all();
        assert_eq!(s.st.player(A).life, 46);
    }
}
#[test]
fn a_countered_first_target_leaves_the_other_mode_intact() {
    let (mut sc, id) = scene();
    sc.cards(C, Graveyard, &["Forest"; 3]);
    let mut s = Script::new(sc.build());
    s.cast("Test Mirror Light").pay();
    let original = s.st.stack[0].id;
    s.cast(NAME)
        .respond(Response::Pick(vec![0, 1]))
        .target_object(original)
        .target_object(id)
        .pay();
    s.cast("Test Mirror Stop")
        .target_object(original)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(copies(&s), 0);
    assert!(s.find(A, Battlefield, "Test Mirror Bear").is_some());
}
#[test]
fn optional_copy_is_skipped_only_when_prohibited() {
    let (mut sc, id) = scene();
    sc.card(A, Battlefield, "Test Mirror Ward");
    let mut s = Script::new(sc.build());
    s.cast(NAME).mode(1).target_object(id).pay();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    s.pass_all().cast("Test Mirror Light").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    s.pick("accept", |_, o| *o == OptionDesc::Accept);
    assert_eq!(copies(&s), 1);
}
#[test]
fn one_trigger_and_no_ordering_or_copy_even_after_countering() {
    for counter in [false, true] {
        let (mut sc, _) = scene();
        let id = sc.card(A, Battlefield, "Test Mirror Elf");
        sc.cards(A, Battlefield, &["Test Mirror Bear"; 2]);
        let mut s = Script::new(sc.build());
        s.cast(NAME).mode(1).target_object(id).pay();
        assert_eq!(s.st.stack.len(), 2);
        if counter {
            let spell = s.st.stack[0].id;
            s.cast("Test Mirror Stop")
                .target_object(spell)
                .pay()
                .pass_all();
        }
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(copies(&s), 0);
        assert_eq!(s.st.stack.len(), usize::from(!counter));
    }
}
#[test]
fn copy_the_card_in_exile_and_cast_it_as_an_uncopyable_spell() {
    let (mut sc, id) = scene();
    let card = sc.card(A, Graveyard, NAME);
    sc.card(A, Hand, "Test Mirror Tune");
    let mut s = Script::new(sc.build());
    s.cast("Test Mirror Tune")
        .target_object(card)
        .pay()
        .pass_all();
    s.pick(
        "card copy",
        |g, o| matches!(o,OptionDesc::Card{card} if g.st.object(*card).spell_copy),
    )
    .mode(1)
    .target_object(id)
    .pay();
    assert_eq!(s.count(|e| matches!(e, Event::CopiedInExile { .. })), 1);
    let original = s.st.stack[0].id;
    s.cast("Test Mirror Pause")
        .target_object(original)
        .pay()
        .pass_all();
    assert_eq!(copies(&s), 0);
    assert!(s.st.stack.is_empty());
}
#[test]
fn only_the_stack_and_this_spell_are_accepted() {
    for changed in [
        MIRROR.replace("Card.Self", "Card"),
        MIRROR.replace("EffectZone$ Stack", "EffectZone$ Battlefield"),
        MIRROR.replace("EffectZone$ Stack", "EffectZone$ Stack | ValidPlayer$ You"),
    ] {
        assert!(!forge_test_blockers(&changed).is_empty(), "{changed}");
    }
}
