//! D-2267. Targets are chosen before costs. Other cards are found at resolution.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Echo Rat";
const PEER: &str = "Test Reed Rat";
const CALL:&str="Name:Test Echo Rat
ManaCost:1 B
Types:Creature Rat
PT:2/3
A:AB$ Pump | Cost$ T Sac<3/Rat> | ValidTgts$ Creature.YouOwn | TgtZone$ Graveyard | SubAbility$ Raise | SpellDescription$ Text.
SVar:Raise:DB$ ChangeZoneAll | Origin$ Graveyard | Destination$ Battlefield | Tapped$ True | Defined$ You | ChangeType$ TargetedCard.Self,Card.NotDefinedTargeted+sharesNameWith Targeted
Oracle:Text.";
const REVOLT:&str="T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | Revolt$ True | Execute$ Breed | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Breed:DB$ Token | TokenScript$ b_1_1_test_rat | TokenOwner$ You | SubAbility$ Grow
SVar:Grow:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1";
const RAT: &str = "Name:Test Reed Rat\nManaCost:1\nTypes:Creature Rat\nPT:1/2\nOracle:";
const CROW: &str = "Name:Test Reed Crow\nManaCost:1\nTypes:Creature Bird\nPT:1/2\nOracle:";
const AWAY: &str = "Name:Test Last Winter\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const CAGE: &str = "Name:Test Reed Vault\nManaCost:1\nTypes:Artifact\nR:Event$ Moved | Layer$ CantHappen | ActiveZones$ Battlefield | Origin$ Graveyard | Destination$ Battlefield | ValidLKI$ Creature.Other | Prevent$ True | Description$ Text.\nOracle:Text.";
fn scene() -> (Scenario, ObjectId, Vec<ObjectId>) {
    let card = CALL.replace("Oracle:Text.", &format!("{REVOLT}\nOracle:Text."));
    let token = (
        "b_1_1_test_rat",
        "Name:Test Echo Pup\nManaCost:no cost\nTypes:Creature Rat\nPT:1/1\nOracle:Text.",
    );
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&card, RAT, CROW, AWAY, CAGE], &[token]),
        2267,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 6);
    }
    let source = sc.card(A, Battlefield, NAME);
    let pay = sc.cards(A, Battlefield, &[PEER; 3]);
    sc.card(A, Battlefield, "Test Reed Crow");
    sc.card(B, Battlefield, PEER);
    sc.card(A, Hand, "Test Last Winter");
    (sc, source, pay)
}
fn pay_cost(s: &mut Script, selected: &[ObjectId]) {
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    assert_eq!(s.options().len(), 4);
    let picks = selected
        .iter()
        .map(|&id| {
            s.options()
                .iter()
                .position(|o| *o == OptionDesc::Card { card: id })
                .unwrap()
        })
        .collect();
    s.respond(Response::Pick(picks));
    if s.kind() == ChoiceKind::OrderGraveyard {
        s.respond(Response::Order((0..s.options().len()).collect()));
    }
    assert_eq!(s.kind(), ChoiceKind::Priority);
}
fn returned(s: &Script, name: &str) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).owner == A && s.name(id) == name)
        .collect()
}

