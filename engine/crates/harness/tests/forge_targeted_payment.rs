//! D-835. Invented cards. See docs/rules-notes/d835-loss-unless-payment.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, client::Seat, layers::chars, seat_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SOURCE: &str = "Name:Test Bell Keeper
ManaCost:2
Types:Creature Rabbit
PT:1/2
T:Mode$ Sacrificed | ValidCard$ Permanent.!token+OppCtrl | OptionalDecider$ You | Execute$ Collect | TriggerZones$ Battlefield | TriggerDescription$ Text.
T:Mode$ Discarded | ValidCard$ Permanent.!token+OppCtrl | OptionalDecider$ You | Execute$ Collect | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Collect:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | GainControl$ True | Defined$ TriggeredCard
AlternateMode:Modal
Oracle:Whenever an opponent sacrifices a nontoken permanent or discards a permanent card, you may put that card from a graveyard onto the battlefield under your control.

ALTERNATE

Name:Test Evening Bell
ManaCost:0
Types:Artifact
A:AB$ Pump | Cost$ T | ValidTgts$ Player | SubAbility$ Toll | IsCurse$ True | SpellDescription$ Text. | StackDescription$ Text.
A:AB$ Untap | Cost$ 1 B | SpellDescription$ Untap CARDNAME.
SVar:Toll:DB$ GenericChoice | Defined$ Targeted | Choices$ Pay,Drop | FallbackAbility$ Loss | AILogic$ PayUnlessCost
SVar:Pay:DB$ LoseLife | LifeAmount$ 4 | Defined$ Targeted | UnlessCost$ Sac<1/Permanent.nonLand/nonland permanent> | UnlessPayer$ Targeted | SpellDescription$ Text.
SVar:Drop:DB$ LoseLife | LifeAmount$ 4 | Defined$ Targeted | UnlessCost$ Discard<1/Card> | UnlessPayer$ Targeted | SpellDescription$ Text.
SVar:Loss:DB$ LoseLife | Defined$ Targeted | LifeAmount$ 4
Oracle:{T}: Target player loses 4 life unless they sacrifice a nonland permanent or discard a card.\\n{1}{B}: Untap Test Evening Bell.";
const FROG: &str = "Name:Test Evening Frog\nManaCost:1\nTypes:Creature Frog\nPT:1/1\nOracle:";
const NOTE: &str = "Name:Test Unread Note\nManaCost:2\nTypes:Artifact\nOracle:";
const SAFE: &str = "Name:Test Brass Note\nManaCost:2\nTypes:Artifact\nS:Mode$ CantSacrifice | ValidCard$ Card.Self | Secondary$ True | Description$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[SOURCE, FROG, NOTE, SAFE], &[]),
        835,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(A, Battlefield, &["Swamp", "Swamp"]);
    sc.card(A, Hand, "Test Bell Keeper");
    sc
}
fn start(sc: Scenario, target: PlayerId) -> Script {
    let mut s = Script::new(sc.build());
    s.cast_face("Test Evening Bell").pay().pass_all();
    let src = s.find(A, Battlefield, "Test Evening Bell").unwrap();
    let text = rules_text(s.st.card_def(src)).join(" ");
    assert!(
        text.contains(
            "Target player loses 4 life unless they sacrifice a nonland permanent or discard a card"
        ),
        "{text}"
    );
    s.activate("Test Evening Bell")
        .target_player(target)
        .pay()
        .pass_all();
    assert!(s.st.object(src).tapped);
    s
}
#[test]
fn cr_118_12_only_the_target_sees_their_hand_and_can_decline_either_cost() {
    for which in 0..3 {
        let mut sc = setup();
        sc.card(A, Battlefield, "Test Bell Keeper");
        let secret = sc.card(B, Hand, "Test Unread Note");
        let frog = sc.card(B, Battlefield, "Test Evening Frog");
        sc.cards(B, Battlefield, &["Forest", "Test Brass Note"]);
        let mut s = start(sc, B);
        assert_eq!(
            (s.kind(), s.who()),
            (
                ChoiceKind::PayOrLose {
                    life: 4,
                    remaining: 1
                },
                B
            )
        );
        let opts = [
            OptionDesc::Card { card: secret },
            OptionDesc::Card { card: frog },
            OptionDesc::Decline,
        ];
        assert_eq!(s.options(), opts);
        for seat in [Seat::Player(A), Seat::Spectator] {
            let view = seat_view(&s.st, seat);
            assert!(view.decision.is_none());
            assert!(
                !serde_json::to_string(&view)
                    .unwrap()
                    .contains("Test Unread Note")
            );
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut saved] {
            g.pick("payment", |_, o| *o == opts[which]);
            assert_eq!(g.st.player(B).life, if which == 2 { 16 } else { 20 });
            assert_eq!(g.st.stack.len(), usize::from(which != 2));
            if which != 2 {
                let card = if which == 0 {
                    "Test Unread Note"
                } else {
                    "Test Evening Frog"
                };
                assert!(g.find(B, Graveyard, card).is_some());
                g.pass_all()
                    .pick("collect", |_, o| *o == OptionDesc::Accept);
                let got = g.find(B, Battlefield, card).unwrap();
                assert_eq!(chars(&g.st, got).controller, A);
            }
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        assert_eq!(&s.events[mark..], &saved.events);
    }
}
#[test]
fn cr_608_2d_no_legal_payment_loses_life_and_the_source_can_untap_again() {
    let mut sc = setup();
    sc.cards(B, Battlefield, &["Forest", "Test Brass Note"]);
    let mut s = start(sc, B);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.player(B).life, 16);
    s.activate("Test Evening Bell").pay().pass_all();
    let src = s.find(A, Battlefield, "Test Evening Bell").unwrap();
    assert!(!s.st.object(src).tapped);
    s.activate("Test Evening Bell")
        .target_player(B)
        .pay()
        .pass_all();
    assert_eq!(s.st.player(B).life, 12);
}
#[test]
fn cr_701_21_the_player_can_sacrifice_the_tapped_source() {
    let mut s = start(setup(), A);
    let card = s.find(A, Battlefield, "Test Evening Bell").unwrap();
    s.pick("sacrifice", |_, o| *o == OptionDesc::Card { card });
    assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 1);
    assert_eq!(s.st.player(A).life, 20);
    assert!(s.find(A, Graveyard, "Test Bell Keeper").is_some());
}
#[test]
fn reject_divergent_fallback_players_costs_and_extra_instructions() {
    for bad in [
        SOURCE.replace(
            "Defined$ Targeted | LifeAmount$ 4",
            "Defined$ Targeted | LifeAmount$ 2",
        ),
        SOURCE.replace("UnlessPayer$ Targeted", "UnlessPayer$ You"),
        SOURCE.replace("Discard<1/Card>", "Discard<2/Card>"),
        SOURCE.replace("Choices$ Pay,Drop", "Choices$ Pay,Pay"),
        SOURCE.replace("ValidTgts$ Player", "ValidTgts$ Player | NumAtt$ +1"),
        SOURCE.replace("Defined$ Targeted | Choices", "Defined$ You | Choices"),
        SOURCE.replace("LifeAmount$ 4", "LifeAmount$ 0"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
