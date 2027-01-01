//! D-1098. A remembered hit differs from remembering a target.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{Event, GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Amber Spark";
const SPARK:&str="Name:Test Amber Spark
ManaCost:0
Types:Instant
A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | RememberDamaged$ True | ReplaceDyingDefined$ Remembered | SubAbility$ Clear | SpellDescription$ Text.
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
const BIRD: &str = "Name:Test Amber Bird\nManaCost:1\nTypes:Creature Bird\nPT:1/3\nOracle:Text.";
const SAGE: &str = "Name:Test Amber Sage\nManaCost:2\nTypes:Legendary Planeswalker Ajani\nLoyalty:2\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Amber Crack\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const GUARD: &str = "Name:Test Amber Guard\nManaCost:0\nTypes:Creature Soldier\nPT:1/2\n\
R:Event$ DamageDone | ActiveZones$ Battlefield | ValidTarget$ You | DamageTarget$ Self | ReplaceWith$ Shift | Description$ Text.\n\
SVar:Shift:DB$ ReplaceEffect | VarName$ Affected | VarType$ Card | VarValue$ Self\nOracle:Text.";
const STONE: &str = "Name:Test Amber Stone\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Creature | Types$ Enchantment | RemoveCardTypes$ True | RemoveCreatureTypes$ True | Duration$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const GUARD_ONE: &str = "Name:Test Amber Glass\nManaCost:0\nTypes:Instant\nA:SP$ PreventDamage | ValidTgts$ Any | Amount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BLINK: &str = "Name:Test Amber Flash\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ Return | SpellDescription$ Text.\n\
SVar:Return:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | SubAbility$ Forget\n\
SVar:Forget:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
fn scene(spark: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[spark, BIRD, SAGE, KILL, GUARD, STONE, GUARD_ONE, BLINK],
            &[],
        ),
        1098,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::End);
    sc.cards(A, Hand, &[NAME, "Test Amber Crack"]);
    sc
}
fn only_creatures() -> String {
    SPARK.replace("Defined$ Remembered", "Defined$ Remembered.Creature")
}
#[test]
fn redirected_damage_marks_the_actual_recipient_before_lethal_damage_is_checked() {
    let mut sc = scene(SPARK);
    sc.card(B, Battlefield, "Test Amber Guard");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("a permanent dealt damage this way would die this turn"),
        "{text}"
    );
    s.cast(NAME).target_player(B).pass_all();
    assert_eq!(s.st.player(B).life, 40);
    assert!(s.find(B, Exile, "Test Amber Guard").is_some());
}
#[test]
fn full_prevention_marks_nothing_partial_prevention_still_marks_the_creature() {
    for (shield, partial) in [(true, false), (false, true), (false, false)] {
        let mut sc = scene(SPARK);
        let bird = sc.card(B, Battlefield, "Test Amber Bird");
        if shield {
            sc.counters(bird, CounterKind::SHIELD, 1);
        }
        if partial {
            sc.card(A, Hand, "Test Amber Glass");
        }
        let mut s = Script::new(sc.build());
        if partial {
            s.cast("Test Amber Glass").target_object(bird).pass_all();
        }
        s.cast(NAME).target_object(bird).pass_all();
        let dealt = s
            .events
            .iter()
            .filter_map(|e| match e {
                Event::DamageDealt { amount, .. } => Some(*amount),
                _ => None,
            })
            .sum::<u32>();
        assert_eq!(
            dealt,
            if shield {
                0
            } else if partial {
                1
            } else {
                2
            }
        );
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        for game in [&mut s, &mut copy] {
            game.cast("Test Amber Crack").target_object(bird).pass_all();
            assert!(
                game.find(B, if shield { Graveyard } else { Exile }, "Test Amber Bird")
                    .is_some()
            );
        }
        assert_eq!(s.st.state_hash(), copy.st.state_hash());
    }
}
#[test]
fn only_the_permanent_version_exiles_a_planeswalker_losing_its_last_loyalty() {
    for creature in [false, true] {
        let spell = only_creatures();
        let mut sc = scene(if creature { &spell } else { SPARK });
        let sage = sc.card(B, Battlefield, "Test Amber Sage");
        sc.counters(sage, CounterKind::LOYALTY, 2);
        let mut s = Script::new(sc.build());
        s.cast(NAME).target_object(sage).pass_all();
        assert!(
            s.find(
                B,
                if creature { Graveyard } else { Exile },
                "Test Amber Sage"
            )
            .is_some()
        );
    }
}
#[test]
fn creature_filter_is_checked_at_the_death() {
    for change in [false, true] {
        let mut sc = scene(&only_creatures());
        let bird = sc.card(B, Battlefield, "Test Amber Bird");
        sc.card(A, Hand, "Test Amber Stone");
        let mut s = Script::new(sc.build());
        s.cast(NAME).target_object(bird).pass_all();
        if change {
            s.cast("Test Amber Stone").target_object(bird).pass_all();
        }
        s.cast("Test Amber Crack").target_object(bird).pass_all();
        assert!(
            s.find(B, if change { Graveyard } else { Exile }, "Test Amber Bird")
                .is_some()
        );
    }
}
#[test]
fn neither_a_blink_nor_cleanup_preserves_the_mark() {
    for blink in [true, false] {
        let mut sc = scene(SPARK);
        let bird = sc.card(B, Battlefield, "Test Amber Bird");
        sc.card(A, Hand, "Test Amber Flash");
        let mut s = Script::new(sc.build());
        s.cast(NAME).target_object(bird).pass_all();
        if blink {
            s.cast("Test Amber Flash").target_object(bird).pass_all();
            assert_ne!(s.find(B, Battlefield, "Test Amber Bird"), Some(bird));
        } else {
            s.pass_all();
            assert_eq!(s.st.turn.active, B);
            s.pass();
        }
        s.cast("Test Amber Crack")
            .target("Test Amber Bird")
            .pass_all();
        assert!(s.find(B, Graveyard, "Test Amber Bird").is_some());
    }
}
#[test]
fn x_zero_still_shuffles_the_spell_without_marking_the_target() {
    let spell=only_creatures().replace("ManaCost:0","ManaCost:X").replace("NumDmg$ 2","NumDmg$ X")
        .replace("ClearRemembered$ True","ClearRemembered$ True | SubAbility$ Mix\nSVar:Mix:DB$ ChangeZone | Defined$ Parent | Origin$ Stack | Destination$ Library | Shuffle$ True\nSVar:X:Count$xPaid");
    for x in [0, 1] {
        let mut sc = scene(&spell);
        sc.card(A, Battlefield, "Forest");
        let bird = sc.card(B, Battlefield, "Test Amber Bird");
        let mut s = Script::new(sc.build());
        s.cast(NAME).x(x).target_object(bird).pay().pass_all();
        assert!(s.find(A, Library, NAME).is_some());
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
        s.cast("Test Amber Crack").target_object(bird).pass_all();
        assert!(
            s.find(B, if x == 0 { Graveyard } else { Exile }, "Test Amber Bird")
                .is_some()
        );
    }
}
#[test]
fn missing_damage_binding_cleanup_or_wrong_destination_stays_blocked() {
    for bad in [
        SPARK.replace("RememberDamaged$ True | ", ""),
        SPARK.replace("RememberDamaged$ True", "RememberDamaged$ False"),
        SPARK.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        SPARK.replace("Defined$ Remembered", "Defined$ Remembered.Artifact"),
        SPARK.replace(
            "Defined$ Remembered",
            "Defined$ Remembered | ReplaceDyingZone$ Hand",
        ),
        SPARK.replace("Defined$ Remembered", "Defined$ Targeted"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-1517. A bargained spell marks the damage it actually dealt.
const BLAZE: &str = "Name:Test Amber Spark\nManaCost:0\nTypes:Instant\nK:Bargain\n\
A:SP$ DealDamage | ValidTgts$ Creature,Planeswalker | NumDmg$ X | RememberDamaged$ True | ReplaceDyingDefined$ Remembered | SubAbility$ Look | SpellDescription$ Text.\n\
SVar:Look:DB$ Scry | ScryNum$ 1 | Condition$ Bargain | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nSVar:X:Count$Bargain.3.2\nOracle:Text.";
const SHARD: &str = "Name:Test Amber Shard\nManaCost:0\nTypes:Artifact\nOracle:Text.";

fn blaze_scene(script: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[script, SHARD, BIRD, SAGE, KILL], &[]),
        1517,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &[NAME, "Test Amber Crack"]);
    sc.card(A, Battlefield, "Test Amber Shard");
    sc
}

fn cast_amber(s: &mut Script, id: engine_core::ObjectId, bargain: bool) {
    use engine_core::OptionDesc;
    s.cast(NAME);
    s.pick("bargain", |_, o| {
        if bargain {
            matches!(o, OptionDesc::PayCost { .. })
        } else {
            *o == OptionDesc::Decline
        }
    });
    s.target_object(id).pay();
    if bargain && s.has(|_, o| matches!(o, OptionDesc::Card { .. })) {
        s.pick(
            "sacrifice",
            |g, o| matches!(o,OptionDesc::Card{card} if g.name(*card)=="Test Amber Shard"),
        );
    }
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.find(A, Graveyard, "Test Amber Shard").is_some(), bargain);
}

