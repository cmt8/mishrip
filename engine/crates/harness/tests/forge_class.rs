//! D-187. Invented Classes. See docs/rules-notes/d187-class.md.

use ai::HeuristicAgent;
use card_model::{AbilityDef, Condition, CounterKind};
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{Agent, Event, GameConfig, ObjectId, OptionDesc, PlayerId, player_view};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);

const SCHOOL: &str = "Name:Test Flight School\nManaCost:0\nTypes:Enchantment Class\n\
    K:Class:2:0:AddTrigger$ Lesson\n\
    SVar:Lesson:Mode$ ClassLevelGained | ClassLevel$ 2 | ValidCard$ Card.Self | TriggerZones$ Battlefield | Secondary$ True | Execute$ Gift | TriggerDescription$ Text.\n\
    SVar:Gift:DB$ GainLife | LifeAmount$ 3\n\
    K:Class:3:0:AddStaticAbility$ Practice\n\
    SVar:Practice:Mode$ Continuous | Affected$ Creature.YouCtrl | AddPower$ 2 | AddToughness$ 1 | Description$ Text.\nOracle:Text.";
const BIRD: &str = "Name:Test Gull\nManaCost:0\nTypes:Creature Bird\nPT:2/3\nOracle:";
const BOUNCE: &str = "Name:Test Vacate\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";

fn scenario(class: &str, extra: &[&str]) -> (Scenario, ObjectId) {
    let mut list = vec![class, BIRD, BOUNCE];
    list.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&list, &[]),
        187,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    let school = sc.card(A, Zone::Battlefield, "Test Flight School");
    (sc, school)
}

fn options(s: &Script, id: ObjectId) -> Vec<u8> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::ActivateAbility { source, ability } if *source == id => {
                match s.st.catalog.ability(*ability) {
                    AbilityDef::Activated {
                        only_if:
                            Some(Condition::ClassLevel {
                                level,
                                at_least: false,
                            }),
                        ..
                    } => Some(level + 1),
                    _ => None,
                }
            }
            _ => None,
        })
        .collect()
}

fn public_level(s: &Script, id: ObjectId) -> Option<u8> {
    player_view(&s.st, B)
        .battlefield
        .iter()
        .find(|o| o.id == id)
        .unwrap()
        .class_level
}

#[test]
fn only_the_next_level_can_be_paid_for_and_the_new_trigger_sees_its_own_level() {
    let (mut sc, school) = scenario(SCHOOL, &[]);
    let gull = sc.card(A, Zone::Battlefield, "Test Gull");
    let mut s = Script::new(sc.build());
    assert_eq!(public_level(&s, school), Some(1));
    assert_eq!(options(&s, school), [2]);
    s.activate("Test Flight School");
    assert_eq!(public_level(&s, school), Some(1));
    assert!(options(&s, school).is_empty());
    s.pass_all();
    assert_eq!(public_level(&s, school), Some(2));
    assert!(options(&s, school).is_empty());
    assert_eq!(s.st.player(A).life, 40);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 43);
    assert_eq!(options(&s, school), [3]);
    assert_eq!(chars(&s.st, gull).power, Some(2));
    s.activate("Test Flight School").pass_all();
    assert_eq!(public_level(&s, school), Some(3));
    assert!(options(&s, school).is_empty());
    assert_eq!(chars(&s.st, gull).power, Some(4));
    assert!(s.st.object(school).counters.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::ClassLevelChanged { .. })), 2);
}

#[test]
fn the_next_level_is_an_ordinary_sorcery_speed_activation_with_a_mana_cost() {
    let class = SCHOOL.replace("Class:2:0", "Class:2:1 G");
    for (step, lands, allowed) in [
        (Step::PrecombatMain, 1, false),
        (Step::PrecombatMain, 2, true),
        (Step::Upkeep, 2, false),
    ] {
        let (mut sc, school) = scenario(&class, &[]);
        sc.turn(A, step);
        let lands = sc.cards(A, Zone::Battlefield, &vec!["Forest"; lands]);
        let mut s = Script::new(sc.build());
        assert_eq!(options(&s, school) == [2], allowed);
        if allowed {
            s.activate("Test Flight School").pay();
            assert!(lands.iter().all(|id| s.st.object(*id).tapped));
            s.pass_all().pass_all();
            assert_eq!(public_level(&s, school), Some(2));
        }
    }
}

