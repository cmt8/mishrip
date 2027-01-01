//! D-2232. See docs/rules-notes/d2232-hand-graveyard-life.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const HOST:&str="Name:Test Brass Scout
ManaCost:3
Types:Creature Scout
PT:2/3
T:Mode$ Attacks | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Offer | OptionalDecider$ You
SVar:Offer:DB$ Play | ValidZone$ Hand,Graveyard | Valid$ Artifact.YouOwn | ValidSA$ Spell | Controller$ You | Optional$ True | Amount$ 1 | PlayCost$ PayLife<ConvertedManaCost>
Oracle:Text.";
const STONE: &str = "Name:Test Brass Stone
ManaCost:3
Types:Artifact
S:Mode$ AlternativeCost | ValidSA$ Spell.Self | EffectZone$ All | Cost$ 0
Oracle:Text.";
const FOX: &str = "Name:Test Brass Fox
ManaCost:2 U
Types:Artifact Creature Fox
PT:2/1
K:Kicker:U
K:etbCounter:P1P1:2:CheckSVar$ Paid:Text.
SVar:Paid:Count$Kicked.1.0
Oracle:Text.";
const ALTAR: &str = "Name:Test Brass Altar
ManaCost:X G
Types:Artifact
Oracle:";
const BLOCK: &str = "Name:Test Brass Barrier
ManaCost:1
Types:Enchantment
S:Mode$ CantLoseLife | ValidPlayer$ Opponent
Oracle:Text.";
const DUE: &str = "Name:Test Brass Cat
ManaCost:4
Types:Artifact Creature Cat
PT:3/2
A:SP$ PermanentCreature | Cost$ 4 Discard<1/Card>
Oracle:An extra card must be discarded.";
const MODAL: &str = "Name:Test Brass Grove
ManaCost:G
Types:Creature Plant
PT:0/3
AlternateMode:Modal
Oracle:

ALTERNATE

Name:Test Brass Lantern
ManaCost:3 U
Types:Artifact
Oracle:";
const OTHER: &str = "Name:Test Moss Cat
ManaCost:1
Types:Creature Cat
PT:1/2
Oracle:";
fn scene() -> Scenario {
    assert_eq!(forge_test_blockers(HOST), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[HOST, STONE, FOX, ALTAR, BLOCK, OTHER, DUE, MODAL], &[]),
        2232,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Battlefield, "Test Brass Scout");
    sc
}
fn attack(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    let attacker = s.find(A, Battlefield, "Test Brass Scout").unwrap();
    let text = rules_text(s.st.card_def(attacker)).join(" ");
    assert!(
        text.contains("from your hand or graveyard")
            && text.contains("paying life equal to its mana value"),
        "{text}"
    );
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: B,
        }
    });
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
    s.pass_all();
    s
}
fn offered(s: &Script) -> Vec<ObjectId> {
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: false, .. }));
    s.options()
        .iter()
        .map(|o| match o {
            OptionDesc::CastWith { card, .. } => *card,
            other => panic!("unexpected price {other:?}"),
        })
        .collect()
}

#[test]
fn cr_118_9a_only_the_prescribed_price_and_one_spell_from_either_zone() {
    for grave in [false, true] {
        let mut sc = scene();
        sc.cards(A, Battlefield, &["Forest"; 4]);
        let hand = sc.card(A, Hand, "Test Brass Stone");
        let yard = sc.card(A, Graveyard, "Test Brass Stone");
        sc.card(A, Hand, "Test Moss Cat");
        sc.card(A, Graveyard, "Test Moss Cat");
        sc.card(A, Exile, "Test Brass Stone");
        sc.card(B, Graveyard, "Test Brass Stone");
        let mut s = attack(sc);
        assert_eq!(offered(&s), [hand, yard]);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.respond(Response::Pick(vec![usize::from(grave)]));
            assert_eq!(g.st.player(A).life, 37);
            assert_eq!(g.st.stack.len(), 1);
            assert_eq!(g.kind(), ChoiceKind::Priority);
            g.pass_all();
            let stone = g.find(A, Battlefield, "Test Brass Stone").unwrap();
            assert_eq!(g.st.object(stone).spent_to_cast.total(), 0);
            assert_eq!(g.find(A, Hand, "Test Brass Stone").is_some(), grave);
            assert_eq!(g.find(A, Graveyard, "Test Brass Stone").is_some(), !grave);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn cr_107_3b_x_must_be_zero_even_with_mana_available() {
    let mut sc = scene();
    sc.cards(A, Battlefield, &["Forest"; 4]);
    let altar = sc.card(A, Graveyard, "Test Brass Altar");
    let mut s = attack(sc);
    assert_eq!(offered(&s), [altar]);
    s.cast_with("Test Brass Altar");
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.stack.last().unwrap().x, 0);
    assert_eq!(s.st.player(A).life, 39);
}

#[test]
fn cr_118_9d_kicker_is_a_separate_mana_payment() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Island");
    let fox = sc.card(A, Hand, "Test Brass Fox");
    let mut s = attack(sc);
    assert_eq!(offered(&s), [fox]);
    s.cast_with("Test Brass Fox")
        .pick("kick", |_, o| matches!(o, OptionDesc::PayCost { .. }))
        .pay()
        .pass_all();
    let fox = s.find(A, Battlefield, "Test Brass Fox").unwrap();
    assert_eq!(s.st.player(A).life, 37);
    assert_eq!(s.st.object(fox).spent_to_cast.total(), 1);
    assert_eq!(s.st.object(fox).counters_of(CounterKind::PlusOne), 2);
}

