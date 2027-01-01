//! D-936. CR 101.2, 611.2c, 614.17 and 701.6.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId,
    mana::ManaType::{Green, Red},
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LOCK: &str = "Name:Test Loud Drum\nManaCost:1\nTypes:Artifact\n\
 R:Event$ Counter | ValidSA$ Spell,Activated,Triggered | Layer$ CantHappen | ActiveZones$ Battlefield | Description$ Spells and abilities can't be countered.\nOracle:Spells and abilities can't be countered.";
const WALKER: &str = "Name:Test Drum Keeper\nManaCost:0\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\n\
 A:AB$ Mana | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | Produced$ Combo R G | Amount$ 1 | SubAbility$ Rule | SpellDescription$ Add {R} or {G}.\n\
 SVar:Rule:DB$ Effect | ReplacementEffects$ Safe | SpellDescription$ Creature spells you cast this turn can't be countered.\n\
 SVar:Safe:Event$ Counter | ValidSA$ Spell.Creature+wasCastByYou | Layer$ CantHappen | Description$ Creature spells you cast this turn can't be countered.\n\
 Oracle:[+1]: Add {R} or {G}. Creature spells you cast this turn can't be countered.";
const BELL: &str = "Name:Test Evening Bell\nManaCost:0\nTypes:Artifact\n\
 T:Mode$ ChangesZone | ValidCard$ Card.Self | Destination$ Battlefield | Execute$ Welcome\n\
 SVar:Welcome:DB$ GainLife | LifeAmount$ 2\n\
 A:AB$ GainLife | Cost$ T | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str =
    "Name:Test Drum Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/1\nK:Flash\nOracle:Flash";
