//! D-2712. A mandatory exile through the first nonland, followed by
//! an optional cast at an exclusive price during resolution.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const HOST: &str = "Name:Test Salt Raven\nManaCost:3 B\nTypes:Creature Bird\nPT:4/3\n\
K:Devoid\nK:Menace\n\
T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ Top | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Top:DB$ DigUntil | Defined$ TriggeredTarget | Valid$ Card.nonLand | FoundDestination$ Exile | RevealedDestination$ Exile | RememberFound$ True | SubAbility$ Offer\n\
SVar:Offer:DB$ Play | Defined$ Remembered | ValidZone$ Exile | Valid$ Card.nonLand+IsRemembered | ValidSA$ Spell | PlayCost$ PayLife<ConvertedManaCost> | Optional$ True | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Devoid, menace.";
const LIFT: &str = "Name:Test Salt Lift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const KEY: &str = "Name:Test Blue Key\nManaCost:3\nTypes:Artifact\nS:Mode$ AlternativeCost | ValidSA$ Spell.Self | EffectZone$ All | Cost$ 0\nOracle:Text.";
const MODAL: &str = "Name:Test Tall Door\nManaCost:4 U\nTypes:Artifact\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Short Door\nManaCost:1 B\nTypes:Creature Bat\nPT:1/1\nOracle:";
const DUE: &str = "Name:Test Paid Bat\nManaCost:2\nTypes:Creature Bat\nPT:2/1\nA:SP$ PermanentCreature | Cost$ 2 Discard<1/Card>\nOracle:Text.";
const X: &str = "Name:Test Red Key\nManaCost:X R\nTypes:Artifact\nOracle:";
const KICK: &str = "Name:Test Tall Fox\nManaCost:2 U\nTypes:Creature Fox\nPT:1/1\nK:Kicker:U\nK:etbCounter:P1P1:2:CheckSVar$ Paid:Text.\nSVar:Paid:Count$Kicked.1.0\nOracle:Text.";
const LOCK: &str = "Name:Test Life Gate\nManaCost:1\nTypes:Enchantment\nS:Mode$ CantLoseLife | ValidPlayer$ Opponent\nOracle:Text.";
const ZERO: &str = "Name:Test Green Key\nManaCost:0\nTypes:Artifact\nOracle:";

fn scene(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[HOST, LIFT, KEY, MODAL, DUE, X, KICK, LOCK, ZERO], &[]),
        2712,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B] {
        sc.library(p, "Swamp", 8);
    }
    sc.card(A, Battlefield, "Test Salt Raven");
    sc.card(C, Exile, "Test Tall Fox");
    sc.cards(C, Library, cards);
    sc
}
fn hit(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    let attacker = s.find(A, Battlefield, "Test Salt Raven").unwrap();
    let text = rules_text(s.st.card_def(attacker)).join(" ");
    assert!(
        text.contains("that player exiles") && text.contains("paying life equal"),
        "{text}"
    );
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: C,
        }
    });
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
    s.pass_all().pass_all();
    assert_eq!(s.st.player(C).life, 36);
    if s.find(A, Hand, "Test Salt Lift").is_some() {
        s.cast("Test Salt Lift").target_object(attacker).pass_all();
    }
    s.pass_all();
    for p in [A, B] {
        assert_eq!(s.st.zones.list(Library, p).len(), 8);
    }
    s
}

