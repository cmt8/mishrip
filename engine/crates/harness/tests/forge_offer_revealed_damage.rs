//! D-2485. CR 118.11-12, 120.8, 121.5, 400.7j, 608.2h, 701.20a.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, client::Seat,
    events::DamageTarget, player_view, seat_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const SOURCE:&str="Name:Test Ember Hound
Types:Creature Dog
ManaCost:2 B
PT:2/3
K:Lifelink
T:Mode$ Phase | ValidPlayer$ You | Phase$ Upkeep | Execute$ Top | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Top:DB$ PeekAndReveal | PeekAmount$ 1 | RevealValid$ Card | ImprintRevealed$ True | SubAbility$ Ask
SVar:Ask:DB$ GenericChoice | Defined$ Opponent | TempRemember$ Chooser | Choices$ Bury,Skip | ChoicePrompt$ Bury it? | ConditionDefined$ Imprinted | ConditionPresent$ Card | ConditionCompare$ EQ1 | SubAbility$ Take
SVar:Skip:DB$ Cleanup
SVar:Bury:DB$ ChangeZone | Origin$ Library | Destination$ Graveyard | Defined$ Imprinted | SubAbility$ Hit
SVar:Hit:DB$ DealDamage | Defined$ Remembered | NumDmg$ Value | SubAbility$ End
SVar:Value:Imprinted$CardManaCost
SVar:Take:DB$ Dig | DigNum$ 1 | ChangeNum$ All | ChangeValid$ Card | DestinationZone$ Hand | SubAbility$ End | ConditionDefined$ Imprinted | ConditionPresent$ Card | ConditionCompare$ EQ1
SVar:End:DB$ Cleanup | ClearRemembered$ True | ClearImprinted$ True
Oracle:Any opponent may have you put the revealed card into your graveyard.";
const LAMP: &str = "Name:Test Ember Lamp\nTypes:Artifact\nManaCost:X 3 R\nOracle:";
const DUST: &str = "Name:Test Ember Dust\nTypes:Artifact\nManaCost:3\n\
R:Event$ Moved | Destination$ Graveyard | ValidCard$ Card.Self | ReplaceWith$ Replace | Description$ Text.\n\
SVar:Replace:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Exile it instead.";
const KILL: &str = "Name:Test Ember Frost\nTypes:Instant\nManaCost:0\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene(name: Option<&str>) -> (Script, ObjectId, Option<ObjectId>) {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&[SOURCE, LAMP, DUST, KILL], &[]),
        2485,
    );
    sc.turn(A, Step::End);
    for p in [A, C, D] {
        sc.library(p, "Island", 6);
    }
    let source = sc.card(B, Battlefield, "Test Ember Hound");
    let text = rules_text(sc.st.card_def(source)).join(" ");
    assert!(
        text.contains("opponent in turn order") && text.contains("mana value"),
        "{text}"
    );
    sc.card(B, Hand, "Test Ember Frost");
    let card = name.map(|name| {
        sc.card(B, Library, "Mountain");
        sc.card(B, Library, name)
    });
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::Upkeep);
    assert_eq!(s.st.stack.len(), 1);
    (s, source, card)
}
fn check(s: &Script, by: PlayerId, card: ObjectId) {
    assert_eq!((s.kind(), s.who()), (ChoiceKind::MayAbility, by));
    assert_eq!(s.options(), [OptionDesc::Accept, OptionDesc::Decline]);
    assert_eq!(s.st.object(card).zone, Library);
    for p in [A, B, C, D] {
        let view = player_view(&s.st, p);
        assert_eq!(view.decision.is_some(), p == by);
        assert_eq!(view.revealed.len(), 1);
        assert_eq!(view.revealed[0].id, card);
    }
    let view = seat_view(&s.st, Seat::Spectator);
    assert_eq!(view.revealed.len(), 1);
    assert_eq!(view.revealed[0].id, card);
}

