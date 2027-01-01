//! D-466. Conditional immediate cast, docs/rules-notes/d466-first-spell.md.
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const KEY: &str = "Name:Test Ivory Key\nManaCost:1\nTypes:Artifact\n\
    S:Mode$ Continuous | Affected$ Land.YouOwn | MayPlay$ True | AffectedZone$ Graveyard | Description$ Text.\n\
    A:AB$ Play | Cost$ T | ValidSA$ Spell | SorcerySpeed$ True | ConditionCheckSVar$ X | ConditionSVarCompare$ EQ0 | TgtZone$ Graveyard | ValidTgts$ Permanent.nonLand+YouOwn | RememberPlayed$ True | Optional$ True | SubAbility$ End | SpellDescription$ Text.\n\
    SVar:End:DB$ Effect | ConditionDefined$ Remembered | ConditionPresent$ Card | StaticAbilities$ Stop | SubAbility$ Clear\n\
    SVar:Stop:Mode$ CantBeCast | ValidCard$ Card | Caster$ You | Description$ Text.\n\
    SVar:Clear:DB$ Cleanup | ClearRemembered$ True\n\
    SVar:X:Count$ThisTurnCast_Card.YouCtrl\nOracle:You may play lands from your graveyard.\\n{T}: Choose target nonland permanent card in your graveyard. If you haven't cast a spell this turn, you may cast that card. If you do, you can't cast additional spells this turn. Activate only as a sorcery.";
const ELF: &str = "Name:Test Elm Dancer\nManaCost:G\nTypes:Creature Elf\nPT:1/1\nOracle:";
const GIFT: &str = "Name:Test Elm Light\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Elm Frost\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Counter target spell.";
const BREAK: &str = "Name:Test Elm Crack\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Destroy target artifact.";
const PURGE: &str = "Name:Test Elm Purge\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Exile target card from a graveyard.";
const LIGHT: &str = "Test Elm Light";
const ENGINE: &str = "Test Ivory Key";
const SPELL: &str = "Test Elm Dancer";
fn scene(mana: bool) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[KEY, ELF, GIFT, STOP, BREAK, PURGE], &[]),
        466,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc.card(A, Battlefield, ENGINE);
    if mana {
        sc.card(A, Battlefield, "Forest");
    }
    sc.cards(A, Hand, &[LIGHT, LIGHT]);
    sc.cards(
        B,
        Hand,
        &[LIGHT, "Test Elm Frost", "Test Elm Crack", "Test Elm Purge"],
    );
    sc.cards(A, Graveyard, &[LIGHT, "Forest"]);
    sc.card(B, Graveyard, SPELL);
    let elf = sc.card(A, Graveyard, SPELL);
    (Script::new(sc.build()), elf)
}
fn offer(s: &mut Script, id: ObjectId) {
    s.activate(ENGINE);
    assert_eq!(
        s.options(),
        &[OptionDesc::Target {
            target: Target::Object(id)
        }]
    );
    s.target_object(id).pay();
}
fn cast(s: &mut Script) {
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: false, .. }));
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.respond(Response::Pick(vec![0])).pay();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.name(s.st.stack[0].id), SPELL);
}
#[test]
fn casting_locks_the_controller_only_and_a_counter_does_not_release_the_lock() {
    let (mut s, id) = scene(true);
    offer(&mut s, id);
    s.pass_all();
    cast(&mut s);
    assert!(!s.can_cast(LIGHT));
    let on_stack = s.st.stack[0].id;
    s.pass();
    assert!(s.can_cast(LIGHT));
    s.cast("Test Elm Frost")
        .target_object(on_stack)
        .pay()
        .pass_all();
    assert!(s.find(A, Graveyard, SPELL).is_some());
    assert!(!s.can_cast(LIGHT));
    let land = s.find(A, Graveyard, "Forest").unwrap();
    s.pick("land play is still legal", |_, o| {
        *o == OptionDesc::PlayLand { card: land }
    });
    assert!(!s.can_cast(LIGHT));
    let turn = s.st.turn.turn_number;
    for _ in 0..150 {
        if s.st.turn.turn_number > turn && s.who() == A && s.kind() == ChoiceKind::Priority {
            assert!(s.can_cast(LIGHT));
            return;
        }
        let r = match &s.decision().prim {
            Primitive::PickN { min, .. } => Response::Pick((0..*min).collect()),
            Primitive::Order => Response::Order((0..s.options().len()).collect()),
            other => panic!("{other:?}"),
        };
        s.respond(r);
    }
    panic!("never saw the next turn")
}
#[test]
fn decline_or_no_payment_leaves_future_spells_legal() {
    for mana in [false, true] {
        let (mut s, id) = scene(mana);
        offer(&mut s, id);
        s.pass_all();
        if mana {
            assert!(matches!(s.kind(), ChoiceKind::PlayNow { .. }));
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.can_cast(LIGHT));
        assert_eq!(s.find(A, Graveyard, SPELL), Some(id));
    }
}
#[test]
fn an_earlier_or_intervening_cast_changes_resolution_but_allows_activation() {
    for earlier in [false, true] {
        let (mut s, id) = scene(true);
        if earlier {
            s.cast(LIGHT).pass_all();
        }
        offer(&mut s, id);
        if !earlier {
            s.cast(LIGHT).pass_all();
        }
        s.pass_all();
        assert!(s.st.stack.is_empty());
        assert!(s.can_cast(LIGHT));
        assert_eq!(s.find(A, Graveyard, SPELL), Some(id));
    }
}
#[test]
fn losing_the_source_or_the_target_has_different_results() {
    let (mut s, id) = scene(true);
    let key = s.find(A, Battlefield, ENGINE).unwrap();
    offer(&mut s, id);
    s.pass()
        .cast("Test Elm Crack")
        .target_object(key)
        .pay()
        .pass_all()
        .pass_all();
    cast(&mut s);
    assert!(!s.can_cast(LIGHT));
    let (mut s, id) = scene(true);
    offer(&mut s, id);
    s.pass()
        .cast("Test Elm Purge")
        .target_object(id)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Exile, SPELL).is_some());
    assert!(s.can_cast(LIGHT));
}
#[test]
fn modified_cast_costs_players_and_durations_do_not_pass() {
    for (before, after) in [
        ("Caster$ You", "Caster$ Opponent"),
        ("EQ0", "EQ1"),
        ("DB$ Effect", "DB$ Effect | Duration$ Permanent"),
        ("Optional$ True", "Optional$ False"),
        ("AB$ Play", "AB$ Play | WithoutManaCost$ True"),
        ("Card.YouCtrl", "Card.OppCtrl"),
        ("ValidCard$ Card", "ValidCard$ Artifact"),
        ("ConditionPresent$ Card", "ConditionPresent$ Land"),
    ] {
        let script = KEY.replace(before, after);
        assert!(!forge_test_blockers(&script).is_empty(), "{script}");
    }
}
