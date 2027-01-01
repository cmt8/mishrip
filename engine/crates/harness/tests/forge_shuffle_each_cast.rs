//! D-1607. See docs/rules-notes/d1607-shuffle-each-cast.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Turning Point";
const SPIN:&str="Name:Test Turning Point
ManaCost:0
Types:Instant
A:SP$ ChangeZone | ValidTgts$ Permanent.nonLand+nonEnchantment | RememberLKI$ True | TgtPrompt$ Pick one for each player | Origin$ Battlefield | Destination$ Library | Shuffle$ True | TargetMin$ Seats | TargetMax$ Seats | TargetsForEachPlayer$ True | SubAbility$ Act | SpellDescription$ Text.
SVar:Act:DB$ RepeatEach | RepeatPlayers$ RememberedController | ClearRememberedBeforeLoop$ True | RepeatSubAbility$ Stop | SubAbility$ Offer
SVar:Stop:DB$ DigUntil | Defined$ RememberedController | Valid$ Permanent.nonLand | FoundDestination$ Exile | RevealedDestination$ Exile | ImprintFound$ True | RememberRevealed$ True | SubAbility$ Rest
SVar:Rest:DB$ ChangeZoneAll | ChangeType$ Card.IsRemembered+!IsImprinted | Origin$ Exile | Destination$ Library | RandomOrder$ True | LibraryPosition$ -1 | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
SVar:Offer:DB$ RepeatEach | RepeatCards$ Card.IsImprinted | Zone$ Exile | RepeatSubAbility$ Use | SubAbility$ Done
SVar:Use:DB$ Play | Defined$ Remembered | Controller$ RememberedController | ValidSA$ Spell | WithoutManaCost$ True | Optional$ True
SVar:Done:DB$ Cleanup | ClearImprinted$ True
SVar:Seats:PlayerCountPlayers$Amount
Oracle:For each player, choose target nonenchantment, nonland permanent that player controls. Each affected player exiles cards until they exile a nonland card. Each player may cast the nonland card they exiled without paying its mana cost.";
const BELL: &str = "Name:Test Bell\nManaCost:4\nTypes:Artifact\nOracle:";
const CLOUD: &str = "Name:Test Cloud\nManaCost:2\nTypes:Enchantment\nOracle:";
const BIRD: &str = "Name:Test Finch\nManaCost:3\nTypes:Creature Bird\nPT:1/3\nOracle:";
const TAKE: &str = "Name:Test Claim\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const GAIN: &str = "Name:Test Dawn\nManaCost:3 W W\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SPIN, BELL, CLOUD, BIRD, TAKE, GAIN], &[]),
        1607,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    for player in [A, B, C] {
        sc.cards(player, Battlefield, &["Test Cloud", "Forest"]);
    }
    sc
}
fn seat(s: &mut Script, id: ObjectId) {
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: Target::Object(id)
        }]
    );
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    s.target_object(id);
}
fn offer(s: &mut Script, p: PlayerId, cast: bool) {
    assert_eq!(s.who(), p);
    assert!(
        matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }),
        "{:?}",
        s.decision()
    );
    let [OptionDesc::Card { card }] = s.options() else {
        panic!("{:?}", s.options())
    };
    assert_eq!(s.st.object(*card).owner, p);
    if cast {
        s.respond(Response::Pick(vec![0]));
    } else {
        s.respond(Response::Pick(Vec::new()));
    }
}
#[test]
fn a_missing_seat_prevents_casting_even_when_other_players_have_extras() {
    for absent in [A, B, C] {
        let mut sc = scene();
        for p in [A, B, C] {
            if p != absent {
                sc.cards(p, Battlefield, &["Test Bell", "Test Finch"]);
            }
        }
        assert!(!Script::new(sc.build()).can_cast(NAME));
    }
}
#[test]
fn shuffle_by_owner_but_exile_by_controller_before_free_casts_in_apnap_order() {
    let mut sc = scene();
    sc.turn(B, Step::PrecombatMain);
    let own = sc.card(A, Battlefield, "Test Bell");
    let stolen = sc.card(A, Battlefield, "Test Finch");
    let last = sc.card(C, Battlefield, "Test Bell");
    sc.card(B, Hand, "Test Claim");
    sc.cards(B, Library, &["Test Dawn", "Island", "Plains"]);
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        words.contains("each player")
            && words.contains("that player controls")
            && words.contains("random order"),
        "{words}"
    );
    s.cast("Test Claim").target_object(stolen).pay().pass_all();
    s.pass().pass().cast(NAME);
    seat(&mut s, own);
    seat(&mut s, stolen);
    seat(&mut s, last);
    s.pay().pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: C })), 1);
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: B })), 0);
    assert_eq!(s.st.zones.exile.len(), 3);
    assert!(s.find(B, Exile, "Test Dawn").is_some());
    assert!(s.find(B, Library, "Island").is_some());
    assert!(s.find(B, Library, "Plains").is_some());
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        offer(g, B, true);
        offer(g, C, false);
        offer(g, A, true);
        assert_eq!(g.st.stack.len(), 2);
        assert_eq!(g.st.stack[0].controller, B);
        assert_eq!(g.st.stack[1].controller, A);
        assert!(g.find(C, Exile, "Test Bell").is_some());
        g.pass_all().pass_all();
        assert!(g.find(B, Graveyard, "Test Dawn").is_some());
        assert_eq!(g.st.player(B).life, 44);
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn a_target_that_changes_controller_does_not_move_or_earn_a_cast() {
    let mut sc = scene();
    let own = sc.card(A, Battlefield, "Test Bell");
    let theirs = sc.card(B, Battlefield, "Test Finch");
    let last = sc.card(C, Battlefield, "Test Bell");
    sc.card(A, Hand, "Test Claim");
    let prize = sc.card(B, Library, "Test Dawn");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    seat(&mut s, own);
    seat(&mut s, theirs);
    seat(&mut s, last);
    s.pay()
        .cast("Test Claim")
        .target_object(theirs)
        .pay()
        .pass_all()
        .pass_all();
    offer(&mut s, A, false);
    offer(&mut s, C, false);
    assert_eq!(s.st.zones.libraries[B.index()], [prize]);
    assert_eq!(s.find(B, Battlefield, "Test Finch"), Some(theirs));
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 2);
    assert_eq!(s.st.zones.exile.len(), 2);
}
#[test]
fn decline_different_target_counts_stops_destinations_and_casting_permissions() {
    for bad in [
        SPIN.replace("TargetMin$ Seats", "TargetMin$ 0"),
        SPIN.replace("PlayerCountPlayers$Amount", "PlayerCountOpponents$Amount"),
        SPIN.replace("RememberedController", "You"),
        SPIN.replace("Valid$ Permanent.nonLand", "Valid$ Creature"),
        SPIN.replace("RandomOrder$ True", "RandomOrder$ False"),
        SPIN.replace("Optional$ True", "Optional$ False"),
        SPIN.replace(
            "until they exile a nonland card",
            "until they exile a creature card",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
