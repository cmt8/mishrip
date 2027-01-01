//! D-390. CR 303.4e,m, 503.1. See docs/rules-notes/d390-enchanted-upkeep.md.
use card_model::CounterKind;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Dusk Spell";
const BODY: &str = "Name:Test Dusk Moth\nManaCost:0\nTypes:Creature Insect\nPT:2/2\nOracle:";
const TAKE: &str = "Name:Test Claim\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Float\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Enchantment | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const WAKE:&str="Name:Test Dusk Spell
ManaCost:0
Types:Enchantment Aura
K:Enchant:Creature
R:Event$ Untap | ValidCard$ Creature.EnchantedBy | ValidStepTurnToController$ You | Layer$ CantHappen | Secondary$ True | Description$ Text.
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ Player.EnchantedController | OptionalDecider$ EnchantedController | TriggerZones$ Battlefield | Execute$ Wake | TriggerDescription$ Text.
SVar:Wake:AB$ Untap | Cost$ 1 B | Defined$ Enchanted
Oracle:Text.";

fn start(card: &str, mana: usize, stun: bool) -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[card, BODY, TAKE, BOUNCE], &[]),
        390,
    );
    sc.turn(A, Step::End);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Hand, &["Test Claim", "Test Float"]);
    sc.cards(A, Battlefield, &["Swamp"; 2]);
    sc.cards(B, Battlefield, &vec!["Swamp"; mana]);
    let host = sc.card(B, Battlefield, "Test Dusk Moth");
    sc.tapped(host);
    if stun {
        sc.counters(host, CounterKind::STUN, 1);
    }
    let aura = sc.card(A, Battlefield, NAME);
    sc.attach(aura, host);
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::Upkeep);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].controller, A);
    (s, aura, host)
}
fn pay(s: &mut Script, yes: bool) {
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    assert_eq!(s.who(), B);
    s.pick("payment", |_, o| {
        if yes {
            matches!(o, OptionDesc::Accept | OptionDesc::PayCost { .. })
        } else {
            *o == OptionDesc::Decline
        }
    })
    .pay();
}

#[test]
fn cr_118_12_only_the_upkeep_player_may_pay() {
    let (mut s, _, id) = start(WAKE, 1, false);
    assert!(s.st.object(id).tapped);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.object(id).tapped);
    for yes in [true, false] {
        let (mut s, _, id) = start(WAKE, 2, false);
        s.pass_all();
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        for game in [&mut s, &mut copy] {
            pay(game, yes);
            assert_eq!(game.st.object(id).tapped, !yes);
        }
        assert_eq!(s.st.state_hash(), copy.st.state_hash());
    }
}

#[test]
fn cr_603_3a_removing_the_aura_or_changing_control_does_not_move_the_choice() {
    for take in [true, false] {
        let (mut s, aura, host) = start(WAKE, 2, false);
        s.pass();
        if take {
            s.cast("Test Claim").target_object(host).pay().pass_all();
            assert_eq!(chars(&s.st, host).controller, A);
        } else {
            s.cast("Test Float").target_object(aura).pay().pass_all();
            assert!(s.find(A, Hand, NAME).is_some());
        }
        s.pass_all();
        pay(&mut s, true);
        assert!(!s.st.object(host).tapped);
    }
}

#[test]
fn cr_122_1d_paid_untap_still_honors_stun_counters() {
    let (mut s, _, host) = start(WAKE, 2, true);
    assert_eq!(s.st.object(host).counters_of(CounterKind::STUN), 1);
    s.pass_all();
    pay(&mut s, true);
    assert!(s.st.object(host).tapped);
    assert_eq!(s.st.object(host).counters_of(CounterKind::STUN), 0);
}

#[test]
fn cr_503_1_other_instructions_see_the_same_step_player_or_permanent() {
    for (effect, life, counters) in [
        (
            "DB$ LoseLife | Defined$ TriggeredPlayer | LifeAmount$ 2",
            38,
            0,
        ),
        (
            "DB$ DealDamage | Defined$ TriggeredPlayer | NumDmg$ 1",
            39,
            0,
        ),
        (
            "DB$ PutCounter | Defined$ Enchanted | CounterType$ M1M1 | CounterNum$ 1",
            40,
            1,
        ),
    ] {
        let card = WAKE
            .replace("OptionalDecider$ EnchantedController | ", "")
            .replace("AB$ Untap | Cost$ 1 B | Defined$ Enchanted", effect);
        let (mut s, _, host) = start(&card, 0, false);
        s.pass_all();
        assert_eq!(s.st.player(A).life, 40);
        assert_eq!(s.st.player(B).life, life);
        assert_eq!(
            s.st.object(host).counters_of(CounterKind::MinusOne),
            counters
        );
    }
}

#[test]
fn reject_missing_aura_wrong_step_and_cost_not_payable_by_another_player() {
    for bad in [
        WAKE.replace("Enchantment Aura\nK:Enchant:Creature", "Enchantment"),
        WAKE.replace("Phase$ Upkeep", "Phase$ End of Turn"),
        WAKE.replace("1 B", "Sac<1/CARDNAME>"),
        WAKE.replace(
            "OptionalDecider$ EnchantedController",
            "OptionalDecider$ Opponent",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_701_21a_only_the_upkeep_player_can_sacrifice_that_creature() {
    let card=WAKE.replace("OptionalDecider$ EnchantedController | ","").replace("AB$ Untap | Cost$ 1 B | Defined$ Enchanted","DB$ SacrificeAll | Defined$ Enchanted | UnlessPayer$ EnchantedController | UnlessCost$ 2");
    for take in [false, true] {
        let (mut s, _, host) = start(&card, 2, false);
        if take {
            s.pass()
                .cast("Test Claim")
                .target_object(host)
                .pay()
                .pass_all();
        }
        s.pass_all();
        pay(&mut s, false);
        assert_eq!(s.st.objects.contains_key(&host), take);
    }
}
