//! D-1568. See docs/rules-notes/d1568-target-graveyard-permission.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const HERO: &str = "Test Pine Keeper";
const INSTANT: &str = "Test Pine Song";
const RITE: &str = "Test Pine Rite";
const SOURCE: &str = "Name:Test Pine Keeper\nManaCost:1\nTypes:Creature Wizard\nPT:1/1\n\
A:AB$ Effect | Cost$ 1 Sac<1/CARDNAME> | ValidTgts$ Instant.YouOwn,Sorcery.YouOwn | SorcerySpeed$ True | TgtZone$ Graveyard | RememberObjects$ Targeted | StaticAbilities$ Permit | ReplacementEffects$ Watch | SpellDescription$ Text.\n\
SVar:Permit:Mode$ Continuous | MayPlay$ True | Affected$ Card.IsRemembered | AffectedZone$ Graveyard | Description$ Text.\n\
SVar:Watch:Event$ Moved | ValidCard$ Card.IsRemembered | Destination$ Graveyard | ReplaceWith$ Redirect | Description$ Text.\n\
SVar:Redirect:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ All | Destination$ Exile\nOracle:Text.";
const SONG: &str = "Name:Test Pine Song\nManaCost:G\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const RITUAL: &str = "Name:Test Pine Rite\nManaCost:0\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const DENY: &str = "Name:Test Pine Denial\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Pine Echo\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | TargetType$ Spell | ValidTgts$ Card | Origin$ Stack | Destination$ Hand | TgtZone$ Stack | SpellDescription$ Text.\nOracle:Text.";
const BAN: &str = "Name:Test Pine Ban\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
fn scene(lands: u8) -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SOURCE, SONG, RITUAL, DENY, BOUNCE, BAN], &[]),
        1568,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc.turn(A, Step::PostcombatMain);
    let wizard = sc.card(A, Battlefield, HERO);
    for _ in 0..lands {
        sc.card(A, Battlefield, "Forest");
    }
    let instant = sc.card(A, Graveyard, INSTANT);
    let rite = sc.card(A, Graveyard, RITE);
    sc.card(B, Graveyard, INSTANT);
    sc.card(A, Graveyard, HERO);
    sc.cards(B, Hand, &["Test Pine Denial", "Test Pine Ban"]);
    sc.card(A, Hand, "Test Pine Echo");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(wizard)).join(" ");
    assert!(
        text.contains("target instant or sorcery card")
            && text.contains("this turn")
            && text.contains("exile it instead"),
        "{text}"
    );
    s.activate(HERO);
    assert_eq!(s.options().len(), 2);
    (s, instant, rite)
}
fn routes(s: &Script) -> Vec<ObjectId> {
    s.options()
        .iter()
        .filter_map(|o| {
            if let OptionDesc::ZoneCast { card, .. } = o {
                Some(*card)
            } else {
                None
            }
        })
        .collect()
}
fn cast(s: &mut Script, id: ObjectId) {
    assert_eq!(routes(s), [id]);
    s.pick(
        "permission",
        |_, o| matches!(o,OptionDesc::ZoneCast{card,..} if *card==id),
    );
}

