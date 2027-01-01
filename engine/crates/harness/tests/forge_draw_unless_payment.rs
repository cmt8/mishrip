//! D-1406. A single draw and alternative ways for an opponent to prevent it.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const OFFER: &str = "Name:Test Tollkeeper\nManaCost:2 B\nTypes:Creature Human\nPT:3/2\n\
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Offer | TriggerDescription$ Text.\n\
SVar:Offer:DB$ GenericChoice | ValidTgts$ Opponent | Choices$ Tribute,Price | FallbackAbility$ Reward\n\
SVar:Tribute:DB$ Draw | Defined$ You | UnlessCost$ Sac<1/Creature> | UnlessPayer$ Targeted\n\
SVar:Price:DB$ Draw | Defined$ You | UnlessCost$ PayLife<4> | UnlessPayer$ Targeted\n\
SVar:Reward:DB$ Draw\nOracle:Text.";
const OWL: &str = "Name:Test Owl\nManaCost:2\nTypes:Creature Bird\nPT:1/2\nOracle:";
const SAFE: &str = "Name:Test Strong Bird\nManaCost:2\nTypes:Creature Bird\nPT:1/2\nS:Mode$ CantSacrifice | ValidCard$ Card.Self | Description$ Text.\nOracle:Text.";
const VEIL: &str = "Name:Test Cloud\nManaCost:0\nTypes:Instant\nA:SP$ Pump | Defined$ Player | KW$ Hexproof | SpellDescription$ Text.\nOracle:Text.";
const GATE: &str = "Name:Test Portal\nManaCost:3\nTypes:Enchantment\n\
 R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Battlefield | Destination$ Graveyard | ValidLKI$ Creature | ReplaceWith$ Send | Description$ Text.\n\
 SVar:Send:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";

fn setup(life: i32) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[OFFER, OWL, SAFE, VEIL, GATE], &[]),
        1406,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    sc.card(A, Battlefield, "Test Tollkeeper");
    sc.card(B, Battlefield, "Test Strong Bird");
    sc.card(C, Battlefield, "Test Owl");
    sc.life(B, life);
    sc.turn(A, Step::PostcombatMain);
    sc
}
fn offer(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.pass_all().target_player(B);
    s
}
#[test]
fn target_chooses_one_price_or_declines() {
    let mut sc = setup(5);
    let owl = sc.card(B, Battlefield, "Test Owl");
    sc.card(B, Battlefield, "Test Portal");
    let mut s = offer(sc);
    let source = s.find(A, Battlefield, "Test Tollkeeper").unwrap();
    let words = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        words.contains("unless target opponent sacrifices a creature or pays 4 life"),
        "{words}"
    );
    s.pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::PayUnlessCost, B));
    assert_eq!(s.options().len(), 3);
    let data = save_json(&s.st);
    let mut paid = Script::new(load_json(&data).unwrap());
    paid.pick(
        "pay life",
        |_, o| matches!(o,OptionDesc::PayCost{cost} if cost.life==4),
    );
    assert_eq!(paid.st.player(B).life, 1);
    assert!(paid.st.zones.battlefield.contains(&owl));
    assert!(paid.st.zones.hands[0].is_empty());
    let mut gave = Script::new(load_json(&data).unwrap());
    gave.pick(
        "sacrifice",
        |_, o| matches!(o,OptionDesc::PayCost{cost} if cost.sacrifice.is_some()),
    );
    assert_eq!(gave.kind(), ChoiceKind::Sacrifice);
    assert_eq!(gave.options(), [OptionDesc::Card { card: owl }]);
    gave.pick("owl", |_, o| *o == OptionDesc::Card { card: owl });
    assert!(gave.find(B, Exile, "Test Owl").is_some());
    assert!(gave.st.zones.hands[0].is_empty());
    assert_eq!(gave.st.player(B).life, 5);
    s.pick("decline", |_, o| *o == OptionDesc::Decline);
    assert_eq!(s.st.zones.hands[0].len(), 1);
    assert!(s.st.zones.hands[1].is_empty());
    assert_eq!(s.st.player(B).life, 5);
    assert!(s.st.zones.battlefield.contains(&owl));
}
#[test]
fn check_full_payment_without_using_other_players_creatures() {
    let mut s = offer(setup(4));
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    assert!(matches!(s.options(),[OptionDesc::PayCost{cost},OptionDesc::Decline] if cost.life==4));
    let mut s = offer(setup(3));
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.zones.hands[0].len(), 1);
    assert_eq!(s.st.player(B).life, 3);
}
#[test]
fn an_illegal_target_does_not_give_a_free_draw() {
    let mut sc = setup(3);
    sc.card(B, Hand, "Test Cloud");
    let mut s = offer(sc);
    s.pass().cast("Test Cloud").pass_all().pass_all();
    assert!(s.st.stack.is_empty());
    assert!(s.st.zones.hands[0].is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::UnlessPaid { .. })), 0);
}
#[test]
fn all_branches_must_offer_the_same_draw() {
    for bad in [
        OFFER.replace("PayLife<4>", "PayLife<0>"),
        OFFER.replace("Sac<1/Creature>", "Sac<1/Artifact>"),
        OFFER.replace("Draw\nOracle:", "Draw | NumCards$ 2\nOracle:"),
        OFFER.replacen("UnlessPayer$ Targeted", "UnlessPayer$ You", 1),
        OFFER.replacen("Defined$ You", "Defined$ Targeted", 1),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