#[test]
fn first_acceptance_ends_offers_and_only_that_opponent_takes_damage() {
    let (mut s, source, card) = scene(Some("Test Ember Lamp"));
    let card = card.unwrap();
    s.pass_all();
    check(&s, C, card);
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![2])).is_err());
    assert_eq!(s.st.state_hash(), hash);
    s.pick("decline", |_, o| *o == OptionDesc::Decline);
    check(&s, D, card);
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        let start = g.events.len();
        g.pick("accept", |_, o| *o == OptionDesc::Accept);
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert!(g.st.stack.is_empty());
        let events = &g.events[start..];
        let moved = events
            .iter()
            .position(
                |e| matches!(e,Event::ZoneChange{old,from:Library,to:Graveyard,..} if *old==card),
            )
            .unwrap();
        let damage=events.iter().position(|e|matches!(e,Event::DamageDealt{source:id,target:DamageTarget::Player(D),amount:4,combat:false} if *id==source)).unwrap();
        assert!(moved < damage);
        assert_eq!([A, B, C, D].map(|p| g.st.player(p).life), [40, 44, 40, 36]);
        assert!(player_view(&g.st, A).revealed.is_empty());
        assert!(g.find(B, Library, "Mountain").is_some());
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
    assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 1);
}

#[test]
fn unanimous_decline_moves_to_hand_without_drawing() {
    let (mut s, _, card) = scene(Some("Test Ember Lamp"));
    s.pass_all();
    for by in [C, D, A] {
        check(&s, by, card.unwrap());
        s.pick("decline", |_, o| *o == OptionDesc::Decline);
    }
    assert!(s.find(B, Hand, "Test Ember Lamp").is_some());
    assert!(player_view(&s.st, A).revealed.is_empty());
    assert_eq!(s.st.player(B).drawn_this_turn, 0);
    assert_eq!(
        s.count(|e| matches!(e, Event::DamageDealt { .. } | Event::Drew { .. })),
        0
    );
}

#[test]
fn redirected_move_still_uses_lifelink_of_a_departed_source() {
    let (mut s, source, card) = scene(Some("Test Ember Dust"));
    s.cast("Test Ember Frost")
        .target_object(source)
        .pass_all()
        .pass_all();
    check(&s, C, card.unwrap());
    s.pick("accept", |_, o| *o == OptionDesc::Accept);
    assert!(s.find(B, Exile, "Test Ember Dust").is_some());
    assert!(s.find(B, Graveyard, "Test Ember Hound").is_some());
    assert_eq!([B, C].map(|p| s.st.player(p).life), [43, 37]);
    assert!(s.find(B, Library, "Mountain").is_some());
}

#[test]
fn zero_value_still_allows_acceptance_but_empty_library_has_no_offer() {
    let (mut s, _, card) = scene(Some("Forest"));
    s.pass_all();
    check(&s, C, card.unwrap());
    s.pick("accept", |_, o| *o == OptionDesc::Accept);
    assert!(s.find(B, Graveyard, "Forest").is_some());
    assert_eq!(s.count(|e| matches!(e, Event::DamageDealt { .. })), 0);
    let (mut s, _, _) = scene(None);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::Revealed { .. } | Event::DrewFromEmptyLibrary { .. }
        )),
        0
    );
}

#[test]
fn reject_other_reveals_choosers_costs_and_unconditional_draws() {
    for bad in [
        SOURCE.replace("PeekAmount$ 1", "PeekAmount$ 2"),
        SOURCE.replace("Defined$ Opponent", "Defined$ Player"),
        SOURCE.replace("Defined$ Remembered", "Defined$ You"),
        SOURCE.replace("Imprinted$CardManaCost", "Count$CardPower"),
        SOURCE.replace("ConditionCompare$ EQ1", "ConditionCompare$ GE0"),
        SOURCE.replace("Any opponent", "An opponent"),
        SOURCE.replace("DestinationZone$ Hand", "DestinationZone$ Graveyard"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