#[test]
fn bargain_increases_damage_and_scry_is_independent_of_prevention() {
    use engine_core::{ChoiceKind, Response};
    for (bargain, shield) in [(true, false), (false, false), (true, true), (false, true)] {
        let mut sc = blaze_scene(BLAZE);
        let bird = sc.card(B, Battlefield, "Test Amber Bird");
        if shield {
            sc.counters(bird, CounterKind::SHIELD, 1);
        }
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap()))
            .join(" ")
            .to_lowercase();
        assert!(
            text.contains("bargained")
                && text.contains("scry")
                && text.contains("would die this turn"),
            "{text}"
        );
        cast_amber(&mut s, bird, bargain);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            if bargain {
                assert_eq!((g.who(), g.kind()), (A, ChoiceKind::ScryBottom));
                g.respond(Response::Pick(vec![]));
            }
            assert_eq!(g.kind(), ChoiceKind::Priority);
            if shield || !bargain {
                assert_eq!(g.st.object(bird).damage_marked, if shield { 0 } else { 2 });
                g.cast("Test Amber Crack").target_object(bird).pass_all();
            }
            assert!(
                g.find(B, if shield { Graveyard } else { Exile }, "Test Amber Bird")
                    .is_some()
            );
        }
        assert_eq!(save_json(&s.st), save_json(&saved.st));
    }
}

