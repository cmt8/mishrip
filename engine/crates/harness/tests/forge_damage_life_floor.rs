//! D-809. See docs/rules-notes/d809-damage-life-floor.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const FLOOR: &str = "Name:Test Narrow Bridge\nManaCost:3\nTypes:Enchantment\n\
 R:Event$ LifeReduced | ActiveZones$ Battlefield | ValidPlayer$ You.lifeGE1 | Result$ LT1 | IsDamage$ True | ReplaceWith$ Limit | Description$ Text.\n\
 SVar:Limit:DB$ ReplaceEffect | VarName$ Amount | VarValue$ Smaller\n\
 SVar:Smaller:ReplaceCount$Amount/LimitMax.Margin\nSVar:Margin:Count$YourLifeTotal/Minus.1\nOracle:Text.";
const STRIKE: &str = "Name:Test Pebble Cloud\nManaCost:0\nTypes:Instant\n\
 A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 6 | SpellDescription$ Text.\nOracle:Text.";
const LOSS: &str = "Name:Test Night Toll\nManaCost:0\nTypes:Instant\n\
 A:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE_LOSS: &str = "Name:Test Doubled Toll\nManaCost:2\nTypes:Artifact\n\
 R:Event$ LifeReduced | ActiveZones$ Battlefield | ValidPlayer$ Opponent | PlayerTurn$ True | ReplaceWith$ Pay | Description$ Text.\n\
 SVar:Pay:DB$ ReplaceEffect | VarName$ Amount | VarValue$ ReplaceCount$Amount/Twice\nOracle:Text.";
const DOUBLE_GAIN: &str = "Name:Test Long Noon\nManaCost:1\nTypes:Artifact\n\
 R:Event$ GainLife | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ Twice | Description$ Text.\n\
 SVar:Twice:DB$ ReplaceEffect | VarName$ LifeGained | VarValue$ More\nSVar:More:ReplaceCount$LifeGained/Twice\nOracle:Text.";
const PREVENT: &str = "Name:Test Mist Field\nManaCost:4\nTypes:Enchantment\n\
 R:Event$ DamageDone | ActiveZones$ Battlefield | ValidSource$ Creature.Red | ValidTarget$ You | PreventionEffect$ True | ReplaceWith$ Warm | Description$ Text.\n\
 SVar:Warm:DB$ GainLife | Defined$ You | LifeAmount$ Amount\nSVar:Amount:ReplaceCount$DamageAmount\nOracle:Text.";
const RED: &str = "Name:Test Red Ant\nManaCost:R\nTypes:Creature Insect\nPT:4/5\nOracle:Text.";
const GREEN: &str = "Name:Test Green Ant\nManaCost:G\nTypes:Creature Insect\nPT:4/5\nOracle:Text.";
const GUARD: &str =
    "Name:Test Velvet Ant\nManaCost:W\nTypes:Creature Insect\nPT:2/5\nK:Lifelink\nOracle:Text.";