#[test]
fn one_target_only_and_exile_whether_the_spell_resolves_or_is_countered() {
    for counter in [false, true] {
        let (mut s, id, _) = scene(2);
        s.target_object(id).pay().pass_all();
        assert!(s.find(A, Battlefield, HERO).is_none());
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            cast(g, id);
            assert_eq!(g.kind(), ChoiceKind::PayMana);
            g.pay();
            if counter {
                g.pass().cast("Test Pine Denial").target(INSTANT);
            }
            g.pass_all();
            assert_eq!(g.st.player(A).life, if counter { 40 } else { 42 });
            assert!(g.find(A, Exile, INSTANT).is_some());
            assert!(routes(g).is_empty());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn no_free_payment_or_permission_for_an_illegal_target() {
    for illegal in [false, true] {
        let (mut s, id, _) = scene(if illegal { 2 } else { 1 });
        s.target_object(id).pay();
        if illegal {
            s.pass().cast("Test Pine Ban").target_object(id).pass_all();
        }
        s.pass_all();
        assert!(routes(&s).is_empty());
        assert_eq!(s.find(A, Graveyard, INSTANT).is_some(), !illegal);
    }
}
#[test]
fn returning_the_spell_to_hand_does_not_exile_it_or_cover_a_later_cast() {
    let (mut s, _, id) = scene(1);
    s.target_object(id).pay().pass_all();
    cast(&mut s, id);
    s.cast("Test Pine Echo").target(RITE).pass_all();
    assert!(s.find(A, Hand, RITE).is_some());
    s.cast(RITE).pass_all();
    assert!(s.find(A, Graveyard, RITE).is_some());
    assert!(s.st.zones.exile.is_empty() && routes(&s).is_empty());
}
#[test]
fn sorcery_timing_and_turn_boundary_still_apply() {
    for is_instant in [false, true] {
        let (mut s, id, rite) = scene(2);
        let chosen = if is_instant { id } else { rite };
        s.target_object(chosen).pay().pass_all();
        assert_eq!(routes(&s), [chosen]);
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::End);
        assert_eq!(routes(&s).is_empty(), !is_instant);
        s.pass_all();
        assert_eq!(s.st.turn.active, B);
        s.pass();
        assert!(routes(&s).is_empty());
    }
}
#[test]
fn reject_unrestricted_graveyards_wrong_movement_and_forged_redirects() {
    for bad in [
        SOURCE.replace("Card.IsRemembered", "Card"),
        SOURCE.replace("Sorcery.YouOwn", "Sorcery.OppOwn"),
        SOURCE.replace("Destination$ Graveyard", "Destination$ Hand"),
        SOURCE.replace("Destination$ Exile", "Destination$ Library"),
        SOURCE.replace(
            "MayPlay$ True",
            "MayPlay$ True | MayPlayWithoutManaCost$ True",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
// D-2015. A second effect supplies the stack-specific replacement.
const ARCHIVIST:&str="Name:Test Pine Archivist
ManaCost:4
Types:Legendary Planeswalker Ajani
Loyalty:2
A:AB$ Effect | Planeswalker$ True | Cost$ SubCounter<2/LOYALTY> | TgtZone$ Graveyard | ValidTgts$ Instant.YouCtrl,Sorcery.YouCtrl | RememberObjects$ Targeted | StaticAbilities$ Pass | SubAbility$ Follow | ExileOnMoved$ Graveyard | SpellDescription$ Text.
SVar:Pass:Mode$ Continuous | AffectedZone$ Graveyard | Affected$ Card.IsRemembered+nonLand | MayPlay$ True
SVar:Follow:DB$ Effect | ReplacementEffects$ OnExit | ExileOnMoved$ Stack | RememberObjects$ Targeted
SVar:OnExit:Event$ Moved | Origin$ Stack | Destination$ Graveyard | ValidCard$ Card.IsRemembered | ReplaceWith$ Depart
SVar:Depart:DB$ ChangeZone | Origin$ Stack | Destination$ Exile | Defined$ ReplacedCard
Oracle:You may cast the chosen card. Exile the spell instead of putting it into your graveyard.";

#[test]
fn a_linked_stack_replacement_outlives_its_loyalty_source() {
    for counter in [false, true] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[ARCHIVIST, SONG, RITUAL, DENY], &[]),
            2015,
        );
        sc.turn(A, Step::PrecombatMain);
        for p in [A, B] {
            sc.library(p, "Forest", 8);
        }
        let walker = sc.card(A, Battlefield, "Test Pine Archivist");
        sc.counters(walker, card_model::CounterKind::LOYALTY, 2);
        let ritual = sc.card(A, Graveyard, RITE);
        sc.card(A, Graveyard, INSTANT);
        sc.card(B, Graveyard, INSTANT);
        sc.card(A, Graveyard, "Forest");
        sc.card(B, Hand, "Test Pine Denial");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(walker)).join(" ");
        assert!(
            text.contains("target instant or sorcery card") && text.contains("exile it instead"),
            "{text}"
        );
        s.activate("Test Pine Archivist");
        assert_eq!(s.options().len(), 2);
        s.target_object(ritual);
        assert!(s.find(A, Graveyard, "Test Pine Archivist").is_some());
        s.pass_all();
        s.st = load_json(&save_json(&s.st)).unwrap();
        cast(&mut s, ritual);
        if counter {
            s.pass().cast("Test Pine Denial").target(RITE);
        }
        s.pass_all();
        assert_eq!(s.st.player(A).life, if counter { 40 } else { 43 });
        assert!(s.find(A, Exile, RITE).is_some());
        assert!(routes(&s).is_empty());
    }
}

#[test]
fn reject_breaks_in_the_graveyard_to_stack_chain() {
    for bad in [
        ARCHIVIST.replace("ExileOnMoved$ Stack", "ExileOnMoved$ Graveyard"),
        ARCHIVIST.replace("Card.IsRemembered+nonLand", "Card.nonLand"),
        ARCHIVIST.replace("Destination$ Graveyard", "Destination$ Hand"),
        ARCHIVIST.replace("ValidCard$ Card.IsRemembered", "ValidCard$ Card"),
        ARCHIVIST.replace("Origin$ Stack", "Origin$ All"),
        ARCHIVIST.replace("Sorcery.YouCtrl", "Sorcery.OppCtrl"),
        ARCHIVIST.replace(
            "MayPlay$ True",
            "MayPlay$ True | MayPlayWithoutManaCost$ True",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
