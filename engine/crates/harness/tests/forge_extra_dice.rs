//! D-1150. A single die batch through the replacement pipeline.
use ai::HeuristicAgent;
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    Agent, ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response,
    client::{EventView, Seat},
    layers::chars,
    mana::ManaType::Green,
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Bright Charm";
const GUIDE: &str = "Name:Test Bright Charm\nManaCost:1\nTypes:Artifact\n\
 R:Event$ RollDice | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ More | Description$ Text.\n\
 SVar:More:DB$ ReplaceEffect | VarName$ Number | VarValue$ ReplaceCount$Number/Plus.1 | SubAbility$ Less\n\
 SVar:Less:DB$ ReplaceEffect | VarName$ Ignore | VarValue$ ReplaceCount$Ignore/Plus.1\nOracle:Text.";
const CAST: &str = "Test Bright Stones";
const ROLL: &str = "Name:Test Bright Stones\nManaCost:0\nTypes:Instant\n\
 A:SP$ RollDice | Sides$ 6 | Amount$ 2 | Modifier$ 2 | ResultSVar$ Score | SubAbility$ Gain | SpellDescription$ Text.\n\
 SVar:Gain:DB$ GainLife | LifeAmount$ Score\nOracle:Text.";
const CUB: &str = "Name:Test Bright Cub\nManaCost:G\nTypes:Creature Bear\nPT:2/2\nOracle:";
const MANA: &str = "Name:Test Bright Mill\nManaCost:2\nTypes:Artifact\n\
 A:AB$ Mana | Cost$ T | Produced$ Any | SubAbility$ Dice | SpellDescription$ Text.\n\
 SVar:Dice:DB$ RollDice | Sides$ 1\nOracle:Text.";
const EACH: &str = "Name:Test Bright Glass\nManaCost:1\nTypes:Artifact\n\
 T:Mode$ RolledDie | ValidPlayer$ You | ValidResult$ GE1 | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
 SVar:Gain:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