#[test]
fn only_the_first_nonland_can_be_cast_and_only_now_for_life() {
    let mut sc = scene(&["Test Red Key", "Test Blue Key", "Island", "Forest"]);
    sc.card(A, Hand, "Test Salt Lift");
    let mut s = hit(sc);
    assert_eq!(s.st.zones.list(Library, C).len(), 1);
    assert!(s.find(C, Library, "Test Red Key").is_some());
    let found = s.find(C, Exile, "Test Blue Key").unwrap();
    assert_eq!(s.st.zones.exile.len(), 4);
    assert_eq!(s.who(), A);
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: false, .. }));
    assert!(player_view(&s.st, C).decision.is_none());
    assert!(matches!(s.options(),[OptionDesc::CastWith {card, face:0,..}] if *card==found));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mut declined = Script::new(load_json(&save_json(&s.st)).unwrap());
    declined.respond(Response::Pick(vec![]));
    assert_eq!(declined.kind(), ChoiceKind::Priority);
    assert_eq!(declined.st.player(A).life, 40);
    assert_eq!(declined.find(C, Exile, "Test Blue Key"), Some(found));
    assert!(
        !declined
            .options()
            .iter()
            .any(|o| matches!(o,OptionDesc::CastWith{card,..} if *card==found))
    );
    for g in [&mut s, &mut saved] {
        g.cast_with("Test Blue Key");
        assert_eq!(g.st.player(A).life, 37);
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        let key = g.find(C, Battlefield, "Test Blue Key").unwrap();
        assert_eq!(g.st.object(key).controller, A);
        assert_eq!(g.st.object(key).spent_to_cast.total(), 0);
        assert_eq!(g.st.zones.exile.len(), 3);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn exhausted_library_or_impossible_price_produces_no_offer_or_further_exiles() {
    let empty = hit(scene(&["Forest", "Island"]));
    assert!(empty.st.zones.list(Library, C).is_empty());
    assert_eq!(empty.kind(), ChoiceKind::Priority);
    for (spell, life, lock) in [
        ("Test Paid Bat", 40, false),
        ("Test Blue Key", 2, false),
        ("Test Blue Key", 40, true),
    ] {
        let mut sc = scene(&["Test Red Key", spell]);
        sc.life(A, life);
        if lock {
            sc.card(C, Battlefield, "Test Life Gate");
        }
        let g = hit(sc);
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert_eq!(g.st.player(A).life, life);
        assert!(g.find(C, Library, "Test Red Key").is_some());
        assert!(g.find(C, Exile, spell).is_some());
    }
}

#[test]
fn pay_for_the_chosen_face_only() {
    for (life, choices) in [(4, 1), (40, 2)] {
        let mut sc = scene(&["Test Tall Door"]);
        sc.life(A, life);
        let mut s = hit(sc);
        assert_eq!(s.options().len(), choices);
        s.cast_with("Test Short Door").pass_all();
        assert_eq!(s.st.player(A).life, life - 2);
        assert!(s.find(C, Battlefield, "Test Short Door").is_some());
    }
}

#[test]
fn zero_life_is_payable_and_x_is_zero() {
    let mut sc = scene(&["Test Green Key"]);
    sc.card(C, Battlefield, "Test Life Gate");
    let mut s = hit(sc);
    s.cast_with("Test Green Key").pass_all();
    assert_eq!(s.st.player(A).life, 40);
    let mut x = hit(scene(&["Test Red Key"]));
    x.cast_with("Test Red Key");
    assert_eq!(x.st.stack.last().unwrap().x, 0);
    assert_eq!(x.st.player(A).life, 39);
}

#[test]
fn kicker_can_still_be_paid_in_mana() {
    let mut sc = scene(&["Test Tall Fox"]);
    sc.card(A, Battlefield, "Island");
    let mut s = hit(sc);
    s.cast_with("Test Tall Fox")
        .pick("kick", |_, o| matches!(o, OptionDesc::PayCost { .. }))
        .pay()
        .pass_all();
    let fox = s.find(C, Battlefield, "Test Tall Fox").unwrap();
    assert_eq!(s.st.object(fox).spent_to_cast.total(), 1);
    assert_eq!(s.st.object(fox).counters_of(CounterKind::PlusOne), 2);
    assert_eq!(s.st.player(A).life, 37);
}
#[test]
fn incorrect_origins_prices_and_memories_remain_blocked() {
    for bad in [
        HOST.replace("Defined$ TriggeredTarget", "Defined$ You"),
        HOST.replace("ValidZone$ Exile", "ValidZone$ Hand"),
        HOST.replace("ValidTarget$ Player", "ValidTarget$ Creature"),
        HOST.replace("PayLife<ConvertedManaCost>", "PayLife<3>"),
        HOST.replace("Optional$ True", "Optional$ False"),
        HOST.replace("ClearRemembered$ True", "ClearImprinted$ True"),
        HOST.replace(
            "RevealedDestination$ Exile",
            "RevealedDestination$ Graveyard",
        ),
        HOST.replace("Valid$ Card.nonLand+IsRemembered", "Valid$ Card.nonLand"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
