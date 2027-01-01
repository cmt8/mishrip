//! D-2495. CR 205.3g, 601.2h, 602.2b, 603.12, 608.2h and 702.15c.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const FOX: &str = "Test Ember Fox";
const COIN: &str = "Test Ember Coin";
const GEM: &str = "Test Ember Gem";
const KILL: &str = "Test Ember Fall";
const PRICE: &str = "Sac<1/Creature.Other;Artifact.Other/another creature or artifact>";
const WATCHER: &str = "Name:Test Ember Fox\nManaCost:1 R\nTypes:Creature Fox\nPT:3/4\n\
A:AB$ PutCounter | Cost$ Sac<1/Creature.Other;Artifact.Other/another creature or artifact> | CounterType$ P1P1 | CounterNum$ 1 | SorcerySpeed$ True | SubAbility$ Bless | SpellDescription$ Text.\n\
SVar:Bless:DB$ Pump | Defined$ Self | ConditionCheckSVar$ Good | KW$ Lifelink\n\
SVar:Good:Sacrificed$Valid Treasure\n\
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | OptionalDecider$ TriggeredCardController | Execute$ Pay | TriggerDescription$ Text.\n\
SVar:Pay:AB$ ImmediateTrigger | Cost$ 1 BR | Execute$ Burn | SpellDescription$ Text.\n\
SVar:Burn:DB$ DealDamage | Defined$ Opponent | NumDmg$ Power\nSVar:Power:Count$CardPower\nOracle:Text.";
const TREASURE: &str = "Name:Test Ember Coin\nManaCost:0\nTypes:Artifact Treasure Food\nOracle:";
const ART: &str = "Name:Test Ember Gem\nManaCost:0\nTypes:Artifact\nOracle:";
const FALL: &str = "Name:Test Ember Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn run(watcher: &str, treasure: bool, payment: Option<&str>) {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(&[watcher, TREASURE, ART, FALL], &[]),
        2495,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    let id = sc.card(A, Battlefield, FOX);
    let coin = sc.card(A, Battlefield, COIN);
    let gem = sc.card(A, Battlefield, GEM);
    sc.card(A, Hand, KILL);
    sc.cards(A, Battlefield, &["Forest", payment.unwrap_or("Mountain")]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("if you sacrificed a Treasure this way"),
        "{text}"
    );
    s.activate(FOX);
    assert!(!s.has(|_, o| matches!(o,OptionDesc::Card{card} if *card==id)));
    let paid = if treasure { coin } else { gem };
    s.pick(
        "sacrifice",
        |_, o| matches!(o,OptionDesc::Card{card} if *card==paid),
    );
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        let c = chars(&g.st, id);
        assert_eq!((c.power, c.has(Keyword::Lifelink)), (Some(4), treasure));
        g.cast(KILL).target_object(id).pass_all();
        assert!(g.find(A, Graveyard, FOX).is_some());
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        if payment.is_some() {
            g.pick("pay", |_, o| *o == OptionDesc::Accept).pay();
            assert_eq!(g.st.stack.len(), 1);
            assert_eq!(g.st.player(B).life, 20);
            g.pass_all();
        } else {
            g.pick("decline", |_, o| *o == OptionDesc::Decline);
        }
        assert!(g.st.stack.is_empty());
        for p in [B, C] {
            assert_eq!(g.st.player(p).life, if payment.is_some() { 16 } else { 20 });
        }
        assert_eq!(
            g.st.player(A).life,
            if treasure && payment.is_some() {
                28
            } else {
                20
            }
        );
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn both_hybrid_colors_use_last_known_power_and_lifelink() {
    for land in ["Mountain", "Swamp"] {
        run(WATCHER, true, Some(land));
    }
}
#[test]
fn keeping_the_treasure_and_sacrificing_another_artifact_does_not_grant_lifelink() {
    run(WATCHER, false, Some("Swamp"));
}
#[test]
fn a_direct_payment_condition_checks_the_same_subtype_and_declining_stops_the_trigger() {
    let direct = WATCHER.replace(
        "ConditionCheckSVar$ Good",
        "ConditionDefined$ Sacrificed | ConditionPresent$ Treasure",
    );
    run(&direct, true, None);
}
#[test]
fn the_test_requires_a_linked_payment_and_a_supported_subtype() {
    assert!(forge_test_blockers(WATCHER).is_empty());
    for bad in [
        WATCHER.replace(PRICE, "1"),
        WATCHER.replace("Valid Treasure", "Valid Treasure.Other"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty());
    }
}
