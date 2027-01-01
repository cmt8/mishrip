//! D-2037. Cost offers continue in turn order after the spell leaves the stack.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Frost Call";
const OFFER: &str = "Name:Test Frost Call\nManaCost:0\nTypes:Instant\n\
T:Mode$ SpellCast | ValidCard$ Card.Self | Execute$ Offer | TriggerDescription$ Text.\n\
SVar:Offer:DB$ Counter | Defined$ TriggeredSpellAbility | UnlessPayer$ Player | UnlessCost$ LifeTotalHalfUp | UnlessSwitched$ True\n\
A:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const DENY: &str = "Name:Test Winter Gust\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const LOCK: &str = "Name:Test Frozen Hour\nManaCost:3\nTypes:Artifact\nR:Event$ Counter | ValidSA$ Spell,Activated,Triggered | Layer$ CantHappen | ActiveZones$ Battlefield | Description$ Text.\nOracle:Spells and abilities can't be countered.";
const LOW: &str = "Name:Test Cold Sun\nManaCost:2\nTypes:Enchantment\nR:Event$ GameLoss | ActiveZones$ Battlefield | ValidPlayer$ You | Layer$ CantHappen | ValidLoseReason$ LifeReachedZero | Description$ Text.\nOracle:Text.";
const LIFE: &str = "Name:Test Quiet Pond\nManaCost:3\nTypes:Artifact\nS:Mode$ CantChangeLife | ValidPlayer$ You | Description$ Text.\nOracle:Text.";
const PROTECT: &str = "Name:Test Ice Haven\nManaCost:3\nTypes:Enchantment\nS:Mode$ CantSacrifice | ValidCard$ Card.YouCtrl | ValidCause$ SpellAbility.OppCtrl | ForCost$ False | Description$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Fur Coat\nManaCost:2\nTypes:Creature Fox\nPT:1/1\nOracle:";

fn scene(price: &str) -> Scenario {
    let spell = OFFER.replace("LifeTotalHalfUp", price);
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[&spell, DENY, LOCK, LOW, LIFE, PROTECT, FOX], &[]),
        2037,
    );
    for p in [A, B, C] {
        sc.library(p, "Island", 6);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(B, Hand, NAME);
    sc
}

fn start(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.pass().cast(NAME).pass_all();
    s
}

fn price(s: &Script, p: PlayerId, n: u32) {
    assert_eq!(s.who(), p);
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    assert!(s.has(|_, o| matches!(o,OptionDesc::PayCost{cost} if cost.life==n)));
}

fn pay(s: &mut Script) {
    s.pick("pay", |_, o| {
        matches!(o, OptionDesc::PayCost { .. } | OptionDesc::Accept)
    });
}

fn skip(s: &mut Script) {
    s.pick("decline", |_, o| *o == OptionDesc::Decline);
}

#[test]
fn active_player_first_even_when_another_player_cast_it() {
    let mut sc = scene("LifeTotalHalfUp");
    sc.life(A, 7);
    sc.life(B, 18);
    sc.life(C, 1);
    let mut s = start(sc);
    let card = s.st.stack[0].id;
    let text = rules_text(s.st.card_def(card)).join(" ");
    assert!(
        text.contains("any player may pay half their life, rounded up")
            && text.contains("counter this spell"),
        "{text}"
    );
    price(&s, A, 4);
    pay(&mut s);
    assert_eq!(s.st.player(A).life, 3);
    assert!(s.find(B, Graveyard, NAME).is_some());
    price(&s, B, 9);
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    pay(&mut s);
    assert_eq!(s.st.player(B).life, 9);
    price(&s, C, 1);
    pay(&mut s);
    assert!(s.st.player(C).has_lost);
    assert!(s.st.stack.is_empty());
}

#[test]
fn declining_or_being_unable_to_pay_leaves_the_spell_to_resolve() {
    let mut sc = scene("PayLife<4>");
    sc.life(A, 3);
    sc.card(B, Battlefield, "Test Quiet Pond");
    let mut s = start(sc);
    price(&s, C, 4);
    skip(&mut s);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(B).life, 40);
    assert!(s.st.stack.is_empty());
}

