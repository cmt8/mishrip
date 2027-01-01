//! D-2437. CR 113.6m, 120.7, 400.7, 603.2c, 603.4, 701.20.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Coast Map";
const MAP: &str = "Name:Test Coast Map\nManaCost:0\nTypes:Artifact\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Find | TriggerDescription$ Text.\n\
SVar:Find:DB$ Dig | DigNum$ 4 | ChangeNum$ 1 | ChangeValid$ Elf,Pirate,Vehicle | DestinationZone$ Hand | RestRandomOrder$ True\n\
T:Mode$ DamageDone | ValidSource$ Vehicle.YouCtrl | ValidTarget$ Player | CombatDamage$ True | OptionalDecider$ You | TriggerZones$ Graveyard | Execute$ Rescue | TriggerDescription$ Text.\n\
SVar:Rescue:DB$ ChangeZone | Origin$ Graveyard | Destination$ Hand\n\
Oracle:When this artifact enters, reveal the top four cards of your library. Put an Elf, Pirate, or Vehicle card from among them into your hand and the rest on the bottom of your library in a random order.\\nWhenever a Vehicle you control deals combat damage to a player, you may return this card from your graveyard to your hand.";
const CHART: &str = "Name:Test Coast Map\nManaCost:1\nTypes:Artifact\n\
T:Mode$ DamageDoneOnce | ValidSource$ Creature.YouCtrl | ValidTarget$ Player | CombatDamage$ True | TriggerZones$ Graveyard | Execute$ Rescue | TriggerDescription$ Text.\n\
SVar:Rescue:AB$ ChangeZone | Cost$ WB | Defined$ Self | Origin$ Graveyard | Destination$ Hand\n\
Oracle:Whenever one or more creatures you control deal combat damage to a player, you may pay {W/B}. If you do, return this card from your graveyard to your hand.";
const BOAT: &str =
    "Name:Test Coast Boat\nManaCost:1\nTypes:Artifact Creature Vehicle\nPT:1/1\nOracle:";
