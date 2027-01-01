//! D-2711. Optional tap on entry, followed either by a reflexive trigger
//! or a conditional instruction in the same resolution.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CART: &str = "Test Salt Cart";
const FOX: &str = "Test Salt Fox";
const BIRD: &str = "Test Salt Bird";
const WARD: &str = "Test Salt Ward";
const CART_SCRIPT: &str = "Name:Test Salt Cart\nManaCost:0\nTypes:Artifact Vehicle\nPT:3/2\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Tap | TriggerDescription$ Text.\n\
SVar:Tap:AB$ ImmediateTrigger | Cost$ tapXType<1/Card.Self/CARDNAME> | Execute$ Break | TriggerDescription$ Text.\n\
SVar:Break:DB$ Destroy | ValidTgts$ Creature.powerLE4\n\
A:AB$ AnimateAll | Cost$ 1 | ValidCards$ Permanent.OppCtrl | RemoveKeywords$ Hexproof & Indestructible | SpellDescription$ Text.\n\
K:Crew:2\nOracle:Text.\\nCrew 2";
const FOX_SCRIPT: &str = "Name:Test Salt Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/2\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Tap | TriggerDescription$ Text.\n\
SVar:Tap:AB$ ImmediateTrigger | Cost$ tapXType<1/Card.Self/CARDNAME> | Execute$ Shield | TriggerDescription$ Text.\n\
SVar:Shield:DB$ Pump | ValidTgts$ Creature.Other+!attacking+YouCtrl | KW$ Indestructible\nOracle:Choose another target creature you control.";
const BIRD_SCRIPT: &str = "Name:Test Salt Bird\nManaCost:0\nTypes:Creature Bird\nPT:1/2\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Tap | TriggerDescription$ Text.\n\
SVar:Tap:AB$ Proliferate | Cost$ tapXType<1/Card.Self/CARDNAME>\nOracle:Text.";
const WARD_SCRIPT: &str = "Name:Test Salt Ward\nManaCost:0\nTypes:Creature Zombie\nPT:1/1\nK:Flash\nK:Hexproof\nK:Indestructible\nOracle:Flash, hexproof, indestructible";
const STAG: &str = "Name:Test Salt Stag\nManaCost:0\nTypes:Creature Elk\nPT:4/3\nOracle:";
const BIG: &str = "Name:Test Salt Ox\nManaCost:1\nTypes:Creature Ox\nPT:5/4\nOracle:";
const GROW: &str = "Name:Test Salt Burst\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ +1 | NumDef$ +1 | SpellDescription$ Text.\nOracle:Text.";
const DAMAGE: &str = "Name:Test Salt Shower\nManaCost:0\nTypes:Instant\nA:SP$ DamageAll | ValidCards$ Creature | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const TAP: &str = "Name:Test Salt Chill\nManaCost:0\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Salt Wave\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Artifact | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const STEAL: &str = "Name:Test Salt Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                CART_SCRIPT,
                FOX_SCRIPT,
                BIRD_SCRIPT,
                WARD_SCRIPT,
                STAG,
                BIG,
                GROW,
                DAMAGE,
                TAP,
                BOUNCE,
                STEAL,
            ],
            &[],
        ),
        2711,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 7);
    }
    sc.cards(A, Hand, &[CART, FOX, BIRD]);
    sc
}

fn enter(s: &mut Script, name: &str) -> ObjectId {
    s.cast(name).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    s.find(A, Battlefield, name).unwrap()
}

fn offer(s: &mut Script, yes: bool) {
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    assert_eq!(s.who(), A);
    s.pick("tap the source", |_, o| {
        *o == if yes {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        }
    });
}