#[test]
fn a_second_class_has_its_own_level_and_its_own_trigger() {
    let (mut sc, school) = scenario(SCHOOL, &[]);
    let other = sc.card(A, Zone::Battlefield, "Test Flight School");
    let mut s = Script::new(sc.build());
    s.pick(
        "level",
        |_, o| matches!(o, OptionDesc::ActivateAbility {source,..} if *source==school),
    )
    .pass_all()
    .pass_all();
    assert_eq!(public_level(&s, other), Some(1));
    s.pick(
        "level",
        |_, o| matches!(o, OptionDesc::ActivateAbility {source,..} if *source==other),
    )
    .pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 46);
    assert_eq!(public_level(&s, school), Some(2));
    assert_eq!(public_level(&s, other), Some(2));
}

#[test]
fn a_copied_activation_sets_the_level_first_and_only_one_ability_triggers() {
    let echo = "Name:Test Rehearsal\nManaCost:0\nTypes:Instant\n\
        A:SP$ CopySpellAbility | TargetType$ Activated | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Copy target activated ability.";
    let (mut sc, school) = scenario(SCHOOL, &[echo]);
    sc.card(A, Zone::Hand, "Test Rehearsal");
    let mut s = Script::new(sc.build());
    s.activate("Test Flight School");
    let ability = s.st.stack[0].id;
    s.cast("Test Rehearsal")
        .target_object(ability)
        .pass_all()
        .pass_all();
    assert_eq!(public_level(&s, school), Some(2));
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 43);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::ClassLevelChanged { .. })), 1);
}

#[test]
fn returning_to_hand_ends_the_designation_and_a_pending_activation_loses_its_source() {
    let (mut sc, school) = scenario(SCHOOL, &[]);
    sc.card(A, Zone::Hand, "Test Vacate");
    let mut s = Script::new(sc.build());
    s.activate("Test Flight School")
        .pass_all()
        .pass_all()
        .activate("Test Flight School");
    s.cast("Test Vacate")
        .target_object(school)
        .pass_all()
        .pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::ClassLevelChanged { .. })), 1);
    s.cast("Test Flight School").pass_all();
    let new = s.find(A, Zone::Battlefield, "Test Flight School").unwrap();
    assert_ne!(new, school);
    assert_eq!(public_level(&s, new), Some(1));
    assert_eq!(options(&s, new), [2]);
}

#[test]
fn a_copy_of_the_permanent_starts_at_level_one() {
    let spell = "Name:Test Academy\nManaCost:0\nTypes:Instant\n\
        A:SP$ CopyPermanent | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
    let (mut sc, school) = scenario(SCHOOL, &[spell]);
    sc.card(A, Zone::Hand, "Test Academy");
    let mut s = Script::new(sc.build());
    s.activate("Test Flight School").pass_all().pass_all();
    s.cast("Test Academy").target_object(school).pass_all();
    let copy = player_view(&s.st, A)
        .battlefield
        .iter()
        .find(|o| o.id != school)
        .unwrap()
        .id;
    assert_eq!(public_level(&s, copy), Some(1));
    assert_eq!(public_level(&s, school), Some(2));
    assert_eq!(options(&s, copy), [2]);
}

#[test]
fn counters_are_independent_of_the_level_and_previous_grants_remain() {
    let both = SCHOOL
        .lines()
        .filter(|s| !s.starts_with("SVar:Lesson:") && !s.starts_with("SVar:Gift:"))
        .collect::<Vec<_>>()
        .join("\n")
        .replace(
            "Class:2:0:AddTrigger$ Lesson",
            "Class:2:0:AddStaticAbility$ Practice",
        );
    let (mut sc, school) = scenario(&both, &[]);
    let bird = sc.card(A, Zone::Battlefield, "Test Gull");
    sc.counters(school, CounterKind::CHARGE, 3);
    let mut s = Script::new(sc.build());
    assert_eq!(public_level(&s, school), Some(1));
    assert_eq!(chars(&s.st, bird).power, Some(2));
    s.activate("Test Flight School").pass_all();
    assert_eq!(chars(&s.st, bird).power, Some(4));
    s.activate("Test Flight School").pass_all();
    assert_eq!(chars(&s.st, bird).power, Some(6));
    assert_eq!(s.st.object(school).counters_of(CounterKind::CHARGE), 3);
}

