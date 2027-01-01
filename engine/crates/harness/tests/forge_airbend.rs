//! D-713. See docs/rules-notes/d713-airbend.md.
use card_model::{AbilityId, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response,
    layers::controller_of, objects::SpecialExile, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPELL: &str = "Name:Test West Wind\nManaCost:0\nTypes:Instant\n\
A:SP$ Airbend | ValidTgts$ Permanent.nonLand | SubAbility$ More | SpellDescription$ Text.\n\
SVar:More:DB$ Draw | Defined$ You | NumCards$ 1\nOracle:Airbend target nonland permanent. Draw a card.";
const GROUP: &str = "Name:Test Wind Beast\nManaCost:0\nTypes:Creature Beast\nPT:2/2\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Lift | TriggerDescription$ Text.\n\
SVar:Lift:DB$ Airbend | ValidTgts$ Permanent.nonLand+Other+YouCtrl | TargetMin$ 0 | TargetMax$ Many\nSVar:Many:Count$Valid Permanent.nonLand+Other+YouCtrl\nOracle:When this enters, airbend any number of other target nonland permanents you control.";
const MIXED: &str = "Name:Test Wind Reader\nManaCost:0\nTypes:Creature Wizard\nPT:1/2\nK:Flash\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Lift | TriggerDescription$ Text.\n\
SVar:Lift:DB$ Airbend | ValidTgts$ Creature.Other,Card.inZoneStack | TgtZone$ Battlefield,Stack | TargetMin$ 0\nOracle:Flash\\nWhen this enters, airbend up to one other target creature or spell.";
const BEAR: &str =
    "Name:Test Ready Bear\nManaCost:5 G\nTypes:Creature Bear\nPT:4/4\nK:Flash\nOracle:Flash";
const HILL: &str = "Name:Test West Tower\nManaCost:4\nTypes:Artifact\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test West Plain\nManaCost:no cost\nTypes:Land Plains\nOracle:";
const DUAL: &str = "Name:Test West Post\nManaCost:4\nTypes:Artifact\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test West Toll\nManaCost:3 W\nTypes:Instant\nA:SP$ GainLife | Cost$ 3 W PayLife<2> | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const CLAIM: &str = "Name:Test Wind Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Wind Dagger\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.";
const X: &str = "Name:Test Wind Gift\nManaCost:X G\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[SPELL, GROUP, MIXED, BEAR, DUAL, HILL, CLAIM, STOP, X],
            &[],
        ),
        713,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
        sc.cards(p, Battlefield, &["Forest"; 3]);
    }
    sc
}
#[test]
fn cr_701_65a_only_the_owner_may_cast_and_only_the_exiled_card_has_the_cost() {
    let mut sc = scene();
    let bear = sc.card(B, Battlefield, "Test Ready Bear");
    let other = sc.card(B, Exile, "Test Ready Bear");
    sc.cards(A, Hand, &["Test Wind Theft", "Test West Wind"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Wind Theft").target_object(bear).pass_all();
    assert_eq!(controller_of(&s.st, bear), A);
    s.cast("Test West Wind").target_object(bear).pass_all();
    assert!(!s.can_cast_with("Test Ready Bear"));
    assert_eq!(s.count(|e| matches!(e, Event::Drew { player: A, .. })), 1);
    s.pass();
    let cards: Vec<_> = s
        .options()
        .iter()
        .filter_map(|o| match *o {
            OptionDesc::CastWith {
                card,
                ability: AbilityId::AIRBEND,
                ..
            } => Some(card),
            _ => None,
        })
        .collect();
    assert_eq!(cards.len(), 1);
    assert_ne!(cards[0], other);
    assert_eq!(
        s.st.object(cards[0]).special_exile,
        Some(SpecialExile::Airbent)
    );
    assert!(!s.can_cast("Test Ready Bear"));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.cast_with("Test Ready Bear").pay();
        assert_eq!(g.st.stack[0].alt, Some(AbilityId::AIRBEND));
        g.pass_all();
        let here = g.find(B, Battlefield, "Test Ready Bear").unwrap();
        assert_eq!(controller_of(&g.st, here), B);
        assert!(g.st.object(here).special_exile.is_none());
        assert_eq!(
            g.st.zones
                .battlefield
                .iter()
                .filter(|&&id| g.st.object(id).tapped)
                .count(),
            2
        );
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_712_8c_a_castable_back_face_still_pays_its_additional_cost_but_no_land_play() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Wind Beast");
    sc.card(A, Battlefield, "Test West Tower");
    sc.card(A, Battlefield, "Test West Post");
    sc.card(B, Battlefield, "Test Ready Bear");
    let mut s = Script::new(sc.build());
    s.cast("Test Wind Beast").pass_all();
    let src = s.find(A, Battlefield, "Test Wind Beast").unwrap();
    let words = rules_text(s.st.card_def(src)).join(" ");
    assert!(
        words.contains("airbend any number of") && words.contains("nonland permanents you control"),
        "{words}"
    );
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
    s.respond(Response::Pick(vec![0, 1])).pass_all();
    assert_eq!(s.st.zones.exile.len(), 2);
    assert!(
        s.can_cast_with("Test West Post")
            && s.can_cast_with("Test West Tower")
            && s.can_cast_with("Test West Toll")
    );
    assert!(!s.can_cast_with("Test West Plain"));
    assert!(!s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
    let before = s.st.player(A).life;
    s.cast_with("Test West Toll").pay();
    assert_eq!(s.st.player(A).life, before - 2);
    s.pass_all();
    assert_eq!(s.st.player(A).life, before + 1);
    assert!(!s.can_cast_with("Test West Tower"));
}
#[test]
fn cr_107_3b_airbend_a_spell_and_cast_it_again_with_x_zero() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Wind Gift");
    sc.card(A, Battlefield, "Forest");
    sc.card(B, Hand, "Test Wind Reader");
    let mut s = Script::new(sc.build());
    s.cast("Test Wind Gift")
        .x(1)
        .pay()
        .pass()
        .cast("Test Wind Reader")
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseTargets { slot: 0 });
    assert_eq!(s.options().len(), 1);
    s.target("Test Wind Gift").pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::Countered { .. })), 0);
    let before = s.st.player(A).life;
    s.cast_with("Test Wind Gift").pay().pass_all();
    assert_eq!(s.st.player(A).life, before);
}
#[test]
fn cr_608_2b_illegal_target_stops_both_the_exile_and_draw() {
    let mut sc = scene();
    sc.card(A, Hand, "Test West Wind");
    sc.card(B, Hand, "Test Wind Dagger");
    let bear = sc.card(A, Battlefield, "Test Ready Bear");
    let mut s = Script::new(sc.build());
    s.cast("Test West Wind")
        .target_object(bear)
        .pass()
        .cast("Test Wind Dagger")
        .target_object(bear)
        .pass_all()
        .pass_all();
    assert!(s.st.zones.exile.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::Drew { .. })), 0);
}
#[test]
fn reject_unsupported_zones_players_and_unmatched_bounds() {
    for bad in [
        SPELL.replace("Permanent.nonLand", "Player"),
        SPELL.replace("Permanent.nonLand", "Creature | TgtZone$ Graveyard"),
        SPELL.replace("Permanent.nonLand", "Creature | Defined$ Self"),
        GROUP.replace(
            "Count$Valid Permanent.nonLand+Other+YouCtrl",
            "Count$Valid Land",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