#[test]
fn cr_602_2b_choose_one_target_then_return_the_namesakes_sacrificed_as_payment() {
    let (mut sc, source, pay) = scene();
    let target = sc.card(A, Graveyard, PEER);
    let peer = sc.card(A, Graveyard, PEER);
    let other = sc.card(A, Graveyard, "Test Reed Crow");
    let land = sc.card(A, Graveyard, "Island");
    let opposing = sc.card(B, Graveyard, PEER);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("target creature card from your graveyard")
            && text.contains("same name to the battlefield tapped"),
        "{text}"
    );
    s.activate(NAME);
    let offered =
        |id| s.has(|_, o| matches!(o,OptionDesc::Target{target:Target::Object(t)} if *t==id));
    assert!(offered(target) && offered(peer) && offered(other));
    assert!(!offered(land) && !offered(opposing) && !offered(pay[0]));
    s.target_object(target);
    pay_cost(&mut s, &pay);
    assert!(s.st.object(source).tapped);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for s in [&mut s, &mut replay] {
        s.pass_all();
        let group = returned(s, PEER);
        assert_eq!(group.len(), 5);
        for id in group {
            assert!(s.st.object(id).tapped);
        }
        assert!(s.st.still_there(opposing) && s.st.still_there(other) && s.st.still_there(land));
        s.pass_all().pass_all();
        assert_eq!(s.st.object(source).counters_of(CounterKind::PlusOne), 1);
        assert_eq!(returned(s, "Test Echo Pup").len(), 1);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn cr_113_7a_the_tapped_source_can_itself_be_one_of_the_sacrifices() {
    let (mut sc, source, pay) = scene();
    let target = sc.card(A, Graveyard, NAME);
    let mut s = Script::new(sc.build());
    s.activate(NAME).target_object(target);
    pay_cost(&mut s, &[source, pay[0], pay[1]]);
    assert!(!s.st.still_there(source));
    s.pass_all();
    let both = returned(&s, NAME);
    assert_eq!(both.len(), 2);
    for id in both {
        assert!(s.st.object(id).tapped);
    }
    assert_eq!(returned(&s, PEER), [pay[2]]);
}

#[test]
fn cr_608_2b_only_the_target_must_remain_legal_and_the_cost_is_still_paid() {
    for remove_target in [true, false] {
        let (mut sc, source, pay) = scene();
        let target = sc.card(A, Graveyard, PEER);
        let other = sc.card(A, Graveyard, PEER);
        let mut s = Script::new(sc.build());
        s.activate(NAME).target_object(target);
        pay_cost(&mut s, &pay);
        s.cast("Test Last Winter")
            .target_object(if remove_target { target } else { other })
            .pass_all()
            .pass_all();
        assert_eq!(returned(&s, PEER).len(), if remove_target { 0 } else { 4 });
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(remove_target)
        );
        assert_eq!(s.st.still_there(other), remove_target);
        s.pass_all().pass_all();
        assert_eq!(s.st.object(source).counters_of(CounterKind::PlusOne), 1);
    }
}

#[test]
fn cr_614_12_a_battlefield_entry_prohibition_still_applies() {
    let (mut sc, _, pay) = scene();
    let target = sc.card(A, Graveyard, PEER);
    sc.card(B, Battlefield, "Test Reed Vault");
    let mut s = Script::new(sc.build());
    s.activate(NAME).target_object(target);
    pay_cost(&mut s, &pay);
    s.pass_all();
    assert!(returned(&s, PEER).is_empty());
    assert!(s.st.still_there(target));
    assert_eq!(s.st.zones.graveyards[A.index()].len(), 4);
}

#[test]
fn cr_603_4_no_end_step_trigger_without_a_departure() {
    let (sc, source, _) = scene();
    let mut s = Script::new(sc.build());
    assert!(!s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source:id,..} if *id==source)));
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::End);
    assert!(s.st.stack.is_empty());
}

#[test]
fn require_the_owners_graveyard_one_creature_target_and_unrestricted_peers() {
    assert!(forge_test_blockers(CALL).is_empty());
    for bad in [
        CALL.replace("Graveyard | SubAbility", "Battlefield | SubAbility"),
        CALL.replace("Origin$ Graveyard", "Origin$ Exile"),
        CALL.replace("Creature.YouOwn", "Creature"),
        CALL.replace("Creature.YouOwn", "Instant.YouOwn"),
        CALL.replace("Defined$ You", "Defined$ Player"),
        CALL.replace("Card.NotDefinedTargeted", "Creature.NotDefinedTargeted"),
        CALL.replace("Tapped$ True", "Tapped$ False"),
        CALL.replace("Tapped$ True | ", ""),
        CALL.replace("ValidTgts$", "TargetMax$ 2 | ValidTgts$"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