#[test]
fn the_agent_spends_available_mana_on_an_unlocked_level() {
    let (sc, school) = scenario(SCHOOL, &[]);
    let mut s = Script::new(sc.build());
    let mut bot = HeuristicAgent::new(7, s.st.catalog.clone());
    let response = bot.decide(&player_view(&s.st, A), s.decision());
    s.respond(response).pass_all();
    assert_eq!(public_level(&s, school), Some(2));
}

#[test]
fn incomplete_levels_invalid_grants_and_unsupported_costs_fail_closed() {
    for bad in [
        SCHOOL.replace("Class:3:0", "Class:2:0"),
        SCHOOL.replace("Class:2:0", "Class:1:0"),
        SCHOOL.replace("Class:3:0", "Class:3:X"),
        SCHOOL.replace("Class:3:0", "Class:3:0 T"),
        SCHOOL.replace("Enchantment Class", "Enchantment"),
        SCHOOL.replace("ClassLevel$ 2", "ClassLevel$ 3"),
        SCHOOL.replace("Card.Self", "Card.YouCtrl"),
        SCHOOL.replace(
            "AddStaticAbility$ Practice",
            "AddStaticAbility$ Practice | Unsupported$ True",
        ),
        SCHOOL.replace(
            "AddStaticAbility$ Practice",
            "AddStaticAbility$ Practice | stray",
        ),
        SCHOOL.replace(
            "AddStaticAbility$ Practice",
            "AddStaticAbility$ Practice | AddStaticAbility$ Practice",
        ),
        SCHOOL.replace(
            "AddStaticAbility$ Practice",
            "AddStaticAbility$ Practice & Missing",
        ),
        SCHOOL.replace(
            "AddStaticAbility$ Practice",
            "AddStaticAbility$ Practice & ",
        ),
        SCHOOL.replace("AddPower$ 2", "AddPower$ 2 | Unsupported$ Yes"),
        SCHOOL.replace("K:Class:3:0:AddStaticAbility$ Practice\n", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn changing_control_before_resolution_gives_the_new_controller_the_trigger() {
    let take = "Name:Test Transfer\nManaCost:0\nTypes:Instant\n\
        A:SP$ GainControl | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
    let (mut sc, school) = scenario(SCHOOL, &[take]);
    sc.card(B, Zone::Hand, "Test Transfer");
    let mut s = Script::new(sc.build());
    s.activate("Test Flight School")
        .pass()
        .cast("Test Transfer")
        .target_object(school)
        .pass_all()
        .pass_all();
    assert_eq!(public_level(&s, school), Some(2));
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 40);
    assert_eq!(s.st.player(B).life, 43);
}

#[test]
fn losing_abilities_in_response_does_not_prevent_the_change_but_suppresses_the_trigger() {
    let hush = "Name:Test Locked Wing\nManaCost:0\nTypes:Instant\n\
        A:SP$ Animate | ValidTgts$ Permanent | RemoveAllAbilities$ True | SpellDescription$ Text.\nOracle:Text.";
    let (mut sc, school) = scenario(SCHOOL, &[hush]);
    sc.card(A, Zone::Hand, "Test Locked Wing");
    let mut s = Script::new(sc.build());
    s.activate("Test Flight School")
        .cast("Test Locked Wing")
        .target_object(school)
        .pass_all()
        .pass_all();
    assert_eq!(public_level(&s, school), Some(2));
    assert!(s.st.stack.is_empty());
    assert!(options(&s, school).is_empty());
    assert_eq!(s.st.player(A).life, 40);
}

#[test]
fn level_text_is_compared_against_printed_rules() {
    let printed = SCHOOL.replace(
        "Oracle:Text.",
        "Oracle:When this Class becomes level 2, you gain 3 life.",
    );
    assert!(forge_test_blockers(&printed).is_empty());
    let wrong = SCHOOL.replace(
        "Oracle:Text.",
        "Oracle:When this Class becomes level 2, this Class deals 3 damage to any target.",
    );
    assert!(forge_test_blockers(&wrong).contains(&"oracle:says damage".to_string()));
}

#[test]
fn one_section_may_grant_multiple_abilities_and_the_next_a_replacement() {
    let class=SCHOOL
        .replace("AddTrigger$ Lesson","AddTrigger$ Lesson | AddStaticAbility$ Practice")
        .replace("Class:3:0:AddStaticAbility$ Practice", "Class:3:0:AddReplacementEffect$ Extra")
        .replace("Oracle:Text.", "SVar:Extra:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ More | Description$ Text.\n\
            SVar:More:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\n\
            SVar:X:ReplaceCount$CounterNum/Twice\nOracle:Text.");
    let charge = "Name:Test Recharge\nManaCost:0\nTypes:Instant\n\
        A:SP$ PutCounter | ValidTgts$ Permanent | CounterType$ CHARGE | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let (mut sc, school) = scenario(&class, &[charge]);
    let bird = sc.card(A, Zone::Battlefield, "Test Gull");
    sc.cards(A, Zone::Hand, &["Test Recharge"; 2]);
    let mut s = Script::new(sc.build());
    s.activate("Test Flight School").pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 43);
    assert_eq!(chars(&s.st, bird).power, Some(4));
    s.cast("Test Recharge").target_object(school).pass_all();
    assert_eq!(s.st.object(school).counters_of(CounterKind::CHARGE), 1);
    s.activate("Test Flight School").pass_all();
    s.cast("Test Recharge").target_object(school).pass_all();
    assert_eq!(s.st.object(school).counters_of(CounterKind::CHARGE), 3);
    assert_eq!(chars(&s.st, bird).power, Some(4));
}

#[test]
fn a_class_section_can_grant_ward_to_each_qualifying_permanent() {
    let school = SCHOOL.replace(
        "AddPower$ 2 | AddToughness$ 1",
        "AddKeyword$ Ward:2 | Secondary$ True",
    );
    for (level, counter, expected) in [(2, true, false), (3, false, false), (3, true, true)] {
        let class = school.replace("Creature.YouCtrl", "Creature.YouCtrl+HasCounters");
        let (mut sc, _) = scenario(&class, &[]);
        let bird = sc.card(A, Zone::Battlefield, "Test Gull");
        if counter {
            sc.counters(bird, CounterKind::CHARGE, 1);
        }
        sc.cards(B, Zone::Battlefield, &["Forest"; 2]);
        sc.card(B, Zone::Hand, "Test Vacate");
        let mut s = Script::new(sc.build());
        s.activate("Test Flight School").pass_all().pass_all();
        if level == 3 {
            s.activate("Test Flight School").pass_all();
        }
        s.pass().cast("Test Vacate").target_object(bird);
        assert_eq!(s.st.stack.len(), if expected { 2 } else { 1 });
        if expected {
            let view = player_view(&s.st, B);
            let ward = &view.stack[1];
            assert_eq!((ward.controller, ward.ability_of), (A, Some(bird)));
            let spell = s.st.stack[0].id;
            s.pass_all();
            assert_eq!(
                s.kind(),
                engine_core::ChoiceKind::PayToSave { at_stake: spell }
            );
            assert_eq!(s.who(), B);
            assert!(s.has(|_,o|matches!(o,OptionDesc::PayCost {cost} if card_model::describe::cost_text(cost)=="{2}")));
            s.pick("decline", |_, o| *o == OptionDesc::Decline);
            assert!(s.st.stack.is_empty());
            assert!(s.st.still_there(bird));
        }
    }
}

#[test]
fn temporary_ward_may_be_paid_with_life() {
    let shelter = "Name:Test Overhang\nManaCost:0\nTypes:Instant\n\
        A:SP$ Pump | ValidTgts$ Creature | KW$ Ward:PayLife<2> | SpellDescription$ Text.\nOracle:Text.";
    let (mut sc, _) = scenario(SCHOOL, &[shelter]);
    let bird = sc.card(A, Zone::Battlefield, "Test Gull");
    sc.card(A, Zone::Hand, "Test Overhang");
    sc.card(B, Zone::Hand, "Test Vacate");
    let mut s = Script::new(sc.build());
    s.cast("Test Overhang")
        .target_object(bird)
        .pass_all()
        .pass()
        .cast("Test Vacate")
        .target_object(bird)
        .pass_all();
    assert_eq!(s.who(), B);
    s.pick(
        "life",
        |_, o| matches!(o,OptionDesc::PayCost {cost} if cost.life==2),
    );
    assert_eq!(s.st.player(B).life, 38);
    s.pass_all();
    assert!(!s.st.still_there(bird));
}

#[test]
fn malformed_and_unsupported_ward_grants_stay_blocked() {
    for cost in ["X", "T", "1:2", "Sac<1/CARDNAME>", "", "Missing<1>"] {
        let class = SCHOOL.replace(
            "AddPower$ 2 | AddToughness$ 1",
            &format!("AddKeyword$ Ward:{cost}"),
        );
        assert!(!forge_test_blockers(&class).is_empty(), "{cost}");
    }
}

const GROW: &str = "Name:Test Waking Oak\nManaCost:0\nTypes:Instant\n\
    A:SP$ Animate | ValidTgts$ Land.YouCtrl | Types$ Creature | Duration$ Permanent | Keywords$ Haste & Ward:1 | staticAbilities$ Grow | SpellDescription$ Text.\n\
    SVar:Grow:Mode$ Continuous | EffectZone$ All | CharacteristicDefining$ True | SetPower$ X | SetToughness$ X | Description$ Text.\n\
    SVar:X:Count$Valid Land.YouCtrl\nOracle:Target land you control becomes a creature.";

#[test]
fn a_granted_stat_setting_ability_counts_lands_continuously_and_uses_layer_seven_b() {
    let fixed = "Name:Test Training Oak\nManaCost:0\nTypes:Instant\n\
        A:SP$ Animate | ValidTgts$ Land.YouCtrl | Types$ Creature | Power$ 5 | Toughness$ 6 | SpellDescription$ Text.\nOracle:Target land you control becomes a creature.";
    let (mut sc, _) = scenario(SCHOOL, &[GROW, fixed]);
    let oak = sc.card(A, Zone::Battlefield, "Forest");
    sc.counters(oak, CounterKind::PlusOne, 1);
    sc.card(B, Zone::Battlefield, "Forest");
    sc.card(B, Zone::Hand, "Test Vacate");
    sc.cards(
        A,
        Zone::Hand,
        &["Test Waking Oak", "Test Training Oak", "Forest"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Training Oak").target_object(oak).pass_all();
    assert_eq!(chars(&s.st, oak).power, Some(6));
    s.cast("Test Waking Oak").target_object(oak).pass_all();
    // The later layer 7b setting effect wins, then the counter applies.
    assert_eq!(chars(&s.st, oak).power, Some(2));
    s.pick("play land", |_, o| matches!(o, OptionDesc::PlayLand { .. }));
    let c = chars(&s.st, oak);
    assert_eq!((c.power, c.toughness), (Some(3), Some(3)));
    s.pass().cast("Test Vacate").target_object(oak);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert!(s.has(|_,o|matches!(o,OptionDesc::PayCost {cost} if card_model::describe::cost_text(cost)=="{1}")));
}

#[test]
fn granted_base_stats_do_not_bypass_the_layer_count_guard() {
    for bad in [
        GROW.replace(
            "CharacteristicDefining$ True",
            "CharacteristicDefining$ False",
        ),
        GROW.replace("EffectZone$ All", "EffectZone$ Graveyard"),
        GROW.replace(" | SetPower$ X | SetToughness$ X", ""),
        GROW.replace(
            "Land.YouCtrl\nOracle:",
            "Creature.YouCtrl+powerGE2\nOracle:",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