#[test]
fn payment_is_kept_even_if_the_spell_cannot_be_countered() {
    let mut sc = scene("PayLife<2>");
    sc.card(A, Battlefield, "Test Frozen Hour");
    let mut s = start(sc);
    skip(&mut s);
    pay(&mut s);
    skip(&mut s);
    assert_eq!(s.st.player(B).life, 38);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(B).life, 41);
}

#[test]
fn a_spell_already_countered_still_leaves_the_offers() {
    let mut sc = scene("PayLife<2>");
    sc.card(A, Hand, "Test Winter Gust");
    let mut s = Script::new(sc.build());
    s.pass().cast(NAME);
    for _ in 0..2 {
        if s.who() == A {
            break;
        }
        s.pass();
    }
    assert_eq!(s.who(), A);
    s.cast("Test Winter Gust").target(NAME).pass_all();
    assert!(s.find(B, Graveyard, NAME).is_some());
    s.pass_all();
    price(&s, A, 2);
    pay(&mut s);
    skip(&mut s);
    skip(&mut s);
    assert_eq!(s.st.player(A).life, 38);
}

#[test]
fn paying_zero_life_is_possible() {
    let mut sc = scene("LifeTotalHalfUp");
    sc.life(A, 0);
    sc.cards(A, Battlefield, &["Test Cold Sun", "Test Quiet Pond"]);
    let mut s = start(sc);
    assert_eq!(s.who(), A);
    pay(&mut s);
    skip(&mut s);
    skip(&mut s);
    assert_eq!(s.st.player(A).life, 0);
    assert!(s.find(B, Graveyard, NAME).is_some());
}

#[test]
fn sacrifice_restrictions_follow_the_controller_of_the_trigger() {
    let mut sc = scene("Sac<1/Creature>");
    sc.card(A, Battlefield, "Test Ice Haven");
    sc.card(B, Battlefield, "Test Ice Haven");
    for p in [A, B, C] {
        sc.card(p, Battlefield, "Test Fur Coat");
    }
    let mut s = start(sc);
    assert_eq!(s.who(), B);
    s.respond(Response::Pick(vec![0]));
    assert!(s.find(B, Graveyard, NAME).is_some());
    assert!(s.find(B, Graveyard, "Test Fur Coat").is_some());
    assert_eq!(s.who(), C);
    s.respond(Response::Pick(vec![]));
    assert!(s.find(C, Battlefield, "Test Fur Coat").is_some());
    assert!(s.find(A, Battlefield, "Test Fur Coat").is_some());
}

#[test]
fn later_players_can_discard_too() {
    let mut sc = scene("Discard<2/Card>");
    for p in [A, C] {
        sc.cards(p, Hand, &["Island"; 3]);
    }
    let mut s = start(sc);
    for player in [A, C] {
        assert_eq!(s.who(), player);
        pay(&mut s);
        assert_eq!(s.kind(), ChoiceKind::Discard);
        s.respond(Response::Pick(vec![0, 1])).keep_graveyard_order();
        assert_eq!(s.st.zones.hands[player.index()].len(), 1);
        assert!(s.find(B, Graveyard, NAME).is_some());
    }
}

#[test]
fn only_self_cast_triggers_offer_these_payments() {
    for bad in [
        OFFER.replace("Card.Self", "Card"),
        OFFER.replace("Player |", "Opponent |"),
        OFFER.replace("True", "False"),
        OFFER.replace("LifeTotalHalfUp", "LifeTotalHalfDown"),
        OFFER.replace("LifeTotalHalfUp", "Sac<1/Artifact>"),
        OFFER.replace("LifeTotalHalfUp", "Discard<1/Random>"),
        OFFER.replace("LifeTotalHalfUp", "PayLife<1> PayEnergy<1>"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
