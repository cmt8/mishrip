//! D-1680. See docs/rules-notes/d1680-damage-effect-zone.md.
use card_model::{CounterKind as K, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Flint Mentor";
const MENTOR:&str="Name:Test Flint Mentor\nManaCost:0\nTypes:Legendary Planeswalker Chandra\nLoyalty:0
K:etbCounter:LOYALTY:N:no Condition:Text.
SVar:N:Count$TotalCommanderCastFromCommandZone
A:AB$ Effect | Cost$ AddCounter<0/LOYALTY> | Planeswalker$ True | ValidTgts$ Creature | RememberObjects$ Targeted | ReplacementEffects$ Boost | Duration$ UntilYourNextTurn | SpellDescription$ Text.
SVar:Boost:Event$ DamageDone | ValidTarget$ Player.Opponent | ValidSource$ Creature.IsRemembered | IsCombat$ True | ReplaceWith$ Replace | Description$ Text.
SVar:Replace:DB$ ReplaceEffect | VarName$ DamageAmount | VarValue$ NewAmount
SVar:NewAmount:ReplaceCount$DamageAmount/Thrice
Text:CARDNAME can be your commander.
K:Partner
Oracle:Partner";
const PARTNER: &str = "Name:Test Flint Friend\nManaCost:0\nTypes:Legendary Creature Fox\nPT:2/3\nK:Partner\nOracle:Partner";
const FOX: &str = "Name:Test Ash Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/2\nK:Double Strike\nA:AB$ DealDamage | Cost$ 1 | ValidTgts$ Opponent | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Double strike";
const GROW: &str = "Name:Test Red Coal\nManaCost:1\nTypes:Enchantment\n\
 R:Event$ DamageDone | ActiveZones$ Battlefield | ValidTarget$ Player.Opponent | IsCombat$ True | ReplaceWith$ More | Description$ Text.\nSVar:More:DB$ ReplaceEffect | VarName$ DamageAmount | VarValue$ N\nSVar:N:ReplaceCount$DamageAmount/Plus.1\nOracle:Text.";
const RETURN: &str = "Name:Test Backwash\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Permanent | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";

const COAL:&str="Name:Test Kindling\nManaCost:1\nTypes:Artifact
A:AB$ Effect | Cost$ Sac<1/CARDNAME> | ReplacementEffects$ Raise | SpellDescription$ Text.
SVar:Raise:Event$ DamageDone | ValidSource$ Card.YouCtrl,Emblem.YouCtrl | ValidTarget$ Permanent,Player | ReplaceWith$ More | Description$ Text.
SVar:More:DB$ ReplaceEffect | VarName$ DamageAmount | VarValue$ N
SVar:N:ReplaceCount$DamageAmount/Twice
Oracle:Text.";
const SPARKS: &str = "Name:Test Sparks\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | NumDmg$ 2 | ValidTgts$ Any | SpellDescription$ Text.\nOracle:Text.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[MENTOR, PARTNER, FOX, GROW, RETURN, COAL, SPARKS], &[]),
        1680,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc
}
fn until(s: &mut Script, player: PlayerId, step: Step) {
    for _ in 0..80 {
        if s.st.turn.active == player && s.st.turn.step == step && s.kind() == ChoiceKind::Priority
        {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass_all(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            kind => panic!("unexpected {kind:?}"),
        };
    }
    panic!("expected {player:?} {step:?}");
}
fn attack(s: &mut Script, id: ObjectId) {
    until(s, A, Step::BeginningOfCombat);
    s.pass_all();
    while s.kind() == ChoiceKind::DeclareAttackers {
        let ix = s.options().iter().position(|o| {
            *o == OptionDesc::Attack {
                attacker: id,
                defender: B,
            }
        });
        s.respond(Response::Pick(ix.into_iter().collect()));
    }
}
#[test]
fn cr_306_5b_count_both_commanders_including_this_cast() {
    let mut sc = setup();
    sc.commander(A, Command, NAME);
    sc.commander(A, Command, "Test Flint Friend");
    let mut s = Script::new(sc.build());
    s.cast("Test Flint Friend").pass_all().cast(NAME).pass_all();
    if s.kind() == ChoiceKind::ChooseReplacement {
        s.respond(Response::Pick(vec![0]));
    }
    let mentor = s.find(A, Battlefield, NAME).unwrap();
    assert_eq!(s.st.object(mentor).counters_of(K::LOYALTY), 2);
    let text = rules_text(s.st.card_def(mentor)).join(" ");
    assert!(
        text.contains("Until your next turn")
            && text.contains("target creature")
            && text.contains("triple that damage"),
        "{text}"
    );
}
#[test]
fn cr_611_2a_614_5_multiply_both_damage_steps_only_for_one_source_until_the_turn_begins() {
    let mut sc = setup();
    let mentor = sc.card(A, Battlefield, NAME);
    sc.counters(mentor, K::LOYALTY, 1);
    let fox = sc.card(A, Battlefield, "Test Ash Fox");
    sc.card(A, Battlefield, "Forest");
    sc.card(A, Hand, "Test Backwash");
    let mut s = Script::new(sc.build());
    s.activate(NAME).target_object(fox).pass_all();
    s.activate("Test Ash Fox").target_player(B).pay().pass_all();
    assert_eq!(s.st.player(B).life, 39);
    s.cast("Test Backwash")
        .target_object(mentor)
        .pay()
        .pass_all();
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    attack(&mut s, fox);
    until(&mut s, A, Step::EndOfCombat);
    assert_eq!(s.st.player(B).life, 27);
    until(&mut s, A, Step::PrecombatMain);
    attack(&mut s, fox);
    until(&mut s, A, Step::EndOfCombat);
    assert_eq!(s.st.player(B).life, 23);
}
#[test]
fn cr_614_5_a_different_creature_deals_ordinary_damage() {
    let mut sc = setup();
    let mentor = sc.card(A, Battlefield, NAME);
    sc.counters(mentor, K::LOYALTY, 1);
    let one = sc.card(A, Battlefield, "Test Ash Fox");
    let two = sc.card(A, Battlefield, "Test Ash Fox");
    let mut s = Script::new(sc.build());
    s.activate(NAME).target_object(one).pass_all();
    attack(&mut s, two);
    until(&mut s, A, Step::EndOfCombat);
    assert_eq!(s.st.player(B).life, 36);
}
#[test]
fn cr_616_1_the_affected_player_orders_the_addition_and_multiplier() {
    let mut sc = setup();
    let mentor = sc.card(A, Battlefield, NAME);
    sc.counters(mentor, K::LOYALTY, 1);
    let add = sc.card(A, Battlefield, "Test Red Coal");
    let attacker = sc.card(A, Battlefield, "Test Flint Friend");
    let mut s = Script::new(sc.build());
    s.activate(NAME).target_object(attacker).pass_all();
    attack(&mut s, attacker);
    for _ in 0..12 {
        if s.kind() == ChoiceKind::ChooseReplacement {
            break;
        }
        s.pass_all();
    }
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseReplacement, B));
    for (add_first, life) in [(true, 31), (false, 33)] {
        let mut resumed = Script::new(load_json(&save_json(&s.st)).unwrap());
        resumed.pick("order", |_, o| {
            matches!(o,OptionDesc::Replacement{source,..} if *source==add) == add_first
        });
        assert_eq!(resumed.st.player(B).life, life);
    }
}
#[test]
fn cr_611_2a_a_group_multiplier_keeps_its_controller_after_a_sacrifice() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Test Kindling");
    sc.cards(A, Hand, &["Test Sparks", "Test Sparks"]);
    sc.card(B, Hand, "Test Sparks");
    let enemy = sc.card(B, Battlefield, "Test Flint Friend");
    let mut s = Script::new(sc.build());
    s.activate("Test Kindling").pass_all();
    s.cast("Test Sparks").target_object(enemy).pay().pass_all();
    assert!(s.find(B, Graveyard, "Test Flint Friend").is_some());
    s.cast("Test Sparks").target_player(B).pay().pass_all();
    assert_eq!(s.st.player(B).life, 36);
    s.pass()
        .cast("Test Sparks")
        .target_player(A)
        .pay()
        .pass_all();
    assert_eq!(s.st.player(A).life, 38);
}

#[test]
fn refuse_explicit_conflicting_zones_missing_memory_and_unsupported_changes() {
    for bad in [
        MENTOR.replace(
            "Event$ DamageDone",
            "Event$ DamageDone | ActiveZones$ Battlefield",
        ),
        MENTOR.replace("RememberObjects$ Targeted | ", ""),
        MENTOR.replace("ValidTgts$ Creature | RememberObjects$ Targeted | ", ""),
        MENTOR.replace("IsCombat$ True", "IsCombat$ False"),
        MENTOR.replace("VarName$ DamageAmount", "VarName$ LifeGained"),
        MENTOR.replace("/Thrice", "/Sometimes"),
        GROW.replace("ActiveZones$ Battlefield | ", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
