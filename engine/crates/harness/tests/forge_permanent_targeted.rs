//! D-928. CR 115.7, 601.2c, 603.2c and 707.10.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Response, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Mist Herald";
const WATCH: &str = "Name:Test Mist Herald\nManaCost:0\nTypes:Creature Wizard\nPT:2/4\n\
 T:Mode$ BecomesTarget | ValidTarget$ Creature.YouCtrl+inZoneBattlefield | ValidSource$ Spell | TriggerZones$ Battlefield | Execute$ More | TriggerDescription$ Text.\n\
 SVar:More:DB$ Poison | ValidTgts$ Opponent | Num$ 1\nOracle:Text.";
const FOX: &str = "Name:Test Mist Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/4\nOracle:Text.";
const TWO: &str = "Name:Test Mist Sparks\nManaCost:0\nTypes:Instant\n\
 A:SP$ DealDamage | ValidTgts$ Creature | NumDmg$ 1 | SubAbility$ Also | SpellDescription$ Text.\n\
 SVar:Also:DB$ DealDamage | ValidTgts$ Creature | NumDmg$ 1\nOracle:Text.";
const HIT: &str = "Name:Test Mist Shot\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const PING: &str = "Name:Test Mist Wand\nManaCost:0\nTypes:Artifact\nA:AB$ DealDamage | Cost$ T | ValidTgts$ Any | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Mist Copy\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const CHANGE: &str = "Name:Test Mist Turn\nManaCost:0\nTypes:Instant\nA:SP$ ChangeTargets | TargetType$ Spell | Optional$ True | ValidTgts$ Card | SpellDescription$ Text.\nOracle:You may choose new targets for target spell.";
fn scene(watch: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[
                watch,
                FOX,
                TWO,
                HIT,
                PING,
                COPY,
                CHANGE,
                STOP,
                "Name:Test Mist Fade\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.",
                "Name:Test Mist Dust\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.",
            ],
            &[],
        ),
        928,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
        sc.card(p, Battlefield, "Test Mist Fox");
    }
    sc.turn(B, Step::PrecombatMain);
    sc.card(A, Battlefield, NAME);
    sc.cards(
        B,
        Hand,
        &[
            "Test Mist Sparks",
            "Test Mist Shot",
            "Test Mist Copy",
            "Test Mist Turn",
        ],
    );
    sc.card(B, Battlefield, "Test Mist Wand");
    sc
}
fn poison(s: &Script, p: PlayerId) -> u32 {
    s.st.player(p).counters_of(CounterKind::POISON)
}
#[test]
fn a_spell_causes_one_trigger_per_distinct_creature_including_the_source() {
    for distinct in [false, true] {
        let mut s = Script::new(scene(WATCH).build());
        let fox = s.find(A, Battlefield, "Test Mist Fox").unwrap();
        let mage = s.find(A, Battlefield, NAME).unwrap();
        let text = rules_text(s.st.card_def(mage)).join(" ");
        assert!(
            text.contains("a creature you control becomes the target of a spell"),
            "{text}"
        );
        s.cast("Test Mist Sparks")
            .target_object(fox)
            .target_object(if distinct { mage } else { fox })
            .pay();
        if distinct {
            assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
            s.respond(Response::Order(vec![1, 0]));
        }
        assert_eq!(s.who(), A);
        assert_eq!(s.options().len(), 2);
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            g.target_player(B);
            if distinct {
                g.target_player(C).pass_all();
            }
            g.pass_all().pass_all();
            assert_eq!(poison(g, B), 1);
            assert_eq!(poison(g, C), u32::from(distinct));
            assert!(g.st.stack.is_empty());
        }
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}
#[test]
fn abilities_and_other_players_creatures_do_not_match_a_spell_watch() {
    let mut s = Script::new(scene(WATCH).build());
    let fox = s.find(A, Battlefield, "Test Mist Fox").unwrap();
    let other = s.find(C, Battlefield, "Test Mist Fox").unwrap();
    s.activate("Test Mist Wand")
        .target_object(fox)
        .pay()
        .pass_all();
    s.cast("Test Mist Shot")
        .target_object(other)
        .pay()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(poison(&s, B), 0);
}
#[test]
fn changes_and_copies_create_new_targets() {
    let mut s = Script::new(scene(WATCH).build());
    let fox = s.find(A, Battlefield, "Test Mist Fox").unwrap();
    s.cast("Test Mist Shot").target_player(C).pay();
    let spell = s.st.stack[0].id;
    s.cast("Test Mist Turn")
        .target_object(spell)
        .pay()
        .pass_all();
    s.target_object(fox).target_player(B).pass_all();
    assert_eq!(poison(&s, B), 1);
    s.cast("Test Mist Copy")
        .target_object(spell)
        .pay()
        .pass_all()
        .target_player(C)
        .pass_all()
        .pass_all()
        .pass_all();
    assert_eq!(poison(&s, C), 1);
    assert_eq!(s.st.object(fox).damage_marked, 2);
}
#[test]
fn a_counter_requirement_and_source_controller_also_apply_to_abilities() {
    let watch = WATCH
        .replace("YouCtrl+inZone", "YouCtrl+counters_GE1_P1P1+inZone")
        .replace("ValidSource$ Spell", "ValidSource$ SpellAbility.OppCtrl");
    for with in [true, false] {
        let mut sc = scene(&watch);
        let fox = sc.card(A, Battlefield, "Test Mist Fox");
        if with {
            sc.counters(fox, CounterKind::PlusOne, 1);
        }
        let mut s = Script::new(sc.build());
        s.activate("Test Mist Wand").target_object(fox).pay();
        if with {
            s.target_player(C).pass_all();
        }
        s.pass_all();
        assert_eq!(poison(&s, C), u32::from(with));
    }
}
#[test]
fn a_trigger_can_refer_to_the_targeted_creature_without_retargeting_it() {
    let watch = WATCH
        .replace("ValidSource$ Spell", "ValidSource$ Instant,Sorcery")
        .replace(
            "Poison | ValidTgts$ Opponent | Num$ 1",
            "Pump | Defined$ TriggeredTarget | NumAtt$ +2 | NumDef$ +1",
        );
    let mut s = Script::new(scene(&watch).build());
    let fox = s.find(A, Battlefield, "Test Mist Fox").unwrap();
    s.cast("Test Mist Shot").target_object(fox).pay().pass_all();
    assert_eq!(chars(&s.st, fox).power, Some(4));
    s.pass_all();
    assert_eq!(s.st.object(fox).damage_marked, 1);
    assert!(s.st.stack.is_empty());
}
#[test]
fn unsupported_targets_and_modifiers_stay_blocked() {
    for bad in [
        WATCH.replace("inZoneBattlefield", "inZoneGraveyard"),
        WATCH.replace("ValidSource$ Spell", "ValidSource$ Spell.Red"),
        WATCH.replace("Execute$", "FirstTime$ True | Execute$"),
        WATCH.replace("Execute$", "Valiant$ True | Execute$"),
        WATCH.replace(
            "Poison | ValidTgts$ Opponent | Num$ 1",
            "Counter | Defined$ TriggeredSourceSA",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

const BOTH: &str = "Name:Test Mist Herald\nManaCost:0\nTypes:Creature Wizard\nPT:2/4\n\
 T:Mode$ BecomesTarget | ValidTarget$ Creature.YouCtrl+inZoneBattlefield,Spell.Creature+YouCtrl | ValidSource$ SpellAbility.OppCtrl | TriggerZones$ Battlefield | Execute$ More | TriggerDescription$ Text.\n\
 SVar:More:DB$ Draw\nOracle:Text.";
const STOP: &str = "Name:Test Mist Stop\nManaCost:0\nTypes:Instant\n\
 A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";

#[test]
fn creature_spells_qualify_only_for_an_opponents_spell_or_ability() {
    for (spell, opponent, draw) in [
        ("Test Mist Fox", true, true),
        ("Test Mist Fox", false, false),
        ("Test Mist Wand", true, false),
    ] {
        let mut sc = scene(BOTH);
        sc.turn(A, Step::PrecombatMain);
        sc.card(A, Hand, spell);
        sc.card(if opponent { B } else { A }, Hand, "Test Mist Stop");
        let mut s = Script::new(sc.build());
        let watch = s.find(A, Battlefield, NAME).unwrap();
        let text = rules_text(s.st.card_def(watch)).join(" ");
        assert!(text.contains("creature spell you control"), "{text}");
        s.cast(spell).pay();
        let on_stack = s.st.stack[0].id;
        if opponent {
            s.pass();
        }
        s.cast("Test Mist Stop").target_object(on_stack).pay();
        assert_eq!(s.st.stack.len(), 2 + usize::from(draw));
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut copy] {
            if draw {
                g.pass_all();
            }
            assert_eq!(g.st.player(A).drawn_this_turn, u32::from(draw));
            g.pass_all();
            assert!(g.st.stack.is_empty());
            assert!(g.find(A, Graveyard, spell).is_some());
        }
        assert_eq!(s.st.state_hash(), copy.st.state_hash());
    }
}

#[test]
fn count_distinct_creatures_including_the_watcher_and_ignore_other_controllers() {
    for distinct in [false, true] {
        let mut s = Script::new(scene(BOTH).build());
        let mine = s.find(A, Battlefield, "Test Mist Fox").unwrap();
        let mage = s.find(A, Battlefield, NAME).unwrap();
        let other = s.find(C, Battlefield, "Test Mist Fox").unwrap();
        s.cast("Test Mist Sparks")
            .target_object(mine)
            .target_object(if distinct { mage } else { mine })
            .pay();
        if distinct {
            assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
            s.respond(Response::Order(vec![0, 1])).pass_all();
        }
        s.pass_all().pass_all();
        s.cast("Test Mist Shot")
            .target_object(other)
            .pay()
            .pass_all();
        s.activate("Test Mist Wand")
            .target_object(mage)
            .pay()
            .pass_all()
            .pass_all();
        assert_eq!(s.st.player(A).drawn_this_turn, 2 + u32::from(distinct));
    }
}

#[test]
fn permanent_watcher_includes_artifacts_but_excludes_spells() {
    let watch = BOTH.replace(
        "Creature.YouCtrl+inZoneBattlefield,Spell.Creature+YouCtrl",
        "Permanent.YouCtrl+inZoneBattlefield",
    );
    let mut sc = scene(&watch);
    let wand = sc.card(A, Battlefield, "Test Mist Wand");
    sc.card(B, Hand, "Test Mist Dust");
    sc.card(A, Hand, "Test Mist Fox");
    sc.turn(A, Step::PrecombatMain);
    sc.card(C, Hand, "Test Mist Stop");
    let mut s = Script::new(sc.build());
    s.cast("Test Mist Fox").pay();
    let on_stack = s.st.stack[0].id;
    s.pass()
        .pass()
        .cast("Test Mist Stop")
        .target_object(on_stack)
        .pay()
        .pass_all();
    assert!(s.st.stack.is_empty());
    s.pass()
        .cast("Test Mist Dust")
        .target_object(wand)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 1);
}

#[test]
fn reject_mismatched_sources_targets_and_frequency() {
    for bad in [
        BOTH.replace("SpellAbility.OppCtrl", "SpellAbility.YouCtrl"),
        BOTH.replace("Spell.Creature+YouCtrl", "Spell.YouCtrl"),
        BOTH.replace(
            "SpellAbility.OppCtrl",
            "SpellAbility.OppCtrl | FirstTime$ True",
        ),
        BOTH.replace("inZoneBattlefield", "inZoneGraveyard"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

fn protect_others() -> String {
    WATCH.replace("ValidSource$ Spell", "ValidSource$ SpellAbility.OppCtrl")
        .replace("Oracle:Text.", "Oracle:Put a +1/+1 counter on target creature you control other than that creature.")
        .replace("Poison | ValidTgts$ Opponent | Num$ 1",
        "PutCounter | ValidTgts$ Creature.YouCtrl+NotDefinedTriggeredTarget | CounterType$ P1P1 | CounterNum$ 1")
}

#[test]
fn each_targeting_event_excludes_its_own_subject_even_after_resume() {
    use engine_core::{OptionDesc, stack::Target};
    for distinct in [false, true] {
        let mut s = Script::new(scene(&protect_others()).build());
        let fox = s.find(A, Battlefield, "Test Mist Fox").unwrap();
        let mage = s.find(A, Battlefield, NAME).unwrap();
        let text = rules_text(s.st.card_def(mage)).join(" ");
        assert!(
            text.contains("target creature you control other than that creature"),
            "{text}"
        );
        s.cast("Test Mist Sparks")
            .target_object(fox)
            .target_object(if distinct { mage } else { fox })
            .pay();
        if distinct {
            assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
            s.respond(Response::Order(vec![1, 0]));
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            for _ in 0..=usize::from(distinct) {
                assert_eq!(g.who(), A);
                let [
                    OptionDesc::Target {
                        target: Target::Object(only),
                    },
                ] = g.options()
                else {
                    panic!("{:?}", g.options())
                };
                let only = *only;
                assert!(only == fox || only == mage);
                assert_eq!(
                    g.st.stack.last().unwrap().subject,
                    Some(if only == fox { mage } else { fox })
                );
                g.target_object(only);
            }
            for _ in 0..2 + usize::from(distinct) {
                g.pass_all();
            }
            assert!(g.st.stack.is_empty());
            assert_eq!(chars(&g.st, mage).power, Some(3));
            assert_eq!(chars(&g.st, fox).power, Some(if distinct { 3 } else { 2 }));
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn opponent_abilities_trigger_and_only_the_new_target_needs_to_survive() {
    for kill_subject in [true, false] {
        let mut sc = scene(&protect_others());
        sc.card(A, Hand, "Test Mist Fade");
        let mut s = Script::new(sc.build());
        let fox = s.find(A, Battlefield, "Test Mist Fox").unwrap();
        let mage = s.find(A, Battlefield, NAME).unwrap();
        s.activate("Test Mist Wand").target_object(fox).pay();
        assert_eq!(s.options().len(), 1);
        s.target_object(mage);
        s.pass().pass();
        assert_eq!(s.who(), A);
        s.cast("Test Mist Fade")
            .target_object(if kill_subject { fox } else { mage })
            .pay();
        // A's own spell does not produce another trigger.
        assert_eq!(s.st.stack.len(), 3);
        s.pass_all().pass_all().pass_all();
        assert!(s.st.stack.is_empty());
        let last = if kill_subject { mage } else { fox };
        assert_eq!(
            chars(&s.st, last).power,
            Some(if kill_subject { 3 } else { 2 })
        );
        // No other creature is left to receive the counter.
        s.cast("Test Mist Shot").target_object(last).pay();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
    }
}

#[test]
fn exclusion_requires_the_targeting_event_and_an_individual_target() {
    let watch = protect_others();
    for bad in [
        watch.replace("ValidSource$ SpellAbility.OppCtrl", "ValidSource$ Spell"),
        watch.replace("CounterNum$ 1", "CounterNum$ 1 | TargetMax$ 2"),
        watch.replace("NotDefinedTriggeredTarget", "NotDefinedTriggeredSource"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
