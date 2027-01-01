//! D-959. See docs/rules-notes/d959-cleave.md.
use card_model::{AbilityDef, AltKind, describe::rules_text};
use engine_core::{
    GameConfig, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Blue Veto";
const CALL: &str = "Test Blue Greeting";
const COPY: &str = "Test Blue Repeat";
const VETO: &str = "Name:Test Blue Veto\nManaCost:0\nTypes:Instant\n\
 A:SP$ Counter | ValidTgts$ Card.!wasCastFromHand | TargetType$ Spell | SpellDescription$ Text.\n\
 A:SP$ Counter | ValidTgts$ Card | TargetType$ Spell | NonBasicSpell$ True | PrecostDesc$ Cleave | CostDesc$ {1}{U} | Cost$ 1 U | SpellDescription$ Text.\n\
 Oracle:Cleave {1}{U}\\nCounter target spell [not cast from a hand].";
const LIFE: &str = "Name:Test Blue Greeting\nManaCost:0\nTypes:Instant\nK:Flashback:0\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const AGAIN: &str = "Name:Test Blue Repeat\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const CLEAR: &str = "Name:Test Clearing Ash\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ DestroyAll | ValidCards$ Creature.cmcLE1 | SpellDescription$ Text.\n\
 A:SP$ DestroyAll | ValidCards$ Creature | Cost$ U | CostDesc$ {U} | NonBasicSpell$ True | PrecostDesc$ Cleave | SpellDescription$ Text.\n\
 Oracle:Cleave {U}\\nDestroy each creature [costing at most one].";
const TIDE: &str = "Name:Test Tidal Heat\nManaCost:0\nTypes:Instant\n\
 A:SP$ DealDamage | ValidTgts$ Creature | NumDmg$ Y | SubAbility$ Grow | SpellDescription$ Text.\n\
 SVar:Grow:DB$ GainLife | LifeAmount$ Y | Defined$ You\n\
 A:SP$ DealDamage | ValidTgts$ Creature | NumDmg$ X | SubAbility$ GrowByX | Cost$ X U | NonBasicSpell$ True | CostDesc$ {X}{U} | PrecostDesc$ Cleave | SpellDescription$ Text.\n\
 SVar:GrowByX:DB$ GainLife | LifeAmount$ X | Defined$ You\n\
 SVar:X:Count$xPaid\nSVar:Y:Count$Valid Creature.YouCtrl\nOracle:Cleave {X}{U}\\nText.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                VETO,
                TIDE,
                LIFE,
                AGAIN,
                CLEAR,
                "Name:Test Ink Stoat\nManaCost:1\nTypes:Creature Weasel\nPT:1/1\nOracle:",
                "Name:Test Ink Bear\nManaCost:3\nTypes:Creature Bear\nPT:3/3\nOracle:",
            ],
            &[],
        ),
        959,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