#[test]
fn bargained_spell_loses_its_only_target_or_exiles_a_damaged_planeswalker() {
    for remove in [false, true] {
        let mut sc = blaze_scene(BLAZE);
        let sage = sc.card(B, Battlefield, "Test Amber Sage");
        sc.counters(sage, CounterKind::LOYALTY, 2);
        let mut s = Script::new(sc.build());
        cast_amber(&mut s, sage, remove);
        if remove {
            s.cast("Test Amber Crack").target_object(sage).pass_all();
        }
        s.pass_all();
        assert_eq!(s.kind(), engine_core::ChoiceKind::Priority);
        assert!(
            s.find(B, if remove { Graveyard } else { Exile }, "Test Amber Sage")
                .is_some()
        );
    }
}

#[test]
fn conditional_scry_needs_the_bargain_choice_and_local_memory() {
    for bad in [
        BLAZE.replace("K:Bargain\n", ""),
        BLAZE.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        BLAZE.replace(
            "Condition$ Bargain",
            "Condition$ Bargain | ValidTgts$ Player",
        ),
        BLAZE.replace("Count$Bargain.3.2", "Count$Bargain.3.X"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

const DEEP_LOOK: &str = "Name:Test Amber Spark\nManaCost:0\nTypes:Instant\nK:Bargain\n\
A:SP$ Dig | DigNum$ X | ChangeNum$ 2 | RestRandomOrder$ True | SpellDescription$ Text.\n\
SVar:X:Count$Bargained.6.3\nOracle:Put the rest on the bottom in a random order.";
const WEAKEN: &str = "Name:Test Amber Spark\nManaCost:0\nTypes:Instant\nK:Bargain\n\
A:SP$ Pump | ValidTgts$ Creature | NumAtt$ -X | NumDef$ -X | IsCurse$ True | SpellDescription$ Text.\n\
SVar:X:Count$Bargained.3.1\nOracle:Text.";
const BLOCKADE: &str = "Name:Test Amber Spark\nManaCost:0\nTypes:Instant\nK:Bargain\n\
A:SP$ DealDamage | ValidTgts$ Creature.attacking,Creature.blocking | NumDmg$ 1 | SubAbility$ Break | ConditionCheckSVar$ Bought | ConditionSVarCompare$ EQ0 | SpellDescription$ Text.\n\
SVar:Break:DB$ Destroy | Defined$ Targeted | ConditionCheckSVar$ Bought\nSVar:Bought:Count$Bargained.1.0\nOracle:Text.";

#[test]
fn bargain_can_change_the_depth_of_a_look_or_the_size_of_one_modifier() {
    use engine_core::{OptionDesc, Response};
    for paid in [true, false] {
        let mut s = Script::new(blaze_scene(DEEP_LOOK).build());
        s.cast(NAME)
            .pick("bargain", |_, o| {
                if paid {
                    matches!(o, OptionDesc::PayCost { .. })
                } else {
                    *o == OptionDesc::Decline
                }
            })
            .pay();
        if paid {
            s.pick(
                "sacrifice",
                |g, o| matches!(o,OptionDesc::Card{card} if g.name(*card)=="Test Amber Shard"),
            );
        }
        s.pass_all();
        assert_eq!(s.options().len(), if paid { 6 } else { 3 });
        s.respond(Response::Pick(vec![0, 2]));
        assert_eq!(s.st.zones.list(Hand, A).len(), 3);
        let mut sc = blaze_scene(WEAKEN);
        let bird = sc.card(B, Battlefield, "Test Amber Bird");
        let mut s = Script::new(sc.build());
        cast_amber(&mut s, bird, paid);
        s.pass_all();
        if paid {
            assert!(s.find(B, Graveyard, "Test Amber Bird").is_some());
        } else {
            let c = engine_core::layers::chars(&s.st, bird);
            assert_eq!((c.power, c.toughness), (Some(0), Some(2)));
        }
    }
}

#[test]
fn bargain_can_replace_damage_with_destruction_of_the_same_attacker() {
    for paid in [true, false] {
        let mut sc = blaze_scene(BLOCKADE);
        let bird = sc.card(A, Battlefield, "Test Amber Bird");
        sc.turn(A, Step::BeginningOfCombat);
        let mut s = Script::new(sc.build());
        s.pass_all().pick("attack", |_, o| {
            matches!(o, engine_core::OptionDesc::Attack { defender: B, .. })
        });
        cast_amber(&mut s, bird, paid);
        s.pass_all();
        assert_eq!(
            s.count(|e| matches!(e, Event::DamageDealt { .. })),
            usize::from(!paid)
        );
        if paid {
            assert!(s.find(A, Graveyard, "Test Amber Bird").is_some());
        } else {
            assert_eq!(s.st.object(bird).damage_marked, 1);
        }
    }
}

#[test]
fn bargain_can_scale_damage_without_changing_the_announced_x() {
    use engine_core::OptionDesc;
    let flare = "Name:Test Amber Spark\nManaCost:X\nTypes:Instant\nK:Bargain\n\
A:SP$ DealDamage | ValidTgts$ Creature,Planeswalker | NumDmg$ Power | SpellDescription$ Text.\n\
SVar:Y:Count$Bargained.2.1\nSVar:Power:SVar$X/Times.Y\nSVar:X:Count$xPaid\nOracle:Text.";
    for paid in [true, false] {
        let mut sc = blaze_scene(flare);
        sc.cards(A, Battlefield, &["Island"; 2]);
        let bird = sc.card(B, Battlefield, "Test Amber Bird");
        let mut s = Script::new(sc.build());
        s.cast(NAME);
        if s.kind() == engine_core::ChoiceKind::ChooseX {
            s.x(2);
        }
        s.pick("bargain", |_, o| {
            if paid {
                matches!(o, OptionDesc::PayCost { .. })
            } else {
                *o == OptionDesc::Decline
            }
        });
        if s.kind() == engine_core::ChoiceKind::ChooseX {
            s.x(2);
        }
        s.target_object(bird).pay();
        if paid && s.has(|_, o| matches!(o, OptionDesc::Card { .. })) {
            s.pick(
                "shard",
                |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Test Amber Shard"),
            )
            .pay();
        }
        assert_eq!(s.st.stack[0].x, 2);
        s.pass_all();
        assert!(
            s.events
                .iter()
                .any(|e| matches!(e,Event::DamageDealt{amount,..} if *amount==if paid {4}else{2}))
        );
    }
    assert!(!forge_test_blockers(&flare.replace("ManaCost:X", "ManaCost:2")).is_empty());
}
