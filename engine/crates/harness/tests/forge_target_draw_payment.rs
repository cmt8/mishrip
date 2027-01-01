//! D-1278. The player targeted by an instruction supplies a payment or a count.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const DEAL: &str = "Name:Test Night Trader\nManaCost:4 B\nTypes:Creature Human\nPT:4/4\n\
 T:Mode$ Phase | Phase$ End of Turn | TriggerZones$ Battlefield | ValidPlayer$ You | Execute$ Offer | TriggerDescription$ Text.\n\
 SVar:Offer:DB$ Pump | IsCurse$ True | ValidTgts$ Opponent | SubAbility$ Reward\n\
 SVar:Reward:DB$ Draw | UnlessCost$ Sac<2/Permanent.nonLand+!token/nonland nontoken permanents> | UnlessPayer$ Targeted | NumCards$ 2 | Defined$ You\n\
 Oracle:At the beginning of your end step, target opponent may sacrifice two nonland, nontoken permanents. If they don't, you draw two cards.";
const COUNT: &str = "Name:Test Open Account\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ Pump | ValidTgts$ Opponent | SubAbility$ Learn | SpellDescription$ Text.\n\
 SVar:Learn:DB$ Draw | Defined$ You | NumCards$ X\n\
 SVar:X:TargetedPlayer$CardsInHand\n\
 Oracle:Draw cards equal to the number of cards in target opponent's hand.";
const SAFE: &str = "Name:Test Stone\nManaCost:1\nTypes:Artifact\n\
 S:Mode$ CantSacrifice | ValidCard$ Card.Self | Secondary$ True | Description$ Text.\nOracle:Text.";
const OWL: &str = "Name:Test Owl\nManaCost:1\nTypes:Creature Bird\nPT:1/2\nOracle:";
const PEARL: &str = "Name:Test Pearl\nManaCost:1\nTypes:Artifact\nOracle:";
const REPLY: &str = "Name:Test Reply\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[DEAL, SAFE, OWL, PEARL, COUNT, REPLY], &[]),
        1278,
    );
    for p in [A, B, C] {
        sc.library(p, "Island", 12);
    }
    sc.turn(A, Step::PostcombatMain);
    sc
}

#[test]
fn targeted_player_can_pay_the_whole_cost_or_refuse() {
    let mut sc = setup();
    let source = sc.card(A, Battlefield, "Test Night Trader");
    let ids = sc.cards(
        B,
        Battlefield,
        &["Test Owl", "Test Pearl", "Forest", "Test Stone"],
    );
    let token = sc.card(B, Battlefield, "Test Owl");
    sc.st.objects.get_mut(&token).unwrap().is_token = true;
    sc.card(C, Battlefield, "Test Pearl");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("target opponent may sacrifice two") && text.contains("If they don't"),
        "{text}"
    );
    s.pass_all().target_player(B).pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::PayUnlessCost, B));
    let saved = save_json(&s.st);
    let mut decline = Script::new(load_json(&saved).unwrap());
    decline.pick("decline", |_, o| *o == OptionDesc::Decline);
    assert_eq!(decline.st.zones.hands[0].len(), 2);
    assert!(decline.st.zones.graveyards[1].is_empty());
    s.pick("pay", |_, o| matches!(o, OptionDesc::PayCost { .. }));
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Sacrifice, B));
    assert_eq!(
        s.options(),
        [
            OptionDesc::Card { card: ids[0] },
            OptionDesc::Card { card: ids[1] }
        ]
    );
    s.respond(Response::Pick(vec![0, 1]));
    assert_eq!(s.st.zones.graveyards[1].len(), 2);
    assert!(s.st.zones.hands[0].is_empty());
    assert!(s.st.zones.battlefield.contains(&token));
}

#[test]
fn one_permanent_is_not_a_partial_payment() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Test Night Trader");
    let owl = sc.card(B, Battlefield, "Test Owl");
    sc.cards(B, Battlefield, &["Test Stone", "Forest"]);
    let mut s = Script::new(sc.build());
    s.pass_all().target_player(B).pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.zones.battlefield.contains(&owl));
    assert_eq!(s.st.zones.hands[0].len(), 2);
}

#[test]
fn draw_counts_the_opponents_hand_when_the_spell_resolves() {
    let mut sc = setup();
    let id = sc.card(A, Hand, "Test Open Account");
    sc.cards(B, Hand, &["Test Reply", "Forest", "Forest"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(text.contains("target opponent's hand"), "{text}");
    s.cast("Test Open Account").target_player(B).pass();
    s.cast("Test Reply").pass_all().pass_all();
    assert_eq!(s.st.zones.hands[0].len(), 2);
}

#[test]
fn costs_and_targeted_quantities_cannot_change_payers_or_hide_more_instructions() {
    for bad in [
        DEAL.replace("UnlessPayer$ Targeted", "UnlessPayer$ You"),
        DEAL.replace(
            "UnlessPayer$ Targeted",
            "UnlessPayer$ Targeted | UnlessSwitched$ True",
        ),
        DEAL.replace("ValidTgts$ Opponent", "ValidTgts$ Creature"),
        DEAL.replace("Defined$ You", "Defined$ Targeted"),
        COUNT.replace("TargetedPlayer$CardsInHand", "Number$4"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