const STOP: &str = "Name:Test Hollow Reply\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card | TargetType$ Spell | SubAbility$ More | SpellDescription$ Text.\nSVar:More:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
const TAKE: &str = "Name:Test Hollow Echo\nManaCost:0\nTypes:Instant\nA:SP$ ControlSpell | Mode$ Gain | TargetType$ Spell | ValidTgts$ Card | SubAbility$ Shift\nSVar:Shift:DB$ ChangeTargets | Optional$ True | Defined$ Targeted\nOracle:Text.";
const COPY: &str = "Name:Test Hollow Copy\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Permanent.YouCtrl | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target permanent spell you control.";
const OUT: &str = "Name:Test Hollow Crash\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn scene(kind: &str) -> Scenario {
    let reply = STOP.replace("TargetType$ Spell", &format!("TargetType$ {kind}"));
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LOCK, WALKER, FOX, BELL, &reply, TAKE, COPY, OUT], &[]),
        936,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(B, Hand, "Test Hollow Reply");
    sc.card(A, Hand, "Test Hollow Crash");
    sc
}
fn walker(sc: &mut Scenario) {
    let id = sc.card(A, Battlefield, "Test Drum Keeper");
    sc.counters(id, CounterKind::LOYALTY, 3);
}
fn protect(s: &mut Script) {
    s.activate("Test Drum Keeper").pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseColor);
    assert_eq!(s.options().len(), 2);
    assert!(s.has(|_, o| *o == OptionDesc::Mana { mana: Red }));
    s.pick("green", |_, o| *o == OptionDesc::Mana { mana: Green });
    assert_eq!(s.st.player(A).mana_pool.amounts[Green.index()], 1);
}
#[test]
fn live_prohibition_covers_all_stack_objects_but_leaves_the_following_instruction() {
    for kind in ["Spell", "Activated", "Triggered"] {
        for remove in [false, true] {
            let mut sc = scene(kind);
            let lock = sc.card(B, Battlefield, "Test Loud Drum");
            sc.card(
                A,
                if kind == "Activated" {
                    Battlefield
                } else {
                    Hand
                },
                "Test Evening Bell",
            );
            let mut s = Script::new(sc.build());
            if kind == "Activated" {
                s.activate("Test Evening Bell");
            } else {
                s.cast("Test Evening Bell").pay();
                if kind == "Triggered" {
                    s.pass_all();
                }
            }
            let id = s.st.stack[0].id;
            s.pass().cast("Test Hollow Reply").target_object(id).pay();
            if remove {
                s.pass()
                    .cast("Test Hollow Crash")
                    .target_object(lock)
                    .pay()
                    .pass_all();
            }
            let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut restored] {
                g.pass_all();
                assert_eq!(g.st.stack.is_empty(), remove, "{kind}");
                assert_eq!(g.st.player(B).life, 41);
                assert_eq!(
                    g.count(|e| matches!(e,Event::Countered{object}if *object==id)),
                    usize::from(remove)
                );
                if !remove {
                    g.pass_all();
                    if kind == "Spell" {
                        g.pass_all();
                    }
                    assert_eq!(
                        g.st.player(A).life,
                        if kind == "Activated" { 43 } else { 42 }
                    );
                }
            }
            assert_eq!(s.st.state_hash(), restored.st.state_hash());
        }
    }
}
#[test]
fn mana_is_independent_of_counter_protection_and_changing_control_does_not_change_the_caster() {
    for permanent in ["Test Drum Fox", "Test Evening Bell"] {
        let mut sc = scene("Spell");
        walker(&mut sc);
        sc.card(A, Hand, permanent);
        sc.card(B, Hand, "Test Hollow Echo");
        let mut s = Script::new(sc.build());
        let id = s.find(A, Battlefield, "Test Drum Keeper").unwrap();
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("this turn")
                && text.contains("creature spells you cast")
                && !text.contains("flash"),
            "{text}"
        );
        protect(&mut s);
        s.cast("Test Hollow Crash")
            .target_object(id)
            .pay()
            .pass_all();
        s.cast(permanent).pay();
        let spell = s.st.stack[0].id;
        s.pass()
            .cast("Test Hollow Echo")
            .target_object(spell)
            .pay()
            .pass_all();
        assert_eq!(s.st.stack[0].controller, B);
        s.pass()
            .cast("Test Hollow Reply")
            .target_object(spell)
            .pay()
            .pass_all();
        assert_eq!(s.st.stack.is_empty(), permanent == "Test Evening Bell");
        assert_eq!(s.st.player(A).mana_pool.total(), 1);
    }
}
#[test]
fn a_copy_and_an_opponents_spell_are_not_protected() {
    for copy in [false, true] {
        let mut sc = scene("Spell");
        walker(&mut sc);
        sc.card(A, Hand, "Test Hollow Copy");
        sc.card(if copy { A } else { B }, Hand, "Test Drum Fox");
        let mut s = Script::new(sc.build());
        protect(&mut s);
        if !copy {
            s.pass();
        }
        s.cast("Test Drum Fox").pay();
        if copy {
            s.cast("Test Hollow Copy")
                .target("Test Drum Fox")
                .pay()
                .pass_all()
                .pass();
        }
        let spell = s.st.stack.last().unwrap().id;
        s.cast("Test Hollow Reply")
            .target_object(spell)
            .pay()
            .pass_all();
        assert_eq!(
            s.count(|e| matches!(e,Event::Countered{object} if *object==spell)),
            1
        );
        assert_eq!(s.st.stack.len(), usize::from(copy));
    }
}
#[test]
fn protection_expires_at_cleanup_and_the_loyalty_ability_can_be_countered() {
    for counter in [true, false] {
        let mut sc = scene(if counter { "Activated" } else { "Spell" });
        walker(&mut sc);
        sc.card(A, Hand, "Test Drum Fox");
        let mut s = Script::new(sc.build());
        if counter {
            s.activate("Test Drum Keeper");
            let id = s.st.stack[0].id;
            s.pass()
                .cast("Test Hollow Reply")
                .target_object(id)
                .pay()
                .pass_all();
            assert!(s.st.lasting.is_empty());
            assert_eq!(s.st.player(A).mana_pool.total(), 0);
        } else {
            protect(&mut s);
            for _ in 0..40 {
                if s.st.turn.active == B && s.st.turn.step == Step::Upkeep {
                    break;
                }
                s.pass_all();
            }
            assert_eq!(s.st.turn.active, B);
            s.pass()
                .cast("Test Drum Fox")
                .pay()
                .pass()
                .cast("Test Hollow Reply")
                .target("Test Drum Fox")
                .pay()
                .pass_all();
            assert!(s.find(A, Graveyard, "Test Drum Fox").is_some());
        }
    }
}
#[test]
fn narrower_prohibitions_and_unknown_restrictions_remain_blocked() {
    for bad in [
        LOCK.replace("Spell,Activated,Triggered", "Spell,Activated"),
        LOCK.replace("ActiveZones$ Battlefield", "ActiveZones$ Hand"),
        LOCK.replace(
            "Layer$ CantHappen",
            "Layer$ CantHappen | ValidCause$ Spell.Blue",
        ),
        WALKER.replace("wasCastByYou", "YouCtrl"),
        WALKER.replace("this turn", "next turn"),
        WALKER.replace("DB$ Effect", "DB$ Effect | Duration$ Permanent"),
        WALKER.replace(
            "DB$ Effect",
            "DB$ Effect | Duration$ UntilTheEndOfYourNextTurn",
        ),
        WALKER.replace("Layer$ CantHappen", "Layer$ Other"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn losing_the_only_target_still_prevents_resolution() {
    let mut sc = scene("Spell");
    sc.card(A, Battlefield, "Test Loud Drum");
    let target = sc.card(A, Battlefield, "Test Drum Fox");
    sc.card(B, Hand, "Test Hollow Crash");
    let mut s = Script::new(sc.build());
    s.cast("Test Hollow Crash")
        .target_object(target)
        .pay()
        .pass()
        .cast("Test Hollow Crash")
        .target_object(target)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Graveyard, "Test Hollow Crash").is_some());
    assert_eq!(s.count(|e| matches!(e, Event::Countered { .. })), 0);
}

// D-1300. A rule about the spell, not hexproof from its controller.
const VEIL:&str="Name:Test Amber Dome
ManaCost:0
Types:Instant
A:SP$ Effect | ReplacementEffects$ Hold | StaticAbilities$ Shield | SpellDescription$ Text.
SVar:Hold:Event$ Counter | ValidSA$ Spell.YouCtrl | ValidCause$ Spell.Blue,Spell.Black | Layer$ CantHappen | Description$ Text.
SVar:Shield:Mode$ CantTarget | ValidTarget$ Creature.YouCtrl | ValidSource$ Card.Blue,Card.Black | ValidSA$ Spell | Description$ Text.
Oracle:Spells you control can't be countered by blue or black spells this turn, and creatures you control can't be the targets of blue or black spells this turn.";
const DOME: &str = "Test Amber Dome";
const CRASH: &str = "Name:Test Cold Wave\nManaCost:U\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SubAbility$ Bonus | SpellDescription$ Text.\nSVar:Bonus:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
const ROD: &str = "Name:Test Blue Rod\nManaCost:U\nTypes:Artifact\nA:AB$ Destroy | Cost$ 0 | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn dome(reply: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[VEIL, reply, FOX, CRASH, ROD], &[]),
        1300,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
        sc.cards(p, Battlefield, &["Island", "Swamp", "Mountain"]);
    }
    sc.cards(A, Hand, &[DOME, "Test Drum Fox", "Test Cold Wave"]);
    sc.cards(B, Hand, &["Test Hollow Reply", "Test Cold Wave"]);
    sc
}
#[test]
fn restrictions_affect_spells_already_on_the_stack_and_later_spells_by_color() {
    for (cost, protected) in [
        ("U", true),
        ("B", true),
        ("R U", true),
        ("R", false),
        ("0", false),
    ] {
        for early in [true, false] {
            let sc = dome(&STOP.replace("ManaCost:0", &format!("ManaCost:{cost}")));
            let mut s = Script::new(sc.build());
            let text = rules_text(s.st.card_def(s.find(A, Hand, DOME).unwrap())).join(" ");
            assert!(
                text.contains("can't be countered by blue or black spells")
                    && text.contains("can't be the targets of blue or black spells")
                    && text.contains("this turn"),
                "{text}"
            );
            if early {
                s.cast(DOME).pay().pass_all();
            }
            s.cast("Test Drum Fox")
                .pay()
                .pass()
                .cast("Test Hollow Reply")
                .target("Test Drum Fox")
                .pay();
            if !early {
                s.pass().cast(DOME).pay().pass_all();
            }
            s.pass_all();
            assert_eq!(s.st.player(B).life, 41, "{cost}");
            assert_eq!(s.st.stack.len(), usize::from(protected), "{cost}");
            if protected {
                s.pass_all();
                assert!(s.find(A, Battlefield, "Test Drum Fox").is_some());
            } else {
                assert!(s.find(A, Graveyard, "Test Drum Fox").is_some());
            }
        }
    }
}
#[test]
fn a_target_becomes_illegal_and_the_whole_spell_fails() {
    let mut sc = dome(STOP);
    let fox = sc.card(A, Battlefield, "Test Drum Fox");
    let mut s = Script::new(sc.build());
    s.pass()
        .cast("Test Cold Wave")
        .target_object(fox)
        .pay()
        .pass()
        .cast(DOME)
        .pay()
        .pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert!(g.st.still_there(fox));
        assert_eq!(g.st.player(B).life, 40);
        assert!(!g.can_cast("Test Cold Wave"));
        g.st.check_invariants().unwrap();
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn own_spells_are_restricted_and_new_creatures_qualify_but_abilities_do_not() {
    let mut sc = dome(STOP);
    sc.card(B, Battlefield, "Test Blue Rod");
    let mut s = Script::new(sc.build());
    s.cast(DOME)
        .pay()
        .pass_all()
        .cast("Test Drum Fox")
        .pay()
        .pass_all();
    let fox = s.find(A, Battlefield, "Test Drum Fox").unwrap();
    assert!(!s.can_cast("Test Cold Wave"));
    s.pass();
    assert!(!s.can_cast("Test Cold Wave"));
    s.activate("Test Blue Rod")
        .target_object(fox)
        .pay()
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Drum Fox").is_some());
}
#[test]
fn an_ability_can_still_counter_a_protected_spell() {
    let reply = STOP
        .replace("ManaCost:0", "ManaCost:U")
        .replace("Types:Instant", "Types:Artifact")
        .replace("SP$ Counter", "AB$ Counter | Cost$ 0");
    let mut sc = dome(&reply);
    sc.card(B, Battlefield, "Test Hollow Reply");
    let mut s = Script::new(sc.build());
    s.cast(DOME)
        .pay()
        .pass_all()
        .cast("Test Drum Fox")
        .pay()
        .pass()
        .activate("Test Hollow Reply")
        .target("Test Drum Fox")
        .pay()
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Drum Fox").is_some());
    assert_eq!(s.st.player(B).life, 41);
}
#[test]
fn only_your_creatures_are_protected_and_cleanup_ends_both_rules() {
    let mut sc = dome(STOP);
    sc.card(A, Battlefield, "Test Drum Fox");
    let opposing = sc.card(B, Battlefield, "Test Drum Fox");
    let mut s = Script::new(sc.build());
    s.cast(DOME).pay().pass_all().cast("Test Cold Wave");
    assert_eq!(s.options().len(), 1);
    s.target_object(opposing).pay().pass_all();
    s.pass();
    assert!(!s.can_cast("Test Cold Wave"));
    for _ in 0..30 {
        if s.st.turn.active == B && s.st.turn.step == Step::Upkeep {
            break;
        }
        s.pass();
    }
    assert_eq!(s.st.turn.active, B);
    assert!(s.st.lasting.is_empty());
    assert!(s.can_cast("Test Cold Wave"));
}
#[test]
fn reject_different_color_lists_durations_and_sources() {
    for bad in [
        VEIL.replace("Card.Blue,Card.Black", "Card.Red,Card.Black"),
        VEIL.replace("Spell.Blue,Spell.Black", "Card.Blue,Card.Black"),
        VEIL.replace("Creature.YouCtrl", "Creature"),
        VEIL.replace("ValidSA$ Spell |", "ValidSA$ Activated |"),
        VEIL.replace("Layer$ CantHappen", "Layer$ CantHappen | Optional$ True"),
        VEIL.replace(
            "StaticAbilities$ Shield",
            "StaticAbilities$ Shield | Duration$ Permanent",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
