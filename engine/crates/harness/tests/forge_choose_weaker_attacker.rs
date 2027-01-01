//! D-2810. CR 107.1b, 115.10a, 608.2b–d,h, 611.2c and 701.50.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const PLAN: &str = "Name:Test Lantern Plan\nManaCost:2\nTypes:Enchantment\n\
T:Mode$ AttackersDeclared | AttackingPlayer$ You | Execute$ Path | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Path:DB$ Effect | ValidTgts$ Creature.attacking | RememberObjects$ Targeted | StaticAbilities$ Stealth | SubAbility$ Loot\n\
SVar:Stealth:Mode$ CantBlockBy | ValidAttacker$ Card.IsRemembered\n\
SVar:Loot:DB$ Connive | Defined$ Targeted | SubAbility$ Look\n\
SVar:Look:DB$ ChooseCard | Mandatory$ True | Defined$ You | Choices$ Creature.attacking+NotDefinedTargeted+powerLTX | ChoiceTitle$ Choose an ally | SubAbility$ Gift\n\
SVar:Gift:DB$ Pump | KW$ Double Strike | Defined$ ChosenCard | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearChosenCard$ True\n\
SVar:X:Targeted$CardPower\nOracle:Text.";
const LYNX: &str = "Test Wood Lynx";
const OWL: &str = "Test Wood Owl";
const BEAR: &str = "Test Wood Bear";
const CAT: &str = "Name:Test Wood Lynx\nManaCost:2\nTypes:Creature Cat\nPT:3/2\nOracle:";
const BIRD: &str =
    "Name:Test Wood Owl\nManaCost:1\nTypes:Creature Bird\nPT:2/1\nK:Shroud\nOracle:Shroud";
const URSINE: &str = "Name:Test Wood Bear\nManaCost:3\nTypes:Creature Bear\nPT:4/4\nOracle:";
const LEAVE: &str = "Name:Test Open Gate\nManaCost:0\nTypes:Instant\nA:SP$ RemoveFromCombat | ValidTgts$ Creature.attacking,Creature.blocking | SpellDescription$ Text.\nOracle:Text.";
fn scene(negative: bool) -> Scenario {
    let cat = CAT.replace("3/2", if negative { "-1/2" } else { "3/2" });
    let bird = BIRD.replace("2/1", if negative { "-2/1" } else { "2/1" });
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[PLAN, &cat, &bird, URSINE, LEAVE], &[]),
        2810,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc.card(A, Battlefield, "Test Lantern Plan");
    sc.card(A, Hand, LYNX);
    sc
}
fn attack(sc: Scenario, ids: &[ObjectId]) -> Script {
    let mut s = Script::new(sc.build());
    s.pass_all();
    for &attacker in ids {
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        });
    }
    s.target_object(ids[0]);
    s
}
fn strike(s: &Script, id: ObjectId) -> bool {
    chars(&s.st, id).has(Keyword::DoubleStrike)
}
fn discard(s: &mut Script, name: &str) {
    assert_eq!(s.kind(), ChoiceKind::Discard);
    s.pick(
        "discard",
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==name),
    );
}
#[test]
fn connive_changes_the_power_comparison_before_the_mandatory_choice() {
    let mut sc = scene(false);
    let ids = sc.cards(A, Battlefield, &[LYNX, LYNX, OWL, BEAR]);
    let blocker = sc.card(B, Battlefield, LYNX);
    let mut s = attack(sc, &ids);
    let plan = s.find(A, Battlefield, "Test Lantern Plan").unwrap();
    let text = rules_text(s.st.card_def(plan)).join(" ");
    assert!(
        text.contains("choose another attacking creature with lesser power")
            && text.contains("double strike"),
        "{text}"
    );
    s.pass_all();
    discard(&mut s, LYNX);
    assert_eq!(s.st.object(ids[0]).counters_of(CounterKind::PlusOne), 1);
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseCards, A));
    assert_eq!(s.options().len(), 2);
    for card in &ids[1..3] {
        assert!(s.options().contains(&OptionDesc::Card { card: *card }));
    }
    assert!(player_view(&s.st, B).decision.is_none());
    assert!(s.decision().validate(&Response::Pick(vec![])).is_err());
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        g.pick("other", |_, o| *o == OptionDesc::Card { card: ids[1] });
        for id in &ids {
            assert_eq!(strike(g, *id), *id == ids[1]);
        }
        g.pass_all();
        assert_eq!(g.kind(), ChoiceKind::DeclareBlockers);
        assert!(!g.options().contains(&OptionDesc::Block {
            blocker,
            attacker: ids[0]
        }));
        assert!(g.options().contains(&OptionDesc::Block {
            blocker,
            attacker: ids[1]
        }));
        g.respond(Response::Pick(vec![]));
        for _ in 0..15 {
            if g.st.turn.active == B {
                break;
            }
            g.pass_all();
        }
        assert_eq!(g.st.turn.active, B);
        assert!(!strike(g, ids[1]));
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}
#[test]
fn strict_power_can_be_negative_and_shroud_allows_a_nontargeted_choice() {
    for negative in [false, true] {
        let mut sc = scene(negative);
        let ids = sc.cards(A, Battlefield, &[LYNX, LYNX, OWL]);
        let mut s = attack(sc, &ids);
        s.pass_all();
        discard(&mut s, "Forest");
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.object(ids[0]).counters_of(CounterKind::PlusOne), 0);
        assert!(!strike(&s, ids[1]));
        assert!(strike(&s, ids[2]));
    }
}
#[test]
fn no_lesser_attacker_leaves_prior_instructions_intact() {
    let mut sc = scene(false);
    let ids = sc.cards(A, Battlefield, &[LYNX, BEAR]);
    let mut s = attack(sc, &ids);
    s.pass_all();
    discard(&mut s, LYNX);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.object(ids[0]).counters_of(CounterKind::PlusOne), 1);
    assert!(!strike(&s, ids[1]));
}
#[test]
fn an_illegal_primary_target_prevents_the_entire_trigger() {
    let mut sc = scene(false);
    sc.card(B, Hand, "Test Open Gate");
    let ids = sc.cards(A, Battlefield, &[LYNX, OWL]);
    let mut s = attack(sc, &ids);
    s.pass()
        .cast("Test Open Gate")
        .target_object(ids[0])
        .pass_all()
        .pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
    assert_eq!(s.count(|e| matches!(e, Event::Connived { .. })), 0);
    assert!(!strike(&s, ids[1]));
}
#[test]
fn require_a_single_attacking_target_and_an_exact_cleanup() {
    assert!(forge_test_blockers(PLAN).is_empty());
    for bad in [
        PLAN.replace("ValidTgts$ Creature.attacking", "ValidTgts$ Creature"),
        PLAN.replace("Mandatory$ True", "Mandatory$ False"),
        PLAN.replace("Targeted$CardPower", "Targeted$CardToughness"),
        PLAN.replace("powerLTX", "powerLEX"),
        PLAN.replace("ClearChosenCard$ True", "ClearChosenCard$ False"),
        PLAN.replace("KW$ Double Strike", "KW$ Double Strike | NumAtt$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
