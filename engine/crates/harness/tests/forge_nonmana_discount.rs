//! D-1225. See docs/rules-notes/d1225-nonmana-activations.md.
use card_model::{deck::CompanionRequirement, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, step, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Silver Guide";
const GUIDE: &str = "Name:Test Silver Guide\nManaCost:1 U\nTypes:Legendary Creature Bird\nPT:1/3\n\
K:Companion:Permanent.hasAbility Activated,Instant,Sorcery:Text.\n\
S:Mode$ ReduceCost | Activator$ You | ValidSpell$ Activated.!ManaAbility | ValidCard$ Card | Amount$ 2 | MinMana$ 1 | Description$ Text.\n\
A:AB$ Tap | Cost$ 1 T | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const CYCLE: &str = "Name:Test Wheel Bell\nManaCost:1\nTypes:Artifact\nK:Cycling:3\nOracle:Text.";
const RELIC: &str = "Name:Test Deep Bell\nManaCost:3\nTypes:Artifact\nA:AB$ GainLife | Cost$ 3 ExileFromGrave<1/CARDNAME> | ActivationZone$ Graveyard | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const WELL: &str = "Name:Test Loud Bell\nManaCost:1\nTypes:Artifact\nA:AB$ GainLife | Cost$ X T | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const LENS: &str = "Name:Test Heavy Lens\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ 3 T | Produced$ U R | SpellDescription$ Text.\nOracle:Text.";
const RING: &str = "Name:Test Blue Ring\nManaCost:U R\nTypes:Artifact\nOracle:Text.";
fn setup(mana: usize, extra: &[&str]) -> Scenario {
    let mut cards = vec![GUIDE, CYCLE, RELIC, WELL, LENS, RING];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        1225,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.cards(A, Battlefield, &vec!["Island"; mana]);
    sc
}
fn offered(s: &Script, card: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==card))
}

#[test]
fn hand_and_graveyard_activations_check_the_activator() {
    for who in [A, B] {
        for cycle in [false, true] {
            let mut sc = setup(1, &[]);
            let source = sc.card(who, Battlefield, NAME);
            let wheel = sc.card(A, Hand, "Test Wheel Bell");
            let relic = sc.card(A, Graveyard, "Test Deep Bell");
            let mut s = Script::new(sc.build());
            let def = s.st.card_def(source);
            assert!(
                rules_text(def)
                    .join(" ")
                    .contains(CompanionRequirement::ActivatedPermanents.description())
            );
            let text = rules_text(def).join(" ");
            assert!(
                text.contains("Nonmana abilities you activate")
                    && text.contains("less than one mana"),
                "{text}"
            );
            assert_eq!(offered(&s, wheel), who == A);
            assert_eq!(offered(&s, relic), who == A);
            if who == A {
                if cycle {
                    s.activate("Test Wheel Bell").pay().pass_all();
                    assert!(s.find(A, Hand, "Forest").is_some());
                } else {
                    s.activate("Test Deep Bell").pay().pass_all();
                    assert!(s.find(A, Exile, "Test Deep Bell").is_some());
                    assert_eq!(s.st.player(A).life, 42);
                }
            }
        }
    }
}

#[test]
fn the_one_mana_minimum_neither_taxes_zero_nor_erases_the_last_mana_of_x() {
    for (lands, max) in [(0, 0), (1, 3), (2, 4)] {
        let mut sc = setup(lands, &[]);
        let guide = sc.card(A, Battlefield, NAME);
        sc.card(A, Battlefield, "Test Loud Bell");
        let mut s = Script::new(sc.build());
        assert_eq!(offered(&s, guide), lands > 0);
        s.activate("Test Loud Bell");
        assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max });
        let hash = s.st.state_hash();
        assert!(step(&mut s.st, Response::Number(max + 1)).is_err());
        assert_eq!(s.st.state_hash(), hash);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut saved] {
            g.x(max).pay().pass_all();
            assert_eq!(g.st.player(A).life, 40 + max as i32);
        }
        assert_eq!(&s.events[mark..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn mana_abilities_keep_their_full_activation_price_during_planning_and_payment() {
    for n in 1..=3 {
        let mut sc = setup(n, &[]);
        sc.card(A, Battlefield, NAME);
        let lens = sc.card(A, Battlefield, "Test Heavy Lens");
        sc.card(A, Hand, "Test Blue Ring");
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Blue Ring"), n == 3);
        if n == 3 {
            s.cast("Test Blue Ring").pay().pass_all();
            assert!(s.st.object(lens).tapped);
            assert!(s.find(A, Battlefield, "Test Blue Ring").is_some());
        }
    }
}

#[test]
fn the_remaining_colored_symbol_counts_and_another_reduction_can_remove_the_last_generic() {
    let blue = "Name:Test Blue Bell\nManaCost:1\nTypes:Artifact\nA:AB$ GainLife | Cost$ 2 U T | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = setup(1, &[blue]);
    sc.cards(A, Battlefield, &[NAME, "Test Blue Bell"]);
    let mut s = Script::new(sc.build());
    s.activate("Test Blue Bell").pay().pass_all();
    assert_eq!(s.st.player(A).life, 43);

    let cut = "Name:Test Bell Stand\nManaCost:1\nTypes:Artifact\nS:Mode$ ReduceCost | ValidCard$ Card | ValidSpell$ Activated.Cycling | Activator$ You | Amount$ 1 | Description$ Text.\nOracle:Text.";
    for order in [[NAME, "Test Bell Stand"], ["Test Bell Stand", NAME]] {
        let mut sc = setup(0, &[cut]);
        sc.cards(A, Battlefield, &order);
        sc.card(A, Hand, "Test Wheel Bell");
        let mut s = Script::new(sc.build());
        s.activate("Test Wheel Bell").pay().pass_all();
        assert!(s.find(A, Hand, "Forest").is_some());
    }
}

#[test]
fn scope_guards_stay_strict() {
    for (from, to) in [
        ("Activated.!ManaAbility", "Activated.ManaAbility"),
        ("Activated.!ManaAbility", "Activated.!ManaAbility+Equip"),
        ("Activator$ You", "Activator$ Opponent"),
        ("ValidCard$ Card", "ValidCard$ Artifact"),
        ("MinMana$ 1", "MinMana$ 2"),
        ("MinMana$ 1", "MinMana$ 1 | AffectedZone$ Battlefield"),
        ("Amount$ 2", "Amount$ 0"),
    ] {
        let bad = GUIDE.replace(from, to);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