#[test]
fn cr_601_2b_choose_the_price_before_checking_targets_but_keep_printed_mana_value() {
    for islands in 1..=2 {
        let mut sc = setup();
        sc.card(A, Hand, CALL);
        let veto = sc.card(B, Hand, NAME);
        sc.cards(B, Battlefield, &vec!["Island"; islands]);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(veto)).join(" ");
        assert!(
            text.contains("Cleave {1}{U}")
                && text.contains("Counter target spell.")
                && text.contains("hand"),
            "{text}"
        );
        s.cast(CALL).pass();
        assert!(!s.can_cast(NAME));
        assert_eq!(s.can_cast_with(NAME), islands == 2);
        if islands == 2 {
            s.cast_with(NAME).target(CALL).pay();
            let spell = s.st.stack.last().unwrap();
            let AbilityDef::AlternativeCost(alt) = s.st.catalog.ability(spell.alt.unwrap()) else {
                panic!()
            };
            assert!(matches!(alt.kind, AltKind::Cleave(_)));
            assert_eq!(chars(&s.st, spell.id).mana_value(), 0);
            let mut save = Script::new(load_json(&save_json(&s.st)).unwrap());
            s.pass_all();
            save.pass_all();
            assert_eq!(s.st.state_hash(), save.st.state_hash());
            assert!(s.st.stack.is_empty() && s.find(A, Graveyard, CALL).is_some());
            assert_eq!(s.st.player(A).life, 40);
        }
    }
}
#[test]
fn cr_702_148_a_spell_cast_from_a_graveyard_is_legal_at_either_price() {
    let mut sc = setup();
    sc.card(A, Graveyard, CALL);
    sc.card(B, Hand, NAME);
    sc.cards(B, Battlefield, &["Island"; 2]);
    let mut s = Script::new(sc.build());
    s.cast_with(CALL).pass();
    assert!(s.can_cast(NAME) && s.can_cast_with(NAME));
    s.cast(NAME).target(CALL).pass_all();
    assert!(s.find(A, Exile, CALL).is_some() && s.st.stack.is_empty());
    assert_eq!(s.st.player(A).life, 40);
}
#[test]
fn cr_707_10_a_copy_of_a_spell_from_hand_was_not_cast() {
    let mut sc = setup();
    sc.cards(A, Hand, &[CALL, COPY, NAME]);
    let mut s = Script::new(sc.build());
    s.cast(CALL).cast(COPY).target(CALL).pass_all();
    assert_eq!(s.st.stack.len(), 2);
    let original = s.st.stack[0].id;
    let copy = s.st.stack[1].id;
    s.cast(NAME);
    assert_eq!(s.options().len(), 1);
    s.target_object(copy).pass_all();
    assert_eq!(s.st.stack[0].id, original);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 42);
}
#[test]
fn cr_707_10_a_copy_keeps_the_cleaved_target_instruction() {
    let mut sc = setup();
    sc.cards(A, Hand, &[CALL, COPY, NAME]);
    sc.cards(A, Battlefield, &["Island"; 2]);
    let mut s = Script::new(sc.build());
    s.cast(CALL)
        .cast_with(NAME)
        .target(CALL)
        .pay()
        .cast(COPY)
        .target(NAME)
        .pass_all();
    assert_eq!(s.st.stack.len(), 3);
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.find(A, Graveyard, CALL).is_some());
    s.pass_all();
    assert_eq!(s.st.player(A).life, 40);
}
#[test]
fn cr_702_148b_changed_instructions_also_apply_to_untargeted_effects() {
    for cleaved in [false, true] {
        let mut sc = setup();
        sc.card(A, Hand, "Test Clearing Ash");
        sc.card(A, Battlefield, "Island");
        sc.cards(B, Battlefield, &["Test Ink Stoat", "Test Ink Bear"]);
        let mut s = Script::new(sc.build());
        if cleaved {
            s.cast_with("Test Clearing Ash").pay();
        } else {
            s.cast("Test Clearing Ash");
        }
        s.pass_all();
        assert!(s.find(B, Graveyard, "Test Ink Stoat").is_some());
        assert_eq!(s.find(B, Graveyard, "Test Ink Bear").is_some(), cleaved);
    }
}
#[test]
fn cr_107_3a_only_a_cleave_price_with_x_uses_the_announcement() {
    for cleave in [false, true] {
        let mut sc = setup();
        sc.card(A, Hand, "Test Tidal Heat");
        sc.card(A, Battlefield, "Test Ink Stoat");
        sc.card(B, Battlefield, "Test Ink Bear");
        sc.cards(A, Battlefield, &["Island"; 4]);
        let mut s = Script::new(sc.build());
        if cleave {
            s.cast_with("Test Tidal Heat")
                .x(3)
                .target("Test Ink Bear")
                .pay();
        } else {
            s.cast("Test Tidal Heat").target("Test Ink Bear");
        }
        assert_eq!(chars(&s.st, s.st.stack[0].id).mana_value(), 0);
        s.pass_all();
        assert_eq!(s.st.player(A).life, if cleave { 43 } else { 41 });
        assert_eq!(s.find(B, Graveyard, "Test Ink Bear").is_some(), cleave);
    }
}

#[test]
fn require_an_explicit_alternative_with_matching_price_and_fully_supported_body() {
    for bad in [
        VETO.replace("NonBasicSpell$ True", "NonBasicSpell$ False"),
        VETO.replace("PrecostDesc$ Cleave", "PrecostDesc$ Different"),
        VETO.replace("Cost$ 1 U", "Cost$ 2 U"),
        VETO.replace("CostDesc$ {1}{U}", "CostDesc$ {1}{R}"),
        VETO.replace("Cleave {1}{U}", "Cleave {2}{U}"),
        VETO.replace("Card.!wasCastFromHand", "Card"),
        VETO.replace(
            "TargetType$ Spell | NonBasicSpell",
            "Other$ True | TargetType$ Spell | NonBasicSpell",
        ),
        VETO.replace("Cost$ 1 U", "Cost$ 1 U PayLife<1>"),
        VETO.replace(
            "Counter | ValidTgts$ Card |",
            "Destroy | ValidTgts$ Creature |",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
