//! D-493. CR 114, 701.21, 701.27i. Invented Forge cards.
use engine_core::events::Event;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, GameConfig, GameState, ObjectId, OptionDesc, PlayerId, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);

const BELL: &str = "Name:Test Bell Tower\nManaCost:3\nTypes:Artifact\n\
    A:AB$ SetState | Cost$ 0 | Defined$ Self | Mode$ Transform | SpellDescription$ Text.\n\
    T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature.Other | TriggerZones$ Battlefield | Execute$ Toll | TriggerDescription$ Text.\n\
    SVar:Toll:DB$ LoseLife | ValidTgts$ Opponent | LifeAmount$ 2 | SubAbility$ Ring\n\
    SVar:Ring:DB$ SetState | Defined$ Self | Mode$ Transform | ConditionCheckSVar$ X | ConditionSVarCompare$ EQ4\n\
    SVar:X:Count$ResolvedThisTurn\nAlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\n\
    Name:Test Midnight Owl\nManaCost:no cost\nTypes:Creature Bird\nPT:4/6\n\
    R:Event$ Transform | ValidCard$ Card.Self | ReplaceWith$ Reward | Description$ Text.\n\
    SVar:Reward:DB$ Effect | Name$ Emblem — Test Owl | Duration$ Permanent | Triggers$ Listen\n\
    SVar:Listen:Mode$ ChangesZone | ValidCard$ Creature | Origin$ Battlefield | Destination$ Graveyard | Execute$ Heal | TriggerZones$ Command | TriggerDescription$ Text.\n\
    SVar:Heal:DB$ GainLife | Defined$ You | LifeAmount$ 3\n\
    T:Mode$ Attacks | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Study | TriggerDescription$ Text.\n\
    SVar:Study:AB$ Draw | Cost$ Sac<X/Creature.Other/another creature> | NumCards$ X\n\
    SVar:X:Count$xPaid\nOracle:Text.";

const MOTH: &str = "Name:Test Moth\nManaCost:1\nTypes:Creature Insect\nPT:1/1\nOracle:";
const BREAK: &str = "Name:Test Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const HUSH: &str = "Name:Test Quiet\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Permanent | RemoveAllAbilities$ True | SpellDescription$ Text.\nOracle:Text.";

const GATE:&str="Name:Test Distant Glow
ManaCost:1
Types:Enchantment
R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Battlefield | Destination$ Graveyard | ValidLKI$ Creature | ReplaceWith$ Exile | Description$ Text.
SVar:Exile:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard
Oracle:Text.";

fn scenario() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BELL, MOTH, BREAK, HUSH, GATE], &[]),
        41,
    );
    for p in [A, B] {
        sc.library(p, "Island", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    let bell = sc.card(A, Zone::Battlefield, "Test Bell Tower");
    (sc, bell)
}

fn emblems(s: &Script) -> usize {
    s.count(|e| matches!(e, Event::EmblemCreated { .. }))
}

#[test]
fn fourth_resolution_turns_it_over_and_only_later_deaths_trigger_the_emblem() {
    let (mut sc, bell) = scenario();
    sc.cards(A, Zone::Hand, &["Test Break"; 5]);
    let moths = sc.cards(B, Zone::Battlefield, &["Test Moth"; 4]);
    let mut s = Script::new(sc.build());
    for (i, moth) in moths.into_iter().enumerate() {
        s.cast("Test Break")
            .target_object(moth)
            .pass_all()
            .target_player(B)
            .pass_all();
        assert_eq!(s.st.object(bell).face, u8::from(i == 3));
        assert_eq!(emblems(&s), usize::from(i == 3));
        assert!(s.st.stack.is_empty());
    }
    assert_eq!(s.st.player(B).life, 32);
    assert_eq!(s.st.player(A).life, 40);
    let turn = s
        .events
        .iter()
        .position(|e| matches!(e,Event::Transformed{object,..}if *object==bell))
        .unwrap();
    assert!(matches!(
        s.events[turn - 1],
        Event::EmblemCreated { player: A, .. }
    ));
    s.cast("Test Break")
        .target_object(bell)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).life, 43);
    assert_eq!(emblems(&s), 1);
}