#[test]
fn cr_119_4_insufficient_or_prohibited_life_never_offers_a_substitute_price() {
    for (life, lock) in [(2, false), (40, true)] {
        let mut sc = scene();
        sc.life(A, life);
        if lock {
            sc.card(B, Battlefield, "Test Brass Barrier");
        }
        sc.cards(A, Battlefield, &["Forest"; 4]);
        sc.card(A, Hand, "Test Brass Stone");
        sc.card(A, Graveyard, "Test Brass Stone");
        let mut s = attack(sc);
        assert!(offered(&s).is_empty());
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 0 });
        s.respond(Response::Pick(vec![]));
        assert_eq!(s.st.player(A).life, life);
    }
}

#[test]
fn declining_the_offer_keeps_the_card_and_life() {
    let mut sc = scene();
    let stone = sc.card(A, Hand, "Test Brass Stone");
    let mut s = attack(sc);
    assert_eq!(offered(&s), [stone]);
    s.respond(Response::Pick(vec![]));
    assert_eq!(s.st.player(A).life, 40);
    assert_eq!(s.find(A, Hand, "Test Brass Stone"), Some(stone));
    assert_eq!(s.kind(), ChoiceKind::Priority);
}
#[test]
fn mismatched_zones_prices_and_limits_remain_blocked() {
    for bad in [
        HOST.replace("Hand,Graveyard", "Graveyard,Exile"),
        HOST.replace("ConvertedManaCost", "3"),
        HOST.replace("Amount$ 1", "Amount$ 2"),
        HOST.replace("Artifact.YouOwn", "Artifact.OppOwn"),
        HOST.replace("Optional$ True", "Optional$ False"),
        HOST.replace("Controller$ You", "Controller$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_601_3e_check_type_and_price_on_the_selected_modal_face() {
    let mut sc = scene();
    let modal = sc.card(A, Hand, "Test Brass Grove");
    let mut s = attack(sc);
    assert_eq!(offered(&s), [modal]);
    assert!(matches!(
        s.options(),
        [OptionDesc::CastWith { face: 1, .. }]
    ));
    s.cast_with("Test Brass Lantern").pass_all();
    assert_eq!(s.st.player(A).life, 36);
    assert!(s.find(A, Battlefield, "Test Brass Lantern").is_some());
}

#[test]
fn cr_118_9d_a_mandatory_discard_must_still_be_paid() {
    for spare in [false, true] {
        let mut sc = scene();
        let cat = sc.card(A, Hand, "Test Brass Cat");
        if spare {
            sc.card(A, Hand, "Test Moss Cat");
        }
        let mut s = attack(sc);
        if spare {
            assert_eq!(offered(&s), [cat]);
            s.cast_with("Test Brass Cat")
                .respond(Response::Pick(vec![0]))
                .pass_all();
            assert_eq!(s.st.player(A).life, 36);
            assert!(s.find(A, Graveyard, "Test Moss Cat").is_some());
            assert!(s.find(A, Battlefield, "Test Brass Cat").is_some());
        } else {
            assert!(offered(&s).is_empty());
        }
    }
}
