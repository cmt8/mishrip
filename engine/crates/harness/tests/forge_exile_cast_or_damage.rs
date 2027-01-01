//! D-868. See docs/rules-notes/d868-exile-cast-or-damage.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Flame Reader";
const HOST: &str = "Name:Test Flame Reader\nManaCost:0\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\n\
 A:AB$ Dig | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | Defined$ You | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile | Imprint$ True | SubAbility$ Offer | SpellDescription$ Text.\n\
 SVar:Offer:DB$ Play | Valid$ Card.IsImprinted | ValidSA$ Spell | ValidZone$ Exile | Controller$ You | Optional$ True | Amount$ All | RememberPlayed$ True | ShowCardToActivator$ True | SubAbility$ Scorch\n\
 SVar:Scorch:DB$ DealDamage | Defined$ Player.Opponent | NumDmg$ 3 | ConditionDefined$ Remembered | ConditionPresent$ Card | ConditionCompare$ EQ0 | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True | ClearImprinted$ True\nOracle:Text.";
const HUSH: &str = "Name:Test Secret Shore\nManaCost:U\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Arrow Mark\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const DENY: &str = "Name:Test Blind Fold\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const ALT: &str = "Name:Test Open Sky\nManaCost:5 G\nTypes:Creature Bird\nPT:3/3\n\
 S:Mode$ AlternativeCost | ValidSA$ Spell.Self | EffectZone$ All | Cost$ U | Description$ Text.\nOracle:Text.";
const BOTH: &str = "Name:Test Cloud Pier\nManaCost:no cost\nTypes:Land Island\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Cloud Bolt\nManaCost:0\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Late Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | TargetType$ Activated | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Copy target activated ability.";
fn scene(top: &[&str], mana: bool) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[HOST, HUSH, KILL, DENY, ALT, BOTH, COPY], &[]),
        868,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    if mana {
        sc.card(A, Battlefield, "Island");
    }
    sc.cards(A, Library, top);
    sc.card(B, Hand, "Test Blind Fold");
    sc
}
fn activate(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all().activate(NAME);
    let host = s.find(A, Battlefield, NAME).unwrap();
    assert_eq!(s.st.object(host).counters_of(CounterKind::LOYALTY), 4);
    let text = rules_text(s.st.card_def(host)).join(" ");
    assert!(
        text.contains("may cast that card") && text.contains("3 damage to each opponent"),
        "{text}"
    );
    assert!(s.st.zones.exile.is_empty());
    s
}
fn damage(s: &Script, amount: i32) {
    assert_eq!(s.st.player(B).life, 40 - amount);
    assert_eq!(s.st.player(C).life, 40 - amount);
}

// CR 608.2c,g, 609.3. No legal cast has the same consequence as a decline.
#[test]
fn unavailable_and_declined_casts_hit_each_opponent() {
    for (top, mana) in [
        (vec![], false),
        (vec!["Island"], true),
        (vec!["Test Arrow Mark"], true),
        (vec!["Test Secret Shore"], false),
        (vec!["Test Secret Shore"], true),
    ] {
        let mut s = activate(scene(&top, mana));
        s.pass_all();
        if mana && top == ["Test Secret Shore"] {
            s.respond(Response::Pick(vec![]));
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.zones.exile.len(), top.len());
        assert_eq!(s.st.player(A).life, 40);
        damage(&s, 3);
        assert!(!s.can_cast("Test Secret Shore"));
    }
}

// CR 601.2i. A spell cast while the ability is resolving can be
// countered after the ability finishes. It was nonetheless cast.
#[test]
fn pay_for_a_sorcery_and_respond_after_resolution() {
    let mut s = activate(scene(&["Test Secret Shore"], true));
    s.pass_all();
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: false, .. }));
    let card = s.find(A, Exile, "Test Secret Shore").unwrap();
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.pick("cast", |_, o| *o == OptionDesc::Card { card });
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    s.pay();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.object(s.st.stack[0].id).spent_to_cast.total(), 1);
    damage(&s, 0);
    s.pass()
        .cast("Test Blind Fold")
        .target("Test Secret Shore")
        .pass_all();
    damage(&s, 0);
    assert!(s.find(A, Graveyard, "Test Secret Shore").is_some());
}

// CR 118.9, 712.8. Check alternative prices and spell faces.
#[test]
fn accept_alternative_costs_and_back_faces_but_not_land_plays() {
    let mut s = activate(scene(&["Test Open Sky"], true));
    s.pass_all();
    assert!(
        s.options()
            .iter()
            .all(|o| matches!(o, OptionDesc::CastWith { .. }))
    );
    s.cast_with("Test Open Sky").pay().pass_all();
    damage(&s, 0);
    assert!(s.find(A, Battlefield, "Test Open Sky").is_some());

    let mut s = activate(scene(&["Test Cloud Pier"], false));
    s.pass_all();
    assert!(
        s.options()
            .iter()
            .all(|o| matches!(o, OptionDesc::CastFace { face: 1, .. }))
    );
    s.cast_face("Test Cloud Bolt").pass_all();
    damage(&s, 0);
    assert_eq!(s.st.player(A).life, 42);
}

// CR 707.10. The original ability must not see the copy's cast.
#[test]
fn the_two_resolutions_have_independent_cast_results() {
    let mut sc = scene(&["Island", "Test Secret Shore"], true);
    sc.card(A, Hand, "Test Late Echo");
    let mut s = activate(sc);
    let original = s.st.stack[0].id;
    s.cast("Test Late Echo")
        .target_object(original)
        .pass_all()
        .pass_all();
    let card = s.find(A, Exile, "Test Secret Shore").unwrap();
    s.pick("cast", |_, o| *o == OptionDesc::Card { card })
        .pay()
        .pass_all();
    assert_eq!(s.st.player(A).life, 43);
    damage(&s, 0);
    s.pass_all();
    damage(&s, 3);
}

#[test]
fn reject_missing_cleanup_other_zones_or_different_conditions() {
    for bad in [
        HOST.replace("ClearImprinted$ True", "ClearImprinted$ False"),
        HOST.replace("ValidZone$ Exile", "ValidZone$ Hand"),
        HOST.replace("ConditionCompare$ EQ0", "ConditionCompare$ GT0"),
        HOST.replace("RememberPlayed$ True", "RememberPlayed$ False"),
        HOST.replace("Amount$ All", "Amount$ All | WithoutManaCost$ True"),
        HOST.replace("Defined$ Player.Opponent", "Defined$ You"),
        HOST.replace("DigNum$ 1", "DigNum$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
