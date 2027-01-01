//! D-280. Check a spell or ability's present targets under CR 115.9b.
//! All of the cards below are invented.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const FINCH: &str = "Name:Test Yellow Finch\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nOracle:";
const HIT: &str = "Name:Test Thorn\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | NumDmg$ 2 | ValidTgts$ Any | SpellDescription$ Text.\nOracle:Text.";
const GUARD: &str = "Name:Test Deflect\nManaCost:0\nTypes:Instant\n\
    A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | TargetValidTargeting$ Creature.YouCtrl+inRealZoneBattlefield,You | SubAbility$ More | SpellDescription$ Text.\n\
    SVar:More:DB$ Draw | NumCards$ 1\nOracle:Counter target spell that targets a creature you control or you. Draw a card.";

fn setup(cards: &[&str], players: u8) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(players),
        forge_test_catalog(cards, &[]),
        280,
    );
    sc.turn(A, Step::PrecombatMain);
    for i in 0..players {
        sc.library(PlayerId(i), "Forest", 8);
    }
    sc
}

#[test]
fn you_means_the_controller_of_the_counterspell() {
    for p in [A, B, C] {
        let mut sc = setup(&[HIT, GUARD], 3);
        sc.card(A, Zone::Hand, "Test Thorn");
        let card = sc.card(B, Zone::Hand, "Test Deflect");
        let mut s = Script::new(sc.build());
        assert!(
            rules_text(s.st.card_def(card))[0]
                .contains("target spell that targets a creature you control or you")
        );
        s.cast("Test Thorn").target_player(p).pass();
        assert_eq!(s.can_cast("Test Deflect"), p == B);
        if p == B {
            s.cast("Test Deflect").target("Test Thorn");
            s.st = load_json(&save_json(&s.st)).unwrap();
            s.pass_all();
            assert!(s.st.stack.is_empty());
            assert_eq!(s.st.player(B).life, 20);
            assert_eq!(s.st.zones.hands[1].len(), 1);
        }
    }
}

#[test]
fn check_current_controller_and_zone_but_ignore_new_shroud() {
    for (answer, allowed) in [
        ("GainControl", false),
        (
            "ChangeZone | Origin$ Battlefield | Destination$ Exile",
            false,
        ),
        ("Pump | KW$ Shroud", true),
    ] {
        let reply = format!(
            "Name:Test Foil\nManaCost:0\nTypes:Instant\nA:SP$ {answer} | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text."
        );
        let mut sc = setup(&[HIT, GUARD, FINCH, &reply], 2);
        sc.cards(A, Zone::Hand, &["Test Thorn", "Test Foil"]);
        sc.card(B, Zone::Hand, "Test Deflect");
        let id = sc.card(B, Zone::Battlefield, "Test Yellow Finch");
        let mut s = Script::new(sc.build());
        s.cast("Test Thorn").target_object(id).pass();
        let spell = s.st.stack[0].id;
        s.cast("Test Deflect")
            .target_object(spell)
            .pass()
            .cast("Test Foil")
            .target_object(id)
            .pass_all()
            .pass_all();
        assert_eq!(
            s.count(|e| matches!(e,Event::Countered{object} if *object==spell)),
            usize::from(allowed)
        );
        assert_eq!(s.st.zones.hands[1].len(), usize::from(allowed));
        assert_eq!(s.st.stack.is_empty(), allowed);
    }
}

#[test]
fn one_qualifying_target_among_several_is_enough() {
    let both = HIT.replace("Any |", "Creature | TargetMin$ 2 | TargetMax$ 2 |");
    let mut sc = setup(&[&both, GUARD, FINCH], 2);
    sc.card(A, Zone::Hand, "Test Thorn");
    sc.card(B, Zone::Hand, "Test Deflect");
    let a = sc.card(A, Zone::Battlefield, "Test Yellow Finch");
    let b = sc.card(B, Zone::Battlefield, "Test Yellow Finch");
    let mut s = Script::new(sc.build());
    s.cast("Test Thorn")
        .target_object(a)
        .target_object(b)
        .pass()
        .cast("Test Deflect")
        .target("Test Thorn")
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.zones.hands[1].len(), 1);
}