const ELF: &str = "Name:Test Coast Scout\nManaCost:1\nTypes:Creature Elf Pirate\nPT:1/1\nOracle:";
const CUT: &str = "Name:Test Coast Cut\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const FOG: &str = "Name:Test Coast Fog\nManaCost:0\nTypes:Instant\nA:SP$ Fog | SpellDescription$ Text.\nOracle:Text.";
fn checked_chart() -> String {
    CHART.replace("TriggerZones$ Graveyard","TriggerZones$ Graveyard | IsPresent$ Card.StrictlySelf | PresentZone$ Graveyard | PresentPlayer$ You")
        .replace("a player, you may","a player, if this card is in your graveyard, you may")
}
fn blockers(watch: &str) -> Vec<String> {
    let cards = [watch, ELF, BOAT]
        .into_iter()
        .enumerate()
        .map(|(i, card)| (i.to_string(), card.to_string()))
        .collect::<Vec<_>>();
    card_db::forge::Library::build(&cards, &[], None)
        .blocked
        .into_values()
        .flatten()
        .collect()
}
fn scene(watch: &str) -> Scenario {
    assert_eq!(blockers(watch), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[watch, ELF, BOAT, CUT, FOG], &[]),
        2437,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Island", 8);
    }
    sc
}
fn attack(watch: &str, defenders: &[PlayerId], fog: bool) -> (Script, ObjectId) {
    let mut sc = scene(watch);
    let grave = sc.card(A, Graveyard, NAME);
    sc.card(B, Graveyard, NAME);
    sc.card(A, Battlefield, NAME);
    sc.cards(A, Hand, &["Test Coast Fog", "Test Coast Cut"]);
    sc.card(A, Battlefield, "Plains");
    let attackers = defenders
        .iter()
        .enumerate()
        .map(|(i, _)| {
            sc.card(
                A,
                Battlefield,
                if i == 2 {
                    "Test Coast Scout"
                } else {
                    "Test Coast Boat"
                },
            )
        })
        .collect::<Vec<_>>();
    let mut s = Script::new(sc.build());
    if fog {
        s.cast("Test Coast Fog").pass_all();
    }
    s.pass_all();
    for (attacker, &defender) in attackers.into_iter().zip(defenders) {
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack { attacker, defender }
        });
    }
    s.pass_all();
    while s.kind() == ChoiceKind::DeclareBlockers {
        s.respond(Response::Pick(vec![]));
    }
    s.pass_all();
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order((0..s.options().len()).collect()));
    }
    (s, grave)
}
#[test]
fn two_vehicles_return_one_original_graveyard_card() {
    let (mut s, grave) = attack(MAP, &[B, B, B], false);
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(
        s.count(|e| matches!(e,Event::Triggered{source,..} if *source==grave)),
        2
    );
    let text = rules_text(s.st.card_def(grave)).join(" ");
    assert!(
        text.contains("combat damage to a player") && text.contains("reveal the top four"),
        "{text}"
    );
    for yes in [false, true] {
        s.pass_all();
        assert_eq!((s.kind(), s.who()), (ChoiceKind::MayAbility, A));
        s.pick("may", |_, o| {
            *o == if yes {
                OptionDesc::Accept
            } else {
                OptionDesc::Decline
            }
        });
        assert_eq!(s.find(A, Hand, NAME).is_some(), yes);
    }
    assert!(s.find(B, Graveyard, NAME).is_some());
    assert!(s.find(A, Battlefield, NAME).is_some());
}
#[test]
fn prevented_damage_never_triggers() {
    let (s, id) = attack(MAP, &[B, C], true);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.find(A, Graveyard, NAME), Some(id));
}
#[test]
fn one_or_more_groups_damage_by_player_and_rechecks_explicit_conditions() {
    for source_leaves in [false, true] {
        let (mut s, grave) = attack(&checked_chart(), &[B, B, C], false);
        assert_eq!(s.st.stack.len(), 2);
        if source_leaves {
            s.cast("Test Coast Cut").target_object(grave).pass_all();
        }
        s.pass_all();
        if !source_leaves {
            assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
            s.pick("yes", |_, o| *o == OptionDesc::Accept).pay();
        }
        s.pass_all();
        assert!(s.st.stack.is_empty());
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.find(A, Hand, NAME).is_some(), !source_leaves);
        assert_eq!(
            s.st.object(s.find(A, Battlefield, "Plains").unwrap())
                .tapped,
            !source_leaves
        );
    }
}
#[test]
fn no_intervening_condition_keeps_the_payment_available_after_departure() {
    let (mut s, grave) = attack(CHART, &[B, B], false);
    assert_eq!(s.st.stack.len(), 1);
    s.cast("Test Coast Cut")
        .target_object(grave)
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    s.pick("yes", |_, o| *o == OptionDesc::Accept).pay();
    assert!(
        s.st.object(s.find(A, Battlefield, "Plains").unwrap())
            .tapped
    );
    assert!(s.find(A, Exile, NAME).is_some());
    assert!(s.find(A, Hand, NAME).is_none());
}
#[test]
fn reveal_is_public_and_one_eligible_card_is_required() {
    let mut sc = scene(MAP);
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    let ids = sc.cards(
        A,
        Library,
        &["Test Coast Boat", "Test Coast Scout", "Island", "Forest"],
    );
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all().pass_all();
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    assert_eq!(s.options().len(), 2);
    assert_eq!(
        s.count(|e| matches!(e,Event::Revealed{player:A,cards} if cards.len()==4)),
        1
    );
    assert_eq!(player_view(&s.st, B).revealed.len(), 4);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("take boat", |_, o| *o == OptionDesc::Card { card: ids[0] });
        assert!(g.find(A, Hand, "Test Coast Boat").is_some());
        assert!(player_view(&g.st, B).revealed.is_empty());
        assert_eq!(g.st.zones.list(Library, A).len(), 11);
        assert_eq!(g.count(|e| matches!(e, Event::Shuffled { .. })), 0);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn do_not_infer_public_visibility_or_another_damage_cause() {
    for (old, new) in [
        ("Elf,Pirate,Vehicle", "Elf,Pirate,Fox"),
        ("reveal the top four", "reveal the top three"),
        (
            "RestRandomOrder$ True",
            "RestRandomOrder$ True | Reveal$ False",
        ),
        ("CombatDamage$ True", "CombatDamage$ False"),
        ("Vehicle.YouCtrl", "Vehicle.OppCtrl"),
        ("ValidTarget$ Player", "ValidTarget$ Creature"),
    ] {
        assert!(!blockers(&MAP.replace(old, new)).is_empty(), "{new}");
    }
}

#[test]
fn matching_both_subtypes_produces_only_one_return() {
    let watch = MAP
        .replace("Vehicle.YouCtrl", "Elf.YouCtrl,Pirate.YouCtrl")
        .replace("a Vehicle you control", "an Elf or Pirate you control")
        .replace(
            "TriggerZones$ Graveyard",
            "TriggerZones$ Graveyard | IsPresent$ Card.StrictlySelf | PresentZone$ Graveyard",
        )
        .replace(
            "a player, you may return",
            "a player, if this card is in your graveyard, you may return",
        );
    let (mut s, grave) = attack(&watch, &[B, B, B], false);
    assert_eq!(s.st.stack.len(), 1);
    s.cast("Test Coast Cut")
        .target_object(grave)
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(A, Exile, NAME).is_some());
}
