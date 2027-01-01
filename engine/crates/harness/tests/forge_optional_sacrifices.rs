//! D-2004. Several opponents can pay. The controller benefits once.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, client::Seat, seat_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Silent Drake";
const DRAKE: &str = "Name:Test Silent Drake\nManaCost:4 U\nTypes:Creature Drake\nPT:4/5\n\
 T:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Offer | TriggerDescription$ Text.\n\
 SVar:Offer:DB$ Tap | Defined$ Self | UnlessPayer$ Player.Opponent | UnlessCost$ Sac<1/Creature> | UnlessSwitched$ True | UnlessResolveSubs$ WhenPaid | SubAbility$ Heal\n\
 SVar:Heal:DB$ GainLife | LifeAmount$ 2 | SubAbility$ Learn\n\
 SVar:Learn:DB$ Draw | Defined$ You\nOracle:Text.";
const FOX: &str = "Name:Test Quiet Fox\nManaCost:U\nTypes:Creature Fox\nPT:1/1\nOracle:";
const SAFETY: &str = "Name:Test Silent Lodge\nManaCost:2\nTypes:Enchantment\n\
 S:Mode$ CantSacrifice | ValidCard$ Card.YouCtrl | ValidCause$ SpellAbility.OppCtrl | ForCost$ False | Description$ Text.\nOracle:Text.";
const VOID: &str = "Name:Test Silent Void\nManaCost:2\nTypes:Enchantment\n\
 R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card | ReplaceWith$ Away | Description$ Text.\n\
 SVar:Away:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
const KILL: &str = "Name:Test Erasure\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(drake: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[drake, FOX, SAFETY, VOID, KILL], &[]),
        2004,
    );
    sc.turn(B, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
        sc.cards(p, Battlefield, &["Forest", "Test Quiet Fox"]);
    }
    sc.card(B, Battlefield, NAME);
    sc
}
#[test]
fn cr_101_4_all_choosers_see_the_first_payment_before_both_depart_together() {
    for first in [false, true] {
        for second in [false, true] {
            let mut s = Script::new(scene(DRAKE).build());
            let drake = s.find(B, Battlefield, NAME).unwrap();
            let [c, a] = [C, A].map(|p| s.find(p, Battlefield, "Test Quiet Fox").unwrap());
            let words = rules_text(s.st.card_def(drake)).join(" ");
            assert!(
                words.contains("any opponent may sacrifice a creature") && words.contains("2 life"),
                "{words}"
            );
            s.pass_all().pass_all();
            assert_eq!((s.kind(), s.who()), (ChoiceKind::Sacrifice, C));
            assert_eq!(s.options(), [OptionDesc::Card { card: c }]);
            s.respond(Response::Pick(if first { vec![0] } else { vec![] }));
            assert_eq!((s.kind(), s.who()), (ChoiceKind::Sacrifice, A));
            assert_eq!(s.options(), [OptionDesc::Card { card: a }]);
            assert_eq!(
                seat_view(&s.st, Seat::Spectator).public_choices,
                [(C, if first { vec![c] } else { vec![] })]
            );
            assert!(s.st.still_there(c));
            let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut loaded] {
                g.respond(Response::Pick(if second { vec![0] } else { vec![] }));
                assert_eq!([c, a].map(|id| !g.st.still_there(id)), [first, second]);
                assert_eq!(g.st.object(drake).tapped, first || second);
                assert_eq!(g.st.player(B).life, if first || second { 42 } else { 40 });
                assert_eq!(
                    g.st.zones.hands[B.index()].len(),
                    usize::from(first || second)
                );
            }
            assert_eq!(s.st.state_hash(), loaded.st.state_hash());
        }
    }
}
#[test]
fn cr_118_11_and_12_prohibition_for_one_replacement_for_another_source_already_gone() {
    let mut sc = scene(&DRAKE.replace("Draw | Defined$ You", "Draw | Defined$ You | NumCards$ 2"));
    sc.card(C, Battlefield, "Test Silent Lodge");
    sc.card(B, Battlefield, "Test Silent Void");
    sc.card(B, Hand, "Test Erasure");
    let mut s = Script::new(sc.build());
    s.pass_all()
        .cast("Test Erasure")
        .target(NAME)
        .pass_all()
        .pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Sacrifice, A));
    s.respond(Response::Pick(vec![0]));
    assert!(s.find(C, Battlefield, "Test Quiet Fox").is_some());
    assert!(s.find(A, Exile, "Test Quiet Fox").is_some());
    assert!(s.find(B, Exile, NAME).is_some());
    assert_eq!(s.st.player(B).life, 42);
    assert_eq!(s.st.zones.hands[B.index()].len(), 2);
}
#[test]
fn reject_different_prices_payers_outcomes_and_extra_steps() {
    for bad in [
        DRAKE.replace("1/Creature", "2/Creature"),
        DRAKE.replace("1/Creature", "1/Creature.YouCtrl"),
        DRAKE.replace("Player.Opponent", "Player"),
        DRAKE.replace("WhenPaid", "WhenNotPaid"),
        DRAKE.replace("True", "False"),
        DRAKE.replace("LifeAmount$ 2", "LifeAmount$ X"),
        DRAKE.replace("Defined$ You", "Defined$ Opponent"),
        DRAKE.replace("Defined$ You", "Defined$ You | SubAbility$ Heal"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
