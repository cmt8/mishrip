//! D-1111. Threshold animation applies simultaneously with entry.
use card_model::{CardType, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Market Dawn";
const SPELL:&str="Name:Test Market Dawn
ManaCost:X
Types:Sorcery
A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Artifact.cmcLEX+YouOwn,Enchantment.cmcLEX+YouOwn+nonAura | TargetMin$ 0 | TargetMax$ X | StaticEffect$ Wake | StaticEffectCheckSVar$ X | StaticEffectSVarCompare$ GE3 | SpellDescription$ Text.
SVar:Wake:Mode$ Continuous | Affected$ Card.IsRemembered | AddType$ Creature | SetPower$ 3 | SetToughness$ 5
SVar:X:Count$xPaid
Oracle:Text.";
const LAMP: &str = "Name:Test Dawn Lamp\nManaCost:2\nTypes:Artifact\nOracle:";
const BELL: &str = "Name:Test Dawn Bell\nManaCost:2\nTypes:Enchantment\nOracle:";
const BIRD: &str = "Name:Test Dawn Bird\nManaCost:3\nTypes:Artifact Creature Bird\nPT:6/1\nOracle:";
const AURA: &str =
    "Name:Test Night Ribbon\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Text.";
const MIRROR: &str = "Name:Test New Mirror\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const WATCH: &str = "Name:Test Dawn Watch\nManaCost:2\nTypes:Artifact\n\
 R:Event$ Moved | ValidCard$ Creature | Destination$ Battlefield | ReplaceWith$ Slow | ReplacementResult$ Updated | ActiveZones$ Battlefield | Description$ Text.\n\
 SVar:Slow:DB$ Tap | ETB$ True | Defined$ ReplacedCard\n\
 T:Mode$ ChangesZoneAll | ValidCards$ Creature.YouCtrl | Destination$ Battlefield | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
 SVar:Gain:DB$ GainLife | LifeAmount$ 2\nOracle:Whenever one or more creatures you control enter, you gain 2 life.";
const EXILE: &str = "Name:Test Early Night\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> (Script, ObjectId, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[SPELL, LAMP, BELL, BIRD, AURA, MIRROR, WATCH, EXILE], &[]),
        1111,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.cards(A, Battlefield, &["Island"; 4]);
    sc.card(A, Battlefield, "Test Dawn Watch");
    sc.cards(A, Hand, &[NAME, "Test New Mirror", "Test Early Night"]);
    sc.card(B, Graveyard, "Test Dawn Lamp");
    sc.cards(A, Graveyard, &["Test Night Ribbon", "Forest"]);
    let lamp = sc.card(A, Graveyard, "Test Dawn Lamp");
    let bell = sc.card(A, Graveyard, "Test Dawn Bell");
    let bird = sc.card(A, Graveyard, "Test Dawn Bird");
    (Script::new(sc.build()), lamp, bell, bird)
}
fn target(id: ObjectId) -> OptionDesc {
    OptionDesc::Target {
        target: Target::Object(id),
    }
}
#[test]
fn limits_each_card_separately_and_below_threshold_returns_without_animation() {
    let (mut s, lamp, bell, _) = scene();
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("up to X target")
            && text.contains("non-Aura")
            && text.contains("each with mana value X or less")
            && text.contains("If X is 3 or more")
            && text.contains("3/5 creatures"),
        "{text}"
    );
    s.cast(NAME).x(2);
    assert_eq!(s.options(), [target(lamp), target(bell)]);
    s.target_object(bell);
    assert_eq!(s.options(), [target(lamp)]);
    s.target_object(lamp).pay().pass_all();
    for name in ["Test Dawn Bell", "Test Dawn Lamp"] {
        let id = s.find(A, Battlefield, name).unwrap();
        assert!(!s.st.object(id).tapped);
        assert!(!chars(&s.st, id).is(CardType::Creature));
    }
    assert!(s.st.stack.is_empty());
}
#[test]
fn all_enter_as_creatures_together_but_animation_is_not_copiable() {
    let (mut s, lamp, bell, bird) = scene();
    s.cast(NAME)
        .x(3)
        .target_object(lamp)
        .target_object(bell)
        .target_object(bird)
        .pay();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert_eq!(g.st.player(A).life, 22);
        for (name, kind) in [
            ("Test Dawn Lamp", CardType::Artifact),
            ("Test Dawn Bell", CardType::Enchantment),
            ("Test Dawn Bird", CardType::Artifact),
        ] {
            let id = g.find(A, Battlefield, name).unwrap();
            assert!(g.st.object(id).tapped);
            let c = chars(&g.st, id);
            assert!(c.is(kind) && c.is(CardType::Creature));
            assert_eq!((c.power, c.toughness), (Some(3), Some(5)));
        }
        let id = g.find(A, Battlefield, "Test Dawn Lamp").unwrap();
        g.cast("Test New Mirror").target_object(id).pay().pass_all();
        let copy =
            g.st.zones
                .battlefield
                .iter()
                .copied()
                .find(|&id| g.st.object(id).is_token)
                .unwrap();
        assert!(!chars(&g.st, copy).is(CardType::Creature));
        assert!(!g.st.object(copy).tapped);
        assert!(g.st.stack.is_empty());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn losing_targets_does_not_reduce_x_and_losing_every_target_fizzles() {
    for partial in [false, true] {
        let (mut s, lamp, bell, _) = scene();
        s.cast(NAME).x(3).target_object(lamp);
        if partial {
            s.target_object(bell);
        }
        s.respond(Response::Pick(vec![]))
            .pay()
            .cast("Test Early Night")
            .target_object(lamp)
            .pay()
            .pass_all()
            .pass_all();
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(!partial)
        );
        assert!(s.find(A, Exile, "Test Dawn Lamp").is_some());
        if partial {
            let id = s.find(A, Battlefield, "Test Dawn Bell").unwrap();
            assert_eq!(chars(&s.st, id).power, Some(3));
        }
    }
}
#[test]
fn no_targets_is_legal_even_for_positive_x() {
    for x in [0, 1, 3] {
        let (mut s, ..) = scene();
        s.cast(NAME).x(x);
        if s.kind() == (ChoiceKind::ChooseTargets { slot: 0 }) {
            s.respond(Response::Pick(vec![]));
        }
        s.pay().pass_all();
        assert!(s.st.stack.is_empty());
        assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 0);
    }
}
#[test]
fn reject_nonuniform_cost_limits_and_unproven_animation() {
    for bad in [
        SPELL.replace("cmcLEX+YouOwn+nonAura", "cmcLE4+YouOwn+nonAura"),
        SPELL.replace("GE3", "LE3"),
        SPELL.replace("Affected$ Card.IsRemembered", "Affected$ Card"),
        SPELL.replace("SetPower$ 3", "SetPower$ X"),
        SPELL.replace(
            "AddType$ Creature",
            "AddType$ Creature | AddKeyword$ Flying",
        ),
        SPELL.replace("Count$xPaid", "Count$CardPower"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