#[test]
fn a_creature_card_in_a_graveyard_is_not_a_creature() {
    let dig = "Name:Test Retrieve\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Creature | TgtZone$ Graveyard | SpellDescription$ Text.\nOracle:Text.";
    let guard = GUARD
        .replace(
            "Creature.YouCtrl+inRealZoneBattlefield,You",
            "Creature.inRealZoneBattlefield",
        )
        .replace("a creature you control or you", "a creature");
    let mut sc = setup(&[dig, &guard, FINCH], 2);
    sc.card(A, Zone::Hand, "Test Retrieve");
    sc.card(B, Zone::Hand, "Test Deflect");
    let id = sc.card(B, Zone::Graveyard, "Test Yellow Finch");
    let mut s = Script::new(sc.build());
    s.cast("Test Retrieve").target_object(id).pass();
    assert!(!s.can_cast("Test Deflect"));
}

#[test]
fn an_activated_ability_is_checked_only_if_the_base_allows_it() {
    let source = "Name:Test Briar\nManaCost:0\nTypes:Artifact\nA:AB$ DealDamage | Cost$ T | ValidTgts$ Player | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
    let broad = GUARD.replace(
        "Spell | ValidTgts$ Card",
        "Spell,Activated,Triggered | ValidTgts$ Card,Emblem",
    );
    for (card, ok) in [(GUARD, false), (broad.as_str(), true)] {
        let mut sc = setup(&[source, card], 2);
        sc.card(A, Zone::Battlefield, "Test Briar");
        sc.card(B, Zone::Hand, "Test Deflect");
        let mut s = Script::new(sc.build());
        s.activate("Test Briar").target_player(B).pass();
        assert_eq!(s.can_cast("Test Deflect"), ok);
        if ok {
            let ability = s.st.stack[0].id;
            s.cast("Test Deflect").target_object(ability).pass_all();
            assert_eq!(s.st.player(B).life, 20);
            assert!(s.st.stack.is_empty());
        }
    }
}

#[test]
fn strictly_self_refers_to_just_one_source() {
    let shield = "Name:Test Nimble\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nA:AB$ Counter | Cost$ 0 | TargetType$ Spell | ValidTgts$ Card | TargetValidTargeting$ Card.StrictlySelf | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = setup(&[HIT, shield], 2);
    sc.card(A, Zone::Hand, "Test Thorn");
    let id = sc.card(B, Zone::Battlefield, "Test Nimble");
    let other = sc.card(B, Zone::Battlefield, "Test Nimble");
    let mut s = Script::new(sc.build());
    s.cast("Test Thorn").target_object(id).pass();
    for src in [id, other] {
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==src)),
            src == id
        );
    }
    s.activate("Test Nimble").target("Test Thorn").pass_all();
    assert!(s.st.stack.is_empty());
}

#[test]
fn copy_respects_the_same_filter_and_inherits_the_existing_target() {
    let copy = "Name:Test Mimic\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | TargetValidTargeting$ You | SpellDescription$ Text.\nOracle:Text.";
    for p in [A, B] {
        let mut sc = setup(&[HIT, copy], 2);
        sc.card(A, Zone::Hand, "Test Thorn");
        sc.card(B, Zone::Hand, "Test Mimic");
        let mut s = Script::new(sc.build());
        s.cast("Test Thorn").target_player(p).pass();
        assert_eq!(s.can_cast("Test Mimic"), p == B);
        if p == B {
            s.cast("Test Mimic").target("Test Thorn").pass_all();
            assert_eq!(s.st.stack.len(), 2);
            s.pass_all().pass_all();
            assert_eq!(s.st.player(B).life, 16);
        }
    }
}

#[test]
fn reject_unmodelled_qualifiers_and_unzoned_objects() {
    for branch in [
        "Creature",
        "Creature.inRealZoneGraveyard",
        "Card.StrictlySelf",
        "Card.Other+inRealZoneBattlefield",
        "You,Unknown",
        "Creature.inRealZoneBattlefield+Nowhere",
    ] {
        assert!(
            !forge_test_blockers(
                &GUARD.replace("Creature.YouCtrl+inRealZoneBattlefield,You", branch)
            )
            .is_empty(),
            "{branch}"
        );
    }
}
