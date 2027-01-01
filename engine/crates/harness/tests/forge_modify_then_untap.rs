//! D-2162. See docs/rules-notes/d2162-modify-then-untap.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const HERON: &str = "Name:Test Sunrise Heron\nManaCost:0\nTypes:Creature Bird\nPT:3/2\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Rally | TriggerDescription$ Text.\n\
SVar:Rally:DB$ PumpAll | ValidTgts$ Player | ValidCards$ Creature | NumAtt$ +3 | NumDef$ +1 | SubAbility$ Rise\n\
SVar:Rise:DB$ UntapAll | ValidCards$ Creature.TargetedPlayerCtrl\nOracle:Text.";
const OWL: &str =
    "Name:Test Hidden Owl\nManaCost:0\nTypes:Creature Bird\nPT:1/1\nK:Shroud\nOracle:Shroud";
const BAT: &str =
    "Name:Test Rapid Bat\nManaCost:0\nTypes:Creature Bat\nPT:2/2\nK:Flash\nOracle:Flash";
const WARD: &str = "Name:Test Bright Ward\nManaCost:0\nTypes:Instant\nA:SP$ Pump | Defined$ Player | KW$ Hexproof | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[HERON, OWL, BAT, WARD], &[]),
        2162,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PostcombatMain);
    sc
}
#[test]
fn only_the_player_is_targeted_and_the_group_is_frozen_at_resolution() {
    let mut sc = scene();
    let hero = sc.card(A, Hand, "Test Sunrise Heron");
    let own = sc.card(A, Battlefield, "Test Hidden Owl");
    let other = sc.card(B, Battlefield, "Test Hidden Owl");
    let stunned = sc.card(B, Battlefield, "Test Rapid Bat");
    let land = sc.card(B, Battlefield, "Forest");
    for id in [own, other, stunned, land] {
        sc.tapped(id);
    }
    sc.counters(stunned, CounterKind::STUN, 1);
    sc.card(B, Hand, "Test Rapid Bat");
    sc.card(B, Hand, "Test Rapid Bat");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(hero))
        .join(" ")
        .to_ascii_lowercase();
    assert!(
        words.contains("target player controls") && words.contains("untap them"),
        "{words}"
    );
    s.cast("Test Sunrise Heron")
        .pass_all()
        .target_player(B)
        .pass()
        .cast("Test Rapid Bat")
        .pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        let hero = g.find(A, Battlefield, "Test Sunrise Heron").unwrap();
        assert_eq!(chars(&g.st, hero).power, Some(3));
        assert!(g.st.object(own).tapped && g.st.object(land).tapped);
        assert_eq!(chars(&g.st, own).power, Some(1));
        assert!(!g.st.object(other).tapped);
        assert_eq!(
            (chars(&g.st, other).power, chars(&g.st, other).toughness),
            (Some(4), Some(2))
        );
        assert!(g.st.object(stunned).tapped);
        assert_eq!(g.st.object(stunned).counters_of(CounterKind::STUN), 0);
        g.pass().cast("Test Rapid Bat").pass_all();
        let mut powers =
            g.st.objects
                .values()
                .filter(|o| o.zone == Battlefield && g.st.card_def(o.id).name == "Test Rapid Bat")
                .map(|o| chars(&g.st, o.id).power.unwrap())
                .collect::<Vec<_>>();
        powers.sort_unstable();
        assert_eq!(powers, [2, 5, 5]);
        while g.st.turn.active == A {
            g.pass();
        }
        assert_eq!(chars(&g.st, other).power, Some(1));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn the_entrant_itself_can_benefit_but_an_illegal_player_stops_both_actions() {
    for recipient in [A, B] {
        let mut sc = scene();
        sc.card(A, Hand, "Test Sunrise Heron");
        sc.card(A, Hand, "Test Bright Ward");
        let owl = sc.card(recipient, Battlefield, "Test Hidden Owl");
        sc.tapped(owl);
        let mut s = Script::new(sc.build());
        s.cast("Test Sunrise Heron")
            .pass_all()
            .target_player(recipient);
        if recipient == B {
            s.cast("Test Bright Ward").pass_all();
        }
        s.pass_all();
        let hero = s.find(A, Battlefield, "Test Sunrise Heron").unwrap();
        assert_eq!(
            chars(&s.st, hero).power,
            Some(if recipient == A { 6 } else { 3 })
        );
        assert_eq!(
            chars(&s.st, owl).power,
            Some(if recipient == A { 4 } else { 1 })
        );
        assert_eq!(s.st.object(owl).tapped, recipient == B);
    }
}
#[test]
fn the_filter_and_player_must_match_the_previous_group() {
    for bad in [
        HERON.replace("Creature.TargetedPlayerCtrl", "Land.TargetedPlayerCtrl"),
        HERON.replace(
            "Creature.TargetedPlayerCtrl",
            "Creature.TargetedPlayerCtrl+Other",
        ),
        HERON.replace("ValidTgts$ Player | ", ""),
        HERON.replace("ValidTgts$ Player", "ValidTgts$ Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn a_later_mode_includes_a_token_created_by_the_earlier_mode() {
    use engine_core::Response;
    let charm = "Name:Test Mirror Dance\nManaCost:0\nTypes:Sorcery\n\
    A:SP$ Charm | Choices$ Double,Rally,Rest | CharmNum$ 2\n\
    SVar:Double:DB$ CopyPermanent | ValidTgts$ Creature.YouCtrl | SpellDescription$ Text.\n\
    SVar:Rally:DB$ PumpAll | ValidTgts$ Player | ValidCards$ Creature | NumAtt$ +1 | NumDef$ +2 | SubAbility$ Rise | SpellDescription$ Text.\n\
    SVar:Rise:DB$ UntapAll | ValidCards$ Creature.TargetedPlayerCtrl\n\
    SVar:Rest:DB$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Choose two —\\n• Copy target creature you control.\\n• Creatures target player controls get +1/+2 until end of turn. Untap them.\\n• You gain 3 life.";
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[charm, BAT], &[]),
        2162,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    let bat = sc.card(A, Battlefield, "Test Rapid Bat");
    sc.tapped(bat);
    sc.card(A, Hand, "Test Mirror Dance");
    let mut s = Script::new(sc.build());
    s.cast("Test Mirror Dance")
        .respond(Response::Pick(vec![0, 1]))
        .target_object(bat)
        .target_player(A)
        .pass_all();
    assert_eq!(s.st.zones.battlefield.len(), 2);
    for &id in &s.st.zones.battlefield {
        assert!(!s.st.object(id).tapped);
        assert_eq!(
            (chars(&s.st, id).power, chars(&s.st, id).toughness),
            (Some(3), Some(4))
        );
    }
}