fn scene(charm: &str, roll: &str, seed: u64) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[charm, roll, CUB, MANA, EACH], &[]),
        seed,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
        sc.cards(p, Hand, &[CAST, CAST]);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn watcher() -> String {
    GUIDE.replace("Types:Artifact","Types:Creature Cat\nPT:1/3").replace("Oracle:Text.",
    "T:Mode$ RolledDieOnce | TriggerZones$ Battlefield | ValidPlayer$ You | Execute$ Grow | TriggerDescription$ Text.\n\
    SVar:Grow:DB$ PutCounter | CounterType$ P1P1\nOracle:Text.")
}
fn retained(events: &[Event]) -> Vec<u32> {
    events
        .iter()
        .find_map(|e| match e {
            Event::DiceRolled { natural, .. } => Some(natural.clone()),
            _ => None,
        })
        .unwrap()
}
fn ignored(events: &[Event]) -> Vec<(u32, u32)> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::DieIgnored { position, face, .. } => Some((*position, *face)),
            _ => None,
        })
        .collect()
}
#[test]
fn two_replacements_add_two_dice_to_the_batch_and_leave_the_highest_two() {
    for seed in 1150..1162 {
        let mut control =
            Script::new(scene(GUIDE, &ROLL.replace("Amount$ 2", "Amount$ 4"), seed).build());
        control.cast(CAST).pass_all();
        let original = retained(&control.events);
        let mut sc = scene(GUIDE, ROLL, seed);
        sc.card(A, Battlefield, NAME);
        let other = sc.card(A, Battlefield, NAME);
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(other)).join(" ");
        assert!(
            words.contains("roll that many dice plus one and ignore the lowest roll"),
            "{words}"
        );
        s.cast(CAST).pass_all();
        assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseReplacement, A));
        assert_eq!(s.options().len(), 2);
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pick(
            "second source",
            |_, o| matches!(o,OptionDesc::Replacement{source,..} if *source==other),
        );
        while s.kind() == ChoiceKind::IgnoreLowest {
            s.respond(Response::Pick(vec![0]));
        }
        let removed = ignored(&s.events);
        assert_eq!(removed.len(), 2);
        assert_ne!(removed[0].0, removed[1].0);
        let mut expected = original
            .into_iter()
            .enumerate()
            .map(|(i, n)| (i as u32 + 1, n))
            .collect::<Vec<_>>();
        for die in removed {
            assert_eq!(Some(die.1), expected.iter().map(|d| d.1).min());
            assert!(expected.contains(&die));
            expected.retain(|d| *d != die);
        }
        let kept = retained(&s.events);
        assert_eq!(kept, expected.into_iter().map(|d| d.1).collect::<Vec<_>>());
        assert_eq!(s.st.player(A).life, 24 + kept.iter().sum::<u32>() as i32);
    }
}
#[test]
fn ties_are_public_decisions_and_ignored_dice_do_not_trigger() {
    let mut sc = scene(&watcher(), &ROLL.replace("Sides$ 6", "Sides$ 1"), 1150);
    let charm = sc.card(A, Battlefield, NAME);
    sc.card(A, Battlefield, "Test Bright Glass");
    let mut s = Script::new(sc.build());
    let mut spectator = EventView::new(&s.st, Seat::Spectator);
    s.cast(CAST).pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::IgnoreLowest, A));
    assert_eq!(
        s.options(),
        (1..=3)
            .map(|position| OptionDesc::IgnoreDie { position, face: 1 })
            .collect::<Vec<_>>()
    );
    assert_eq!(s.count(|e| matches!(e, Event::DiceRolled { .. })), 0);
    let before = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![3])).is_err());
    assert_eq!(before, s.st.state_hash());
    let mut bot = HeuristicAgent::new(1150, s.st.catalog.clone());
    let ai = bot.decide(&player_view(&s.st, A), s.decision());
    assert!(s.decision().validate(&ai).is_ok());
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        g.respond(Response::Pick(vec![1]));
        assert_eq!(g.st.player(A).life, 26);
        assert_eq!(g.kind(), ChoiceKind::OrderTriggers);
        assert_eq!(g.options().len(), 3);
        g.respond(Response::Order(vec![0, 1, 2]))
            .pass_all()
            .pass_all()
            .pass_all();
        assert_eq!(g.st.object(charm).counters_of(CounterKind::PlusOne), 1);
        assert_eq!(g.st.player(A).life, 28);
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    let public = spectator.redact(&s.events);
    assert_eq!(ignored(&public), [(2, 1)]);
    assert_eq!(retained(&public), [1, 1]);
}
#[test]
fn ties_remember_original_positions_across_multiple_ignores() {
    let mut sc = scene(GUIDE, &ROLL.replace("Sides$ 6", "Sides$ 1"), 1150);
    sc.cards(A, Battlefield, &[NAME, NAME]);
    let mut s = Script::new(sc.build());
    s.cast(CAST).pass_all().respond(Response::Pick(vec![0]));
    assert_eq!(s.options().len(), 4);
    s.respond(Response::Pick(vec![1]));
    assert_eq!(
        s.options(),
        [1, 3, 4].map(|position| OptionDesc::IgnoreDie { position, face: 1 })
    );
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.respond(Response::Pick(vec![2]));
    assert_eq!(ignored(&s.events), [(2, 1), (4, 1)]);
    assert_eq!(retained(&s.events), [1, 1]);
}
#[test]
fn mana_roll_finishes_before_casting_and_places_its_trigger_above_the_spell() {
    let mut sc = scene(&watcher(), ROLL, 1150);
    let charm = sc.card(A, Battlefield, NAME);
    sc.card(A, Battlefield, "Test Bright Mill");
    sc.card(A, Hand, "Test Bright Cub");
    let mut s = Script::new(sc.build());
    s.cast("Test Bright Cub").tap("Test Bright Mill", Green);
    assert_eq!(s.kind(), ChoiceKind::IgnoreLowest);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(s.st.object(charm).counters_of(CounterKind::PlusOne), 0);
    assert_eq!(retained(&s.events), [1]);
    s.pass_all().pass_all();
    assert_eq!(s.st.object(charm).counters_of(CounterKind::PlusOne), 1);
    assert!(s.find(A, Battlefield, "Test Bright Cub").is_some());
}
#[test]
fn opponents_dice_are_unchanged_and_class_triggers_start_at_level_two() {
    let class=GUIDE.replace("Types:Artifact","Types:Enchantment Class").replace("Oracle:Text.",
        "K:Class:2:0:AddTrigger$ Prize\n\
         SVar:Prize:Mode$ RolledDieOnce | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Boost | Secondary$ True | TriggerDescription$ Text.\n\
         SVar:Boost:DB$ Pump | ValidTgts$ Creature.YouCtrl | NumAtt$ +2 | KW$ Menace\n\
         K:Class:3:0:AddStaticAbility$ Fast\n\
         SVar:Fast:Mode$ Continuous | Affected$ Creature.YouCtrl | EffectZone$ Battlefield | AddKeyword$ Haste | Secondary$ True | Description$ Text.\nOracle:Target creature you control gets +2/+0 and gains menace until end of turn.");
    let mut sc = scene(&class, &ROLL.replace("Sides$ 6", "Sides$ 1"), 1150);
    sc.card(A, Battlefield, NAME);
    let cub = sc.card(A, Battlefield, "Test Bright Cub");
    let mut s = Script::new(sc.build());
    s.pass().cast(CAST).pass_all();
    assert!(ignored(&s.events).is_empty());
    assert_eq!(s.st.player(B).life, 26);
    s.cast(CAST).pass_all().respond(Response::Pick(vec![1]));
    assert!(s.st.stack.is_empty());
    s.activate(NAME).pass_all();
    s.cast(CAST)
        .pass_all()
        .respond(Response::Pick(vec![0]))
        .target_object(cub)
        .pass_all();
    let body = chars(&s.st, cub);
    assert_eq!(body.power, Some(4));
    assert!(body.has(Keyword::Menace));
    assert!(!body.has(Keyword::Haste));
    s.activate(NAME).pass_all();
    assert!(chars(&s.st, cub).has(Keyword::Haste));
}
#[test]
fn reject_other_rollers_additional_filters_and_mismatched_increments() {
    for bad in [
        GUIDE.replace("ValidPlayer$ You", "ValidPlayer$ Opponent"),
        GUIDE.replace("ValidPlayer$ You", "ValidPlayer$ You | ValidSides$ 6"),
        GUIDE.replace("ActiveZones$ Battlefield", "ActiveZones$ Exile"),
        GUIDE.replace("VarName$ Ignore", "VarName$ IgnoreChosen"),
        GUIDE.replace("Ignore/Plus.1", "Ignore/Plus.2"),
        GUIDE.replace("Number/Plus.1", "Number/Plus.2"),
        GUIDE.replace(" | SubAbility$ Less", ""),
        GUIDE.replace("Ignore/Plus.1", "Ignore/Plus.1 | Optional$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2398. CR 706.3, 706.5–6. One batch, a separate row for
// each retained die, then a bonus if their results agree.
const DANCER:&str="Name:Test Bright Dancer
ManaCost:2
Types:Creature Human
PT:2/3
T:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Roll | TriggerDescription$ Text.
SVar:Roll:DB$ RollDice | Amount$ 2 | SubsForEach$ True | ResultSubAbilities$ 1:Grow,2:Evade,3:Lift,4-6:Guard | NoteDoubles$ True | SubAbility$ Pair
SVar:Grow:DB$ Pump | NumAtt$ +1 | NumDef$ +1 | SpellDescription$ Text.
SVar:Evade:DB$ Pump | KW$ Menace | SpellDescription$ Text.
SVar:Lift:DB$ Pump | KW$ Flying | SpellDescription$ Text.
SVar:Guard:DB$ Pump | KW$ Vigilance | SpellDescription$ Text.
SVar:Pair:DB$ Pump | KW$ Double Strike | ConditionCheckSVar$ Doubles
Oracle:Text.";
fn dancer(card: &str, replace: bool, seed: u64) -> (Script, engine_core::ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[card, GUIDE], &[]),
        seed,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    let id = sc.card(A, Battlefield, "Test Bright Dancer");
    if replace {
        sc.card(A, Battlefield, NAME);
    }
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    (s, id)
}

#[test]
fn each_retained_result_uses_its_own_row_and_doubles_compare_results_not_rows() {
    let mut seen = [false; 6];
    let mut different_same_row = false;
    for seed in 0..64 {
        let (mut s, id) = dancer(DANCER, true, seed);
        if s.kind() == ChoiceKind::IgnoreLowest {
            s.respond(Response::Pick(vec![0]));
        }
        assert_eq!(ignored(&s.events).len(), 1);
        let faces = retained(&s.events);
        assert_eq!(faces.len(), 2);
        for &face in &faces {
            seen[face as usize - 1] = true;
        }
        let c = chars(&s.st, id);
        let ones = faces.iter().filter(|&&n| n == 1).count() as i32;
        assert_eq!((c.power, c.toughness), (Some(2 + ones), Some(3 + ones)));
        assert_eq!(c.has(Keyword::Menace), faces.contains(&2));
        assert_eq!(c.has(Keyword::Flying), faces.contains(&3));
        assert_eq!(c.has(Keyword::Vigilance), faces.iter().any(|&n| n >= 4));
        assert_eq!(c.has(Keyword::DoubleStrike), faces[0] == faces[1]);
        different_same_row |= faces[0] != faces[1] && faces.iter().all(|&n| n >= 4);
        if seen.iter().all(|&b| b) && different_same_row {
            break;
        }
    }
    assert!(seen.iter().all(|&b| b) && different_same_row);
}
#[test]
fn two_ones_apply_twice_then_grant_double_strike_once_and_expire() {
    let (mut s, id) = dancer(
        &DANCER.replace("Amount$ 2", "Amount$ 2 | Sides$ 1"),
        true,
        2398,
    );
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("each result") && text.contains("rolled doubles"),
        "{text}"
    );
    assert_eq!(s.kind(), ChoiceKind::IgnoreLowest);
    let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
    for t in [&mut s, &mut g] {
        t.respond(Response::Pick(vec![2]));
        let c = chars(&t.st, id);
        assert_eq!((c.power, c.toughness), (Some(4), Some(5)));
        assert!(c.has(Keyword::DoubleStrike));
        for _ in 0..50 {
            if t.st.turn.active == B {
                break;
            }
            if t.kind() == ChoiceKind::DeclareAttackers {
                t.respond(Response::Pick(vec![]));
            } else {
                t.pass();
            }
        }
        let c = chars(&t.st, id);
        assert_eq!((c.power, c.toughness), (Some(2), Some(3)));
        assert!(!c.has(Keyword::DoubleStrike));
    }
    assert_eq!(s.st.state_hash(), g.st.state_hash());
}
#[test]
fn modified_matching_results_outside_the_table_still_grant_the_bonus() {
    for modifier in [1, 7] {
        let (s, id) = dancer(
            &DANCER.replace(
                "Amount$ 2",
                &format!("Amount$ 2 | Sides$ 1 | Modifier$ {modifier}"),
            ),
            false,
            2398,
        );
        assert_eq!(retained(&s.events), [1, 1]);
        let c = chars(&s.st, id);
        assert!(c.has(Keyword::DoubleStrike));
        assert_eq!(c.power, Some(2));
        assert_eq!(c.has(Keyword::Menace), modifier == 1);
        assert!(!c.has(Keyword::Vigilance));
    }
}
#[test]
fn incompatible_doubles_tables_remain_blocked() {
    for bad in [
        DANCER.replace("Amount$ 2", "Amount$ 3"),
        DANCER.replace("NoteDoubles$ True", "NoteDoubles$ False"),
        DANCER.replace("SubsForEach$ True | ", ""),
        DANCER.replace("SVar$ Doubles", "SVar$ Triples"),
        DANCER.replace("Oracle:", "SVar:Doubles:Number$1\nOracle:"),
        DANCER.replace("KW$ Flying", "KW$ Flying | Defined$ Targeted"),
        DANCER.replace("Pump | KW$ Flying", "GainLife | LifeAmount$ 2"),
        DANCER.replace(
            "ConditionCheckSVar$ Doubles",
            "ConditionCheckSVar$ Doubles | NumDef$ +1",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
