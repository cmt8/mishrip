//! D-1588. See docs/rules-notes/d1588-offering.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, mana::ManaType,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Furnace Djinn";
const GEM: &str = "Test Mine Gem";
const SPELL: &str = "Name:Test Furnace Djinn\nManaCost:2 R\nTypes:Creature Djinn\nPT:3/3\nK:Offering:Artifact\nOracle:Text.";
const STONE: &str = "Name:Test Mine Gem\nManaCost:2\nTypes:Artifact\nOracle:Text.";
const SAFE: &str = "Name:Test Stubborn Ore\nManaCost:4 R\nTypes:Artifact\n\
 S:Mode$ CantSacrifice | ValidCard$ Card.Self | Secondary$ True | Description$ Text.\nOracle:Text.";
const RAT: &str = "Name:Test Tunnel Scout\nManaCost:2 R\nTypes:Creature Rat\nPT:1/1\nOracle:";
const TAX: &str = "Name:Test Seal\nManaCost:1\nTypes:Artifact\nS:Mode$ RaiseCost | Type$ Spell | Activator$ Opponent | Amount$ 1\nOracle:Text.";
const STOP: &str = "Name:Test Dusk\nManaCost:2\nTypes:Enchantment\nS:Mode$ CantBeCast | ValidCard$ Card | Caster$ Opponent | OnlySorcerySpeed$ True | Description$ Text.\nOracle:Text.";
const GRANT: &str = "Name:Test Light\nManaCost:2\nTypes:Enchantment\nS:Mode$ CastWithFlash | ValidCard$ Card | ValidSA$ Spell | Caster$ You | Description$ Text.\nOracle:Text.";
const FONT: &str = "Name:Test Ember Font\nManaCost:3\nTypes:Enchantment\n\
 S:Mode$ OptionalCost | Activator$ You | ValidSA$ Spell | ValidCard$ Permanent.Red | Cost$ PayLife<2> | ReduceColor$ R | Description$ Text.\nOracle:Text.";

fn scene(active: PlayerId, spell: &str, stone: &str, items: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[spell, stone, SAFE, RAT, TAX, STOP, GRANT, FONT], &[]),
        1588,
    );
    sc.turn(active, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Swamp", 10);
    }
    sc.card(A, Hand, NAME);
    sc.cards(A, Battlefield, items);
    sc
}
fn offer(s: &mut Script, which: &str) {
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    assert!(player_view(&s.st, B).decision.is_none());
    s.pick(
        "offering",
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==which),
    );
}
fn cost(stone: &str) -> String {
    STONE.replace("ManaCost:2", &format!("ManaCost:{stone}"))
}

#[test]
fn the_timing_exception_requires_payment_and_never_overrides_a_prohibition() {
    for permit in [false, true] {
        let mut sc = scene(
            B,
            SPELL,
            STONE,
            &[
                "Mountain",
                "Forest",
                "Forest",
                "Test Stubborn Ore",
                "Test Tunnel Scout",
            ],
        );
        sc.card(B, Battlefield, GEM);
        if permit {
            sc.card(A, Battlefield, "Test Light");
        }
        let mut s = Script::new(sc.build());
        s.pass();
        assert_eq!(s.can_cast(NAME), permit);
        if permit {
            s.cast(NAME).pay();
            assert_eq!(s.kind(), ChoiceKind::Priority);
        }
    }
    for blocked in [false, true] {
        let mut sc = scene(B, SPELL, STONE, &["Mountain", "Forest", "Forest", GEM]);
        if blocked {
            sc.card(B, Battlefield, "Test Dusk");
        }
        let mut s = Script::new(sc.build());
        s.pass();
        assert_eq!(s.can_cast(NAME), !blocked);
        if !blocked {
            s.cast(NAME);
            assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
            offer(&mut s, GEM);
            s.pay().pass_all();
            assert!(s.find(A, Graveyard, GEM).is_some());
            assert!(s.find(A, Battlefield, NAME).is_some());
        }
    }
}

#[test]
fn ordinary_timing_allows_declining_and_a_subtype_can_be_required() {
    let mut s = Script::new(scene(A, SPELL, STONE, &["Mountain", "Forest", "Forest", GEM]).build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("Artifact offering") && text.contains("an artifact"),
        "{text}"
    );
    s.cast(NAME);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    s.respond(Response::Pick(vec![])).pay().pass_all();
    assert!(s.find(A, Battlefield, GEM).is_some());
    let rat = SPELL.replace("Offering:Artifact", "Offering:Rat");
    let mut s = Script::new(scene(A, &rat, &cost("2 R"), &[GEM, "Test Tunnel Scout"]).build());
    s.cast(NAME);
    assert_eq!(s.options().len(), 1);
    offer(&mut s, "Test Tunnel Scout");
    assert_eq!(s.count(|e| matches!(e, Event::ManaPaid { .. })), 0);
    assert!(s.find(A, Graveyard, "Test Tunnel Scout").is_some());
}

