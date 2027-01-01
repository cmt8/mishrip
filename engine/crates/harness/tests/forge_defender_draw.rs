//! D-2423. CR 118.12, 121.3, 506.4, 508.5, 508.7 and 603.5.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Harbor Owl";
const OWL: &str = "Name:Test Harbor Owl\nManaCost:3\nTypes:Creature Bird\nPT:4/5\n\
 T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Offer | TriggerDescription$ Text.\n\
 SVar:Offer:DB$ Untap | Defined$ Self | UnlessCost$ Draw<1/Player.Activator> | UnlessPayer$ DefendingPlayer | UnlessSwitched$ True | UnlessResolveSubs$ WhenPaid | SubAbility$ Leave\n\
 SVar:Leave:DB$ RemoveFromCombat | Defined$ Self\nOracle:Text.";
const WALKER: &str = "Name:Test Harbor Walker\nManaCost:3\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const MORE: &str = "Name:Test Harbor Lens\nManaCost:1\nTypes:Artifact\nR:Event$ Draw | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ More | Description$ Text.\nSVar:More:DB$ Draw | Defined$ You | NumCards$ 2\nOracle:Text.";
const TURN: &str = "Name:Test Harbor Sign\nManaCost:0\nTypes:Artifact\nK:Flash\n\
 T:Mode$ ChangesZone | Phase$ Declare Attackers | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Turn | OptionalDecider$ You | TriggerDescription$ Text.\n\
 SVar:Turn:DB$ ChangeCombatants | ValidTgts$ Creature.attacking | Attacking$ True\nOracle:Flash";
const LIFT: &str = "Name:Test Harbor Tide\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Permanent | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
fn scene(n: usize) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[OWL, WALKER, MORE, TURN, LIFT], &[]),
        2423,
    );
    sc.turn(A, Step::BeginningOfCombat);
    sc.library(A, "Forest", n);
    for p in [B, C] {
        sc.library(p, "Forest", 6);
    }
    let owl = sc.card(A, Battlefield, NAME);
    (sc, owl)
}
fn attack(sc: Scenario, owl: ObjectId) -> Script {
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(owl)).join(" ");
    assert!(
        text.contains("defending player may have you draw a card")
            && text.contains("remove it from combat"),
        "{text}"
    );
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: owl,
            defender: B,
        }
    });
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.st.object(owl).tapped);
    s
}
#[test]
fn the_defender_can_decline_or_let_the_attackers_controller_draw() {
    for yes in [false, true] {
        let (sc, owl) = scene(6);
        let mut s = attack(sc, owl);
        s.pass_all();
        assert_eq!((s.kind(), s.who()), (ChoiceKind::MayAbility, B));
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pick("choice", |_, o| {
            *o == if yes {
                OptionDesc::Accept
            } else {
                OptionDesc::Decline
            }
        });
        assert_eq!(s.st.zones.hands[0].len(), usize::from(yes));
        assert!(s.st.zones.hands[1].is_empty());
        assert_eq!(s.st.object(owl).tapped, !yes);
        assert_eq!(s.st.combat.as_ref().unwrap().attackers.is_empty(), yes);
        assert_eq!(
            s.events
                .iter()
                .any(|e| matches!(e,Event::RemovedFromCombat{object} if *object==owl)),
            yes
        );
    }
}
#[test]
fn a_replaced_draw_commits_the_defender_and_the_walker_controller_decides() {
    let (mut sc, owl) = scene(6);
    let walker = sc.card(C, Battlefield, "Test Harbor Walker");
    sc.counters(walker, card_model::CounterKind::LOYALTY, 3);
    sc.card(A, Battlefield, "Test Harbor Lens");
    let mut s = Script::new(sc.build());
    s.pass_all().pick("attack walker",|_,o|matches!(o,OptionDesc::AttackPlaneswalker {planeswalker,..} if *planeswalker==walker)).pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::MayAbility, C));
    s.pick("yes", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.st.zones.hands[0].len(), 2);
    assert!(!s.st.object(owl).tapped);
    assert!(s.st.combat.as_ref().unwrap().attackers.is_empty());
}
#[test]
fn reselecting_changes_the_decider_even_if_the_attacker_then_departs() {
    for bounce in [false, true] {
        let (mut sc, owl) = scene(6);
        sc.cards(A, Hand, &["Test Harbor Sign", "Test Harbor Tide"]);
        let mut s = attack(sc, owl);
        s.cast("Test Harbor Sign")
            .pay()
            .pass_all()
            .target_object(owl)
            .pass_all()
            .pick("change", |_, o| *o == OptionDesc::Accept)
            .pick("reselect", |_, o| {
                *o == OptionDesc::Attack {
                    attacker: owl,
                    defender: C,
                }
            });
        if bounce {
            s.cast("Test Harbor Tide").target_object(owl).pass_all();
        }
        let n = s.st.zones.hands[0].len();
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pass_all();
        assert_eq!((s.kind(), s.who()), (ChoiceKind::MayAbility, C));
        s.pick("yes", |_, o| *o == OptionDesc::Accept);
        assert_eq!(s.st.zones.hands[0].len(), n + 1);
        assert_eq!(s.find(A, Hand, NAME).is_some(), bounce);
        assert!(s.st.combat.as_ref().unwrap().attackers.is_empty());
    }
}
#[test]
fn an_empty_library_still_permits_acceptance() {
    let (sc, owl) = scene(0);
    let mut s = attack(sc, owl);
    s.pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::MayAbility, B));
    s.pick("draw", |_, o| *o == OptionDesc::Accept);
    assert!(!s.st.in_game(A));
}
#[test]
fn inconsistent_payers_and_extra_instructions_remain_blocked() {
    for bad in [
        OWL.replace("DefendingPlayer", "You"),
        OWL.replace("Draw<1/", "Draw<0/"),
        OWL.replace("WhenPaid", "WhenNotPaid"),
        OWL.replace("Player.Activator", "Player.TriggeredPlayer"),
        OWL.replace("Mode$ Attacks", "Mode$ Blocks"),
        OWL.replace(
            "RemoveFromCombat | Defined$ Self",
            "RemoveFromCombat | Defined$ Self | SubAbility$ Offer",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