fn setup(effect: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[
                effect,
                STRIKE,
                LOSS,
                DOUBLE_LOSS,
                DOUBLE_GAIN,
                PREVENT,
                RED,
                GREEN,
                GUARD,
            ],
            &[],
        ),
        809,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(
        A,
        Hand,
        &["Test Pebble Cloud", "Test Pebble Cloud", "Test Night Toll"],
    );
    sc
}
fn strike(s: &mut Script, p: PlayerId) {
    s.cast("Test Pebble Cloud")
        .target_player(p)
        .pay()
        .pass_all();
}
#[test]
fn temporary_rule_survives_negative_life_without_raising_it() {
    let instant=FLOOR.replace("ManaCost:3\nTypes:Enchantment\nR:Event$ LifeReduced | ActiveZones$ Battlefield",
        "ManaCost:0\nTypes:Instant\nK:Split second\n\
 A:SP$ Effect | ReplacementEffects$ Safe,NoWin,Cap | SpellDescription$ Text.\n\
 SVar:Safe:Event$ GameLoss | ValidPlayer$ You | Layer$ CantHappen | Description$ Text.\n\
 SVar:NoWin:Event$ GameWin | ValidPlayer$ Opponent | Layer$ CantHappen | Secondary$ True | Description$ Text.\n\
 SVar:Cap:Event$ LifeReduced");
    let mut sc = setup(&instant);
    sc.life(A, 3);
    sc.card(A, Hand, "Test Narrow Bridge");
    let mut s = Script::new(sc.build());
    s.cast("Test Narrow Bridge").pay().pass_all();
    strike(&mut s, A);
    assert_eq!(s.st.player(A).life, 1);
    s.cast("Test Night Toll").target_player(A).pay().pass_all();
    assert_eq!(s.st.player(A).life, -1);
    strike(&mut s, A);
    assert!(s.st.in_game(A));
    assert_eq!(s.st.player(A).life, -7);
    assert_eq!(s.st.player(A).damage_received_this_turn, 12);
    assert_eq!(s.st.player(A).life_lost_this_turn, 10);
}
#[test]
fn protects_damage_only_and_requires_the_present_creature() {
    let card = FLOOR.replace(
        "IsDamage$ True",
        "IsDamage$ True | IsPresent$ Creature.YouCtrl",
    );
    let mut sc = setup(&card);
    let bridge = sc.card(B, Battlefield, "Test Narrow Bridge");
    let ant = sc.card(B, Battlefield, "Test Velvet Ant");
    sc.life(B, 1);
    sc.card(A, Hand, "Test Pebble Cloud");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(bridge)).join(" ");
    assert!(text.contains("If you control a creature, damage"), "{text}");
    strike(&mut s, B);
    assert_eq!(s.st.player(B).life, 1);
    assert_eq!(s.st.player(B).life_lost_this_turn, 0);
    assert_eq!(s.st.player(B).damage_received_this_turn, 6);
    s.cast("Test Pebble Cloud")
        .target_object(ant)
        .pay()
        .pass_all();
    strike(&mut s, B);
    assert_eq!(s.st.player(B).life, -5);
    assert!(!s.st.in_game(B));
}
#[test]
fn a_higher_limit_applies_from_that_life_total_and_above() {
    let card = FLOOR
        .replace("GE1", "GE4")
        .replace("LT1", "LT4")
        .replace("Minus.1", "Minus.4");
    for (life, result) in [(3, -3), (4, 4), (8, 4), (12, 6)] {
        let mut sc = setup(&card);
        sc.life(B, life);
        sc.card(B, Battlefield, "Test Narrow Bridge");
        let mut s = Script::new(sc.build());
        strike(&mut s, B);
        assert_eq!(s.st.player(B).life, result);
    }
}
#[test]
fn cr_616_1_recheck_loss_after_another_replacement_and_resume() {
    let mut sc = setup(FLOOR);
    sc.life(B, 4);
    sc.card(B, Battlefield, "Test Narrow Bridge");
    sc.card(A, Battlefield, "Test Doubled Toll");
    let mut s = Script::new(sc.build());
    strike(&mut s, B);
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::ChooseReplacement));
    assert_eq!(s.st.player(B).damage_received_this_turn, 0);
    let save = save_json(&s.st);
    let mut totals = Vec::new();
    for pick in [0, 1] {
        let mut replay = Script::new(load_json(&save).unwrap());
        replay.respond(Response::Pick(vec![pick]));
        assert_eq!(replay.st.player(B).damage_received_this_turn, 6);
        totals.push(replay.st.player(B).life);
    }
    totals.sort();
    assert_eq!(totals, [-2, 1]);
}
fn combat(life: i32, protect: &[&str]) -> Script {
    let mut sc = setup(FLOOR);
    sc.turn(A, Step::BeginningOfCombat);
    sc.life(B, life);
    sc.card(B, Battlefield, "Test Narrow Bridge");
    sc.cards(B, Battlefield, protect);
    sc.cards(A, Battlefield, &["Test Red Ant", "Test Green Ant"]);
    let mut s = Script::new(sc.build());
    for _ in 0..30 {
        if s.st.turn.step == Step::PostcombatMain {
            return s;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass_all(),
            ChoiceKind::DeclareAttackers => s.pick("attack", |_, o| {
                matches!(o, OptionDesc::Attack { defender: B, .. })
            }),
            ChoiceKind::DeclareBlockers if s.has(|_, o| matches!(o, OptionDesc::Block { .. })) => {
                s.pick("block", |_, o| matches!(o, OptionDesc::Block { .. }))
            }
            ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
            other => panic!("{other:?}"),
        };
    }
    panic!("combat did not finish");
}
#[test]
fn cr_120_4c_two_small_hits_share_the_same_limit() {
    let s = combat(6, &[]);
    assert_eq!(s.st.player(B).life, 1);
    assert_eq!(s.st.player(B).damage_received_this_turn, 8);
    assert_eq!(s.st.player(B).life_lost_this_turn, 5);
}
#[test]
fn cr_120_4c_prevention_and_its_gain_leave_no_need_to_limit_the_loss() {
    let s = combat(2, &["Test Mist Field"]);
    assert_eq!(s.st.player(B).damage_received_this_turn, 4);
    assert_eq!(s.st.player(B).life_lost_this_turn, 4);
    assert_eq!(s.st.player(B).life, 2);
    assert_eq!(
        s.count(|e| matches!(e, Event::DamagePrevented { amount: 4, .. })),
        1
    );
}
#[test]
fn cr_120_4c_simultaneous_lifelink_includes_replacements_to_that_gain() {
    for (doubled, lost, end) in [(false, 3, 1), (true, 4, 2)] {
        let mut protect = vec!["Test Velvet Ant"];
        if doubled {
            protect.push("Test Long Noon");
        }
        let s = combat(2, &protect);
        assert_eq!(s.st.player(B).damage_received_this_turn, 4);
        assert_eq!(s.st.player(B).life_lost_this_turn, lost);
        assert_eq!(s.st.player(B).life, end);
    }
}
#[test]
fn unsupported_thresholds_conditions_and_formulas_stay_blocked() {
    for bad in [
        FLOOR.replace("IsDamage$ True", "IsDamage$ False"),
        FLOOR.replace("GE1", "GE0"),
        FLOOR.replace("LT1", "LT2"),
        FLOOR.replace("Minus.1", "Minus.2"),
        FLOOR.replace("LimitMax", "LimitMin"),
        FLOOR.replace("VarName$ Amount", "VarName$ Result"),
        FLOOR.replace("ActiveZones$ Battlefield", "ActiveZones$ Command"),
        FLOOR.replace(
            "IsDamage$ True",
            "IsDamage$ True | IsPresent$ Artifact.YouCtrl",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