#[test]
fn the_offered_permanent_can_tap_for_mana_but_cannot_be_spent_twice() {
    for tap in [false, true] {
        let price = if tap { "T" } else { "Sac<1/CARDNAME>" };
        let stone = STONE.replace(
            "Oracle:",
            &format!("A:AB$ Mana | Cost$ {price} | Produced$ R | SpellDescription$ Text.\nOracle:"),
        );
        let mut s = Script::new(scene(A, SPELL, &stone, &[GEM]).build());
        assert_eq!(s.can_cast(NAME), tap);
        if tap {
            s.cast(NAME);
            offer(&mut s, GEM);
            assert!(s.find(A, Battlefield, GEM).is_some());
            assert_eq!(s.kind(), ChoiceKind::PayMana);
            let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut saved] {
                g.pay().pass_all();
                assert!(g.find(A, Graveyard, GEM).is_some());
                assert!(g.find(A, Battlefield, NAME).is_some());
                g.st.check_invariants().unwrap();
            }
            assert_eq!(s.st.state_hash(), saved.st.state_hash());
        }
    }
}

#[test]
fn only_excess_typed_symbols_reduce_generic_including_taxes() {
    let spell = SPELL.replace("2 R", "1 C R");
    for (stone, possible) in [
        ("20", false),
        ("20 R", false),
        ("R R C", false),
        ("R R C C", true),
        ("X C RP W W", true),
    ] {
        let mut sc = scene(A, &spell, &cost(stone), &[GEM]);
        sc.card(B, Battlefield, "Test Seal");
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast(NAME), possible, "{stone}");
        if possible {
            s.cast(NAME);
            offer(&mut s, GEM);
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert!(s.find(A, Graveyard, GEM).is_some());
        }
    }
    let mut s = Script::new(scene(A, SPELL, &cost("1 R"), &[GEM, "Test Ember Font"]).build());
    s.cast(NAME);
    offer(&mut s, GEM);
    assert_eq!(s.st.player(A).life, 38);
    assert_eq!(s.kind(), ChoiceKind::Priority);
}

#[test]
fn the_caster_selects_between_distinct_payable_hybrid_reductions() {
    let spell = SPELL.replace("2 R", "U R");
    // CR 118.7e–f. A hybrid Phyrexian reduction is still one
    // colored mana. There is no option to substitute life.
    for symbol in ["UR", "URP"] {
        let mut s =
            Script::new(scene(A, &spell, &cost(symbol), &[GEM, "Island", "Mountain"]).build());
        s.cast(NAME);
        offer(&mut s, GEM);
        assert_eq!(s.kind(), ChoiceKind::ChooseHybrid);
        assert_eq!(s.options().len(), 2);
        for (choice, mana) in [("{U}", ManaType::Blue), ("{R}", ManaType::Red)] {
            let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
            saved.pick("price",|_,o|matches!(o,OptionDesc::PayCost{cost} if cost.mana.as_ref().unwrap().to_text()==choice)).pay();
            assert_eq!(
                saved.count(|e| matches!(e,Event::ManaPaid{mana:m,..} if m==&[mana])),
                1
            );
            saved.pass_all();
            assert!(saved.find(A, Battlefield, NAME).is_some());
        }
    }
    let mut s = Script::new(scene(A, SPELL, &cost("2R"), &[GEM, "Mountain"]).build());
    s.cast(NAME);
    offer(&mut s, GEM);
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    s.pay();
    assert_eq!(s.kind(), ChoiceKind::Priority);
}

#[test]
fn malformed_qualities_and_competing_cast_choices_fail_closed() {
    for bad in [
        SPELL.replace("Offering:Artifact", "Offering:FakeSubtype"),
        SPELL.replace("Offering:Artifact", "Offering:Rat:1"),
        SPELL.replace("Offering:Artifact", "Offering:Rat\nK:Offering:Artifact"),
        SPELL.replace("2 R", "X R"),
        SPELL.replace("2 R", "2 UR"),
        SPELL.replace("K:Offering", "K:Kicker:1\nK:Offering"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn a_replacement_can_change_the_destination_of_the_reserved_sacrifice() {
    let stone=cost("2 R").replace("Oracle:", "R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | ReplaceWith$ Spin | Description$ Text.\nSVar:Spin:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ All | Destination$ Library | Shuffle$ True\nOracle:");
    let mut sc = scene(A, SPELL, &stone, &[]);
    let first = sc.card(A, Battlefield, GEM);
    let second = sc.card(A, Battlefield, GEM);
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    s.pick("second copy", |_, o| {
        *o == OptionDesc::Card { card: second }
    })
    .pass_all();
    assert_eq!(s.find(A, Battlefield, GEM), Some(first));
    assert!(s.find(A, Library, GEM).is_some());
    assert!(s.find(A, Graveyard, GEM).is_none());
    assert!(s.find(A, Battlefield, NAME).is_some());
}

#[test]
fn offering_uses_the_same_flexible_color_reductions_as_a_normal_cast() {
    let gate="Name:Test Mine Gem
ManaCost:2
Types:Artifact
S:Mode$ ReduceCost | ValidCard$ Card | Type$ Spell | Activator$ You | Amount$ 1 | Color$ W U B R G | Description$ Text.
Oracle:Text.";
    let spell = SPELL.replace("2 R", "6 R");
    let mut s = Script::new(scene(A, &spell, gate, &[GEM]).build());
    s.cast(NAME);
    offer(&mut s, GEM);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(A, Graveyard, GEM).is_some());
    assert_eq!(s.count(|e| matches!(e, Event::ManaPaid { .. })), 0);
}
