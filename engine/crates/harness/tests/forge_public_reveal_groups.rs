//! D-708. See docs/rules-notes/d708-public-groups.md.
use card_model::{CardType, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, client::Seat,
    seat_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const READER: &str = "Name:Test Cobalt Reader\nManaCost:0\nTypes:Creature Human\nPT:1/2\n\
T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Reveal | TriggerDescription$ Text.\n\
SVar:Reveal:DB$ PeekAndReveal | PeekAmount$ 5 | ImprintRevealed$ True | SubAbility$ Each\n\
SVar:Each:DB$ RepeatEach | RepeatTypesFrom$ ValidLibrary Card.IsImprinted | RepeatSubAbility$ Take | SubAbility$ Hand\n\
SVar:Take:DB$ ChooseCard | Choices$ Card.ChosenType+YouOwn+IsImprinted | ChoiceZone$ Library | RememberChosen$ True\n\
SVar:Hand:DB$ ChangeZone | Origin$ Library | Destination$ Hand | Defined$ Remembered | SubAbility$ Rest\n\
SVar:Rest:DB$ ChangeZoneAll | Origin$ Library | Destination$ Library | LibraryPosition$ -1 | RandomOrder$ True | ChangeType$ Card.IsImprinted+!IsRemembered | SubAbility$ Forget\n\
SVar:Forget:DB$ Cleanup | ClearRemembered$ True | ClearImprinted$ True\nOracle:When this creature enters, reveal five cards. For each card type, you may put a card of that type into your hand.";
const PAIR: &str = "Name:Test Cobalt Rival\nManaCost:1\nTypes:Creature Human\nPT:1/1\n\
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | Execute$ Reveal | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Reveal:DB$ PeekAndReveal | NoPeek$ True | ValidTgts$ Opponent | Defined$ TargetedAndYou | RememberRevealed$ True | SubAbility$ Both\n\
SVar:Both:DB$ RepeatEach | RepeatPlayers$ TargetedAndYou | RepeatSubAbility$ Loss | SubAbility$ Take\n\
SVar:Loss:DB$ LoseLife | Defined$ Player.IsRemembered | LifeAmount$ Other\n\
SVar:Take:DB$ ChangeZoneAll | ChangeType$ Card.IsRemembered | Origin$ Library | Destination$ Hand | SubAbility$ Forget\n\
SVar:Forget:DB$ Cleanup | ClearRemembered$ True\n\
SVar:Other:Count$ValidLibrary Card.IsRemembered+!RememberedPlayerCtrl$CardManaCost\n\
Oracle:At the beginning of your upkeep, you and target opponent reveal cards, lose life and put your own cards in hand.";
const DUAL: &str =
    "Name:Test Cobalt Hound\nManaCost:2\nTypes:Artifact Creature Dog\nPT:1/1\nOracle:";
const SIGN: &str = "Name:Test Cobalt Sign\nManaCost:4\nTypes:Kindred Artifact Dog\nOracle:";
const RELIC: &str = "Name:Test Cobalt Lamp\nManaCost:3\nTypes:Artifact\nOracle:";
const KILL: &str = "Name:Test Cobalt Doom\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | ValidTgts$ Opponent | LifeAmount$ 50 | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[READER, PAIR, DUAL, SIGN, RELIC, KILL], &[]),
        708,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(C, "Forest", 10);
    sc
}
fn choose(s: &mut Script, kind: CardType, id: ObjectId) {
    assert_eq!(s.kind(), ChoiceKind::TakeRevealedType(kind));
    s.pick("chosen card", |_, o| *o == OptionDesc::Card { card: id });
}
#[test]
fn cr_205_2_a_card_can_fill_any_one_slot_and_only_eligible_types_are_offered() {
    for reserve in [false, true] {
        let mut sc = scene();
        let src = sc.card(A, Hand, "Test Cobalt Reader");
        let deep = sc.card(A, Library, "Mountain");
        let ids = sc.cards(
            A,
            Library,
            &[
                "Island",
                "Plains",
                "Test Cobalt Sign",
                "Test Cobalt Lamp",
                "Test Cobalt Hound",
            ],
        );
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(src)).join(" ");
        assert!(
            text.contains("For each card type") && text.contains("in a random order"),
            "{text}"
        );
        s.cast("Test Cobalt Reader").pay().pass_all().pass_all();
        assert_eq!(s.options().len(), 3);
        choose(
            &mut s,
            CardType::Artifact,
            if reserve { ids[3] } else { ids[4] },
        );
        if reserve {
            choose(&mut s, CardType::Creature, ids[4]);
        }
        assert_eq!(s.kind(), ChoiceKind::TakeRevealedType(CardType::Kindred));
        assert_eq!(s.options(), [OptionDesc::Card { card: ids[2] }]);
        for seat in [Seat::Player(A), Seat::Player(B), Seat::Spectator] {
            assert_eq!(
                seat_view(&s.st, seat)
                    .revealed
                    .iter()
                    .map(|o| o.id)
                    .collect::<Vec<_>>(),
                ids.iter().rev().copied().collect::<Vec<_>>()
            );
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            choose(g, CardType::Kindred, ids[2]);
            assert_eq!(g.kind(), ChoiceKind::TakeRevealedType(CardType::Land));
            assert!(g.st.zones.list(Hand, A).is_empty());
            g.respond(Response::Pick(vec![]));
            assert_eq!(g.st.zones.list(Hand, A).len(), 2 + usize::from(reserve));
            assert!(g.find(A, Hand, "Test Cobalt Hound").is_some());
            assert_eq!(g.find(A, Hand, "Test Cobalt Lamp").is_some(), reserve);
            assert_eq!(g.st.zones.list(Library, A).last(), Some(&deep));
            assert_eq!(g.count(|e| matches!(e, Event::Drew { .. })), 0);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn cr_609_3_each_receives_its_own_card_and_loses_life_for_the_other() {
    for present in [false, true] {
        let mut sc = scene();
        sc.turn(C, Step::End);
        sc.card(A, Battlefield, "Test Cobalt Rival");
        sc.card(A, Library, "Test Cobalt Sign");
        if present {
            sc.card(B, Library, "Test Cobalt Hound");
        }
        let mut s = Script::new(sc.build());
        s.pass_all().target_player(B).pass_all();
        assert_eq!(s.st.player(A).life, if present { 38 } else { 40 });
        assert_eq!(s.st.player(B).life, 36);
        assert_eq!(s.st.player(C).life, 40);
        assert!(s.find(A, Hand, "Test Cobalt Sign").is_some());
        assert_eq!(s.find(B, Hand, "Test Cobalt Hound").is_some(), present);
        assert_eq!(
            s.count(|e| matches!(e, Event::Revealed { .. })),
            1 + usize::from(present)
        );
        assert_eq!(
            s.count(|e| matches!(e, Event::Drew { .. } | Event::DrewFromEmptyLibrary { .. })),
            0
        );
    }
}
#[test]
fn cr_608_2b_losing_the_sole_target_prevents_even_the_controllers_reveal() {
    let mut sc = scene();
    sc.turn(C, Step::End);
    sc.card(A, Battlefield, "Test Cobalt Rival");
    sc.card(A, Library, "Test Cobalt Lamp");
    sc.card(B, Library, "Test Cobalt Sign");
    sc.card(C, Hand, "Test Cobalt Doom");
    let mut s = Script::new(sc.build());
    s.pass_all()
        .target_player(B)
        .pass()
        .pass()
        .cast("Test Cobalt Doom")
        .target_player(B)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.st.player(B).has_lost);
    assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
    assert_eq!(s.st.player(A).life, 40);
    assert!(s.find(A, Library, "Test Cobalt Lamp").is_some());
}
#[test]
fn unresolved_reveal_or_ownership_links_stay_blocked() {
    for bad in [
        READER.replace("Card.ChosenType+YouOwn+IsImprinted", "Card.ChosenType"),
        READER.replace("RandomOrder$ True", "RandomOrder$ False"),
        PAIR.replace("ValidTgts$ Opponent", "ValidTgts$ Player"),
        PAIR.replace("!RememberedPlayerCtrl", "RememberedPlayerCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