#[test]
fn optional_tap_precedes_targeting_and_power_is_rechecked_at_resolution() {
    for answer in ["decline", "destroy", "grow", "steal"] {
        let mut sc = scene();
        let victim = sc.card(B, Battlefield, "Test Salt Stag");
        sc.card(B, Battlefield, "Test Salt Ox");
        sc.cards(B, Hand, &["Test Salt Burst", "Test Salt Theft"]);
        let mut s = Script::new(sc.build());
        let cart = enter(&mut s, CART);
        assert!(
            rules_text(s.st.card_def(cart))
                .join(" ")
                .contains("When you do")
        );
        if answer == "steal" {
            s.pass()
                .cast("Test Salt Theft")
                .target_object(cart)
                .pass_all();
            assert_eq!(chars(&s.st, cart).controller, B);
        }
        offer(&mut s, answer != "decline");
        if answer == "decline" {
            assert!(!s.st.object(cart).tapped && s.st.stack.is_empty());
            continue;
        }
        assert!(s.st.object(cart).tapped);
        assert_eq!(s.who(), A);
        assert_eq!(s.options().len(), 1);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.target_object(victim);
            assert_eq!(g.st.stack.len(), 1);
            if answer == "grow" {
                g.pass()
                    .cast("Test Salt Burst")
                    .target_object(victim)
                    .pass_all();
            }
            g.pass_all();
            assert_eq!(g.st.still_there(victim), answer == "grow");
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn tap_is_available_without_a_legal_target_but_requires_an_untapped_live_source() {
    for reply in [None, Some("Test Salt Chill"), Some("Test Salt Wave")] {
        let mut sc = scene();
        if let Some(name) = reply {
            sc.card(A, Hand, name);
        }
        let mut s = Script::new(sc.build());
        let cart = enter(&mut s, CART);
        if let Some(name) = reply {
            s.cast(name).target_object(cart).pass_all().pass_all();
            assert_eq!(s.kind(), ChoiceKind::Priority);
        } else {
            offer(&mut s, true);
            assert!(s.st.object(cart).tapped);
        }
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn new_creature_can_tap_and_only_another_controlled_nonattacker_can_gain_protection() {
    let mut sc = scene();
    let stag = sc.card(A, Battlefield, "Test Salt Stag");
    sc.card(B, Battlefield, "Test Salt Ox");
    let mut s = Script::new(sc.build());
    let fox = enter(&mut s, FOX);
    assert!(s.st.object(fox).summoning_sick);
    offer(&mut s, true);
    assert!(s.st.object(fox).tapped);
    assert_eq!(s.options().len(), 1);
    s.target_object(stag).pass_all();
    assert!(chars(&s.st, stag).has(Keyword::Indestructible));
}
#[test]
fn conditional_proliferation_happens_in_the_same_resolution() {
    let mut sc = scene();
    let stag = sc.card(A, Battlefield, "Test Salt Stag");
    sc.counters(stag, CounterKind::PlusOne, 1);
    let mut s = Script::new(sc.build());
    let bird = enter(&mut s, BIRD);
    offer(&mut s, true);
    assert!(s.st.object(bird).tapped);
    assert_eq!(s.kind(), ChoiceKind::Proliferate);
    s.pick("more", |_, o| *o == OptionDesc::Card { card: stag });
    assert_eq!(s.st.object(stag).counters_of(CounterKind::PlusOne), 2);
    assert!(s.st.stack.is_empty());
}
#[test]
fn removing_protection_exposes_marked_damage_and_leaves_later_entrants_alone() {
    let mut sc = scene();
    sc.card(A, Battlefield, CART);
    sc.card(A, Battlefield, "Island");
    sc.card(A, Hand, "Test Salt Shower");
    let old = sc.card(B, Battlefield, WARD);
    let second = sc.card(B, Battlefield, WARD);
    sc.counters(second, CounterKind::PlusOne, 1);
    sc.card(B, Hand, WARD);
    let mut s = Script::new(sc.build());
    s.cast("Test Salt Shower").pass_all();
    assert!(s.st.still_there(old));
    s.activate(CART).pay().pass_all();
    assert!(!s.st.still_there(old));
    assert!(!chars(&s.st, second).has(Keyword::Indestructible));
    assert!(!chars(&s.st, second).has(Keyword::Hexproof));
    s.pass().cast(WARD).pass_all();
    let new =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|&id| id != second && s.st.card_def(id).name == WARD)
            .unwrap();
    assert!(chars(&s.st, new).has(Keyword::Hexproof));
    assert!(chars(&s.st, new).has(Keyword::Indestructible));
}
#[test]
fn reject_other_sources_tap_counts_and_mixed_prices() {
    for bad in [
        CART_SCRIPT.replace("1/Card.Self", "2/Card.Self"),
        CART_SCRIPT.replace("1/Card.Self", "1/Card.Self+Bogus"),
        CART_SCRIPT.replace("Cost$ tapXType", "Cost$ 1 tapXType"),
        CART_SCRIPT.replace("Destination$ Battlefield", "Destination$ Graveyard"),
        CART_SCRIPT.replace("Execute$ Tap |", "OptionalDecider$ You | Execute$ Tap |"),
        BIRD_SCRIPT.replace("AB$ Proliferate", "AB$ Destroy | ValidTgts$ Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