#[test]
fn removed_abilities_do_not_apply_during_transformation() {
    let (mut sc, bell) = scenario();
    sc.card(A, Zone::Hand, "Test Quiet");
    let mut s = Script::new(sc.build());
    s.activate("Test Bell Tower")
        .cast("Test Quiet")
        .target_object(bell)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.object(bell).face, 1);
    assert_eq!(emblems(&s), 0);
}

#[test]
fn the_controller_gets_the_emblem_even_if_the_card_belongs_to_an_opponent() {
    let (mut sc, bell) = scenario();
    sc.st.objects.get_mut(&bell).unwrap().owner = B;
    let mut s = Script::new(sc.build());
    s.activate("Test Bell Tower").pass_all();
    assert_eq!(s.st.object(bell).face, 1);
    assert_eq!(
        s.count(|e| matches!(e, Event::EmblemCreated { player: A, .. })),
        1
    );
}

#[test]
fn merely_starting_with_the_other_face_up_creates_nothing() {
    let (mut sc, bell) = scenario();
    sc.st.objects.get_mut(&bell).unwrap().face = 1;
    let s = Script::new(sc.build());
    assert_eq!(s.st.object(bell).face, 1);
    assert!(s.st.zones.command.is_empty());
    assert_eq!(emblems(&s), 0);
}

fn attacking(replace: bool) -> Script {
    let (mut sc, bell) = scenario();
    if replace {
        sc.card(B, Zone::Battlefield, "Test Distant Glow");
    }
    let moths = sc.cards(A, Zone::Battlefield, &["Test Moth"; 2]);
    for m in &moths {
        sc.tapped(*m);
    }
    sc.card(B, Zone::Battlefield, "Test Moth");
    let mut s = Script::new(sc.build());
    s.activate("Test Bell Tower").pass_all();
    for _ in 0..12 {
        if s.kind() == ChoiceKind::DeclareAttackers {
            break;
        }
        s.pass();
    }
    s.pick(
        "attack",
        |_, o| matches!(o,OptionDesc::Attack{attacker,..}if *attacker==bell),
    )
    .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    assert_eq!(s.options().len(), 2);
    assert!(
        s.options()
            .iter()
            .all(|o| matches!(o,OptionDesc::Card{card} if moths.contains(card)))
    );
    s
}

#[test]
fn can_decline_or_sacrifice_multiple_other_creatures_at_resolution() {
    for n in 0..=2 {
        let mut s = attacking(false);
        let mut loaded: GameState =
            serde_json::from_str(&serde_json::to_string(&s.st).unwrap()).unwrap();
        loaded.catalog = s.st.catalog.clone();
        s.st = loaded;
        s.respond(Response::Pick((0..n).collect()))
            .keep_graveyard_order();
        assert_eq!(s.st.zones.hands[0].len(), n);
        assert_eq!(s.st.zones.graveyards[0].len(), n);
    }
}

#[test]
fn replacement_changes_the_destination_but_still_counts_two_sacrifices() {
    let mut s = attacking(true);
    s.respond(Response::Pick(vec![0, 1]));
    assert!(s.st.zones.graveyards[0].is_empty());
    assert_eq!(s.st.zones.exile.len(), 2);
    assert_eq!(s.st.zones.hands[0].len(), 2);
    assert!(s.st.stack.is_empty());
}

#[test]
fn transform_and_variable_sacrifice_text_and_scope() {
    let (sc, bell) = scenario();
    let def = sc
        .st
        .catalog
        .get(sc.st.catalog.face(sc.st.object(bell).card, 1));
    let text = card_model::describe::rules_text(def).join(" / ");
    assert!(
        text.contains("you get an emblem with") && text.contains("draw that many cards"),
        "{text}"
    );
    for (from, to) in [
        ("Card.Self | ReplaceWith", "Card.Other | ReplaceWith"),
        ("Duration$ Permanent", "Duration$ UntilEndOfTurn"),
        ("Triggers$ Listen", "Triggers$ Listen | SubAbility$ Heal"),
        ("Creature.Other/another", "Creature/another"),
        ("NumCards$ X", "NumCards$ X | Defined$ Opponent"),
        ("Count$xPaid", "Count$ResolvedThisTurn"),
        ("Cost$ Sac<X", "Cost$ 1 Sac<X"),
    ] {
        assert!(
            !forge_test_blockers(&BELL.replace(from, to)).is_empty(),
            "{from} -> {to}"
        );
    }
}
