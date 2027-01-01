//! D-2442. CR 603.12, 608.2b–d, 701.9c, 509.1b.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    player_view, stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LAMP: &str = "Test Elm Lantern";
const BODY:&str="Name:Test Elm Lantern
ManaCost:0
Types:Artifact
A:AB$ Draw | Cost$ 1 T | NumCards$ 1 | SubAbility$ Lose | SpellDescription$ Text.
SVar:Lose:DB$ Discard | Mode$ TgtChoose | Defined$ You | RememberDiscarded$ True | NumCards$ 1 | Optional$ True | SubAbility$ Check
SVar:Check:DB$ ImmediateTrigger | ConditionDefined$ Remembered | ConditionPresent$ Creature | ConditionCompare$ EQ1 | Execute$ Slip | SubAbility$ End | TriggerDescription$ Text.
SVar:Slip:DB$ Effect | ValidTgts$ Creature.YouCtrl | StaticAbilities$ Pass | RememberObjects$ Targeted | ExileOnMoved$ Battlefield
SVar:Pass:Mode$ CantBlockBy | ValidAttacker$ Card.IsRemembered
SVar:End:DB$ Cleanup | ClearRemembered$ True
Oracle:{1}, {T}: Draw a card, then discard a card. When you discard a creature card this way, prevent blocking of a target creature you control.";
const ELF: &str = "Test Elm Guide";
const CREATURE: &str = "Name:Test Elm Guide\nManaCost:0\nTypes:Creature Elf\nPT:1/2\nOracle:";
const HIDE: &str = "Name:Test Elm Chest\nManaCost:2\nTypes:Artifact\nR:Event$ Moved | ValidCard$ Card.YouCtrl | EffectOnly$ True | ActiveZones$ Battlefield | Discard$ True | ReplaceWith$ Top | Optional$ True | Description$ Text.\nSVar:Top:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ All | Destination$ Library | NoShuffle$ True | Hidden$ True\nOracle:Text.";
const EXILE: &str = "Name:Test Elm Ash\nManaCost:1\nTypes:Enchantment\nR:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | ReplaceWith$ Ash | Description$ Text.\nSVar:Ash:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
const BOUNCE: &str = "Name:Test Elm Lift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";

fn setup() -> Scenario {
    assert_eq!(forge_test_blockers(BODY), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BODY, CREATURE, HIDE, EXILE, BOUNCE], &[]),
        2442,
    );
    sc.turn(A, Step::PrecombatMain);
    for player in [A, B] {
        sc.library(player, "Forest", 8);
    }
    sc.cards(A, Battlefield, &["Island", LAMP]);
    sc.card(A, Hand, ELF);
    sc.card(B, Battlefield, ELF);
    sc
}
fn open(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    let lamp = s.find(A, Battlefield, LAMP).unwrap();
    let text = rules_text(s.st.card_def(lamp)).join(" ");
    assert!(
        text.contains("When you discard a creature card this way")
            && text.contains("discard a card")
            && !text.contains("may discard")
            && text.contains("can't be blocked"),
        "{text}"
    );
    s.activate(LAMP).pay();
    assert!(s.st.object(lamp).tapped);
    assert_eq!(s.st.stack.len(), 1);
    s
}
fn discard(s: &mut Script, name: &str) -> ObjectId {
    assert_eq!(s.kind(), ChoiceKind::Discard);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    assert!(s.decision().validate(&Response::Pick(vec![])).is_err());
    assert!(player_view(&s.st, B).decision.is_none());
    let id = s.find(A, Hand, name).unwrap();
    s.pick("discard", |_, o| *o == OptionDesc::Card { card: id });
    id
}
fn can_block(s: &mut Script, attacker: ObjectId) -> bool {
    s.pass_all()
        .pass_all()
        .pick(
            "attack",
            |_, o| matches!(o,OptionDesc::Attack{attacker:id,..} if *id==attacker),
        )
        .pass_all();
    s.has(|_, o| matches!(o,OptionDesc::Block{attacker:id,..} if *id==attacker))
}
#[test]
fn only_a_creature_discard_creates_a_later_target_and_changes_blocking() {
    for name in [ELF, "Forest"] {
        let mut sc = setup();
        let ours = sc.card(A, Battlefield, ELF);
        let mut s = open(sc);
        s.pass_all();
        discard(&mut s, name);
        if name == ELF {
            assert_eq!(
                s.options(),
                [OptionDesc::Target {
                    target: Target::Object(ours)
                }]
            );
            s.target_object(ours);
            assert_eq!(s.st.stack.len(), 1);
            s.pass_all();
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(can_block(&mut s, ours), name != ELF);
    }
}
#[test]
fn redirected_creature_requires_public_characteristics() {
    for hidden in [true, false] {
        let mut sc = setup();
        let ours = sc.card(A, Battlefield, ELF);
        if hidden {
            sc.card(A, Battlefield, "Test Elm Chest");
        } else {
            sc.card(B, Battlefield, "Test Elm Ash");
        }
        let mut s = open(sc);
        s.pass_all();
        let id = discard(&mut s, ELF);
        if hidden {
            assert_eq!(s.kind(), ChoiceKind::DiscardOnTop);
            s.pick("hide", |_, o| *o == OptionDesc::Card { card: id });
            assert!(s.find(A, Library, ELF).is_some());
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert!(s.st.stack.is_empty());
        } else {
            assert!(s.find(A, Exile, ELF).is_some());
            s.target_object(ours);
            assert_eq!(s.st.stack.len(), 1);
        }
    }
}
#[test]
fn departed_source_still_discards_and_target_legality_is_rechecked() {
    let mut sc = setup();
    let ours = sc.card(A, Battlefield, ELF);
    sc.cards(A, Hand, &["Test Elm Lift"; 2]);
    let mut s = open(sc);
    s.cast("Test Elm Lift").target(LAMP).pass_all().pass_all();
    assert!(s.find(A, Hand, LAMP).is_some());
    discard(&mut s, ELF);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.target_object(ours)
            .cast("Test Elm Lift")
            .target_object(ours)
            .pass_all()
            .pass_all();
        assert_eq!(g.count(|e| matches!(e, Event::Fizzled { .. })), 1);
        assert!(g.st.stack.is_empty());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn an_absent_target_does_not_prevent_the_initial_activation() {
    let mut s = open(setup());
    s.pass_all();
    discard(&mut s, ELF);
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Graveyard, ELF).is_some());
    assert!(s.find(A, Hand, "Forest").is_some());
}
#[test]
fn conflicting_or_incomplete_discard_scripts_stay_blocked() {
    for bad in [
        BODY.replace("then discard a card", "then you may discard a card"),
        BODY.replace("ConditionPresent$ Creature", "ConditionPresent$ Card"),
        BODY.replace("ConditionCompare$ EQ1", "ConditionCompare$ GE1"),
        BODY.replace(
            "RememberDiscarded$ True | NumCards$ 1",
            "RememberDiscarded$ True | NumCards$ 2",
        ),
        BODY.replace(
            "NumCards$ 1 | SubAbility$ Lose",
            "NumCards$ 2 | SubAbility$ Lose",
        ),
        BODY.replace(
            "ConditionDefined$ Remembered",
            "ConditionDefined$ TriggeredCard",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
