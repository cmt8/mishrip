//! D-755. See docs/rules-notes/d755-firebending.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, mana::ManaType::Red,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Cinder Scout";
const SCOUT: &str = "Name:Test Cinder Scout\nManaCost:2\nTypes:Creature Knight\nPT:2/3\nK:Firebending:2\nOracle:Firebending 2";
const GIFT: &str = "Name:Test Cinder Gift\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature.YouCtrl | KW$ Firebending:3 | SpellDescription$ Text.\nOracle:Target creature you control gains firebending 3 until end of turn.";
const LIFT: &str = "Name:Test Cinder Lift\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ +1 | SpellDescription$ Text.\nOracle:Target creature gets +1/+0 until end of turn.";
const BURN: &str = "Name:Test Cinder Burn\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.";
const GAIN: &str = "Name:Test Cinder Warmth\nManaCost:R\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:You gain 2 life.";
const RESERVE: &str = "Name:Test Cinder Reservoir\nManaCost:1\nTypes:Artifact\nT:Mode$ Attacks | ValidCard$ Creature.YouCtrl | TriggerZones$ Battlefield | Execute$ Glow | TriggerDescription$ Text.\nSVar:Glow:DB$ Mana | Produced$ R | PersistentMana$ True\nOracle:Text.";
fn setup(card: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[card, GIFT, LIFT, BURN, GAIN, RESERVE], &[]),
        755,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 9);
    }
    sc
}
fn attack(s: &mut Script, attacker: ObjectId) {
    s.pass_all().pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: B,
        }
    });
}
fn to(s: &mut Script, step: Step) {
    for _ in 0..40 {
        if s.st.turn.active == A && s.st.turn.step == step && s.kind() == ChoiceKind::Priority {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass_all(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(Vec::new()))
            }
            k => panic!("unexpected {k:?}"),
        };
    }
    panic!("missed {step:?}");
}
fn red(s: &Script) -> u32 {
    s.st.player(A).mana_pool.amounts[Red.index()]
}
#[test]
fn spend_red_in_a_later_step_and_empty_only_at_end_of_combat() {
    let mut sc = setup(SCOUT);
    let scout = sc.card(A, Battlefield, NAME);
    sc.card(A, Battlefield, "Mountain");
    sc.card(A, Hand, "Test Cinder Warmth");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(scout)).join(" ");
    assert!(
        text.contains("Firebending 2") && text.contains("end of combat"),
        "{text}"
    );
    attack(&mut s, scout);
    assert_eq!(red(&s), 0);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().tap("Mountain", Red);
    assert_eq!(red(&s), 3);
    to(&mut s, Step::CombatDamage);
    assert_eq!(red(&s), 2);
    let mark = s.events.len();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.cast("Test Cinder Warmth").pay().pass_all();
        assert_eq!(g.st.player(A).life, 42);
        to(g, Step::EndOfCombat);
        assert_eq!(red(g), 1);
        to(g, Step::PostcombatMain);
        assert_eq!(red(g), 0);
    }
    assert_eq!(&s.events[mark..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(player_view(&s.st, B), player_view(&saved.st, B));
}
#[test]
fn independent_grants_and_turn_long_mana_remain_separate() {
    let mut sc = setup(SCOUT);
    let scout = sc.card(A, Battlefield, NAME);
    sc.card(A, Battlefield, "Test Cinder Reservoir");
    sc.card(A, Hand, "Test Cinder Gift");
    let mut s = Script::new(sc.build());
    s.cast("Test Cinder Gift")
        .target_object(scout)
        .pay()
        .pass_all();
    attack(&mut s, scout);
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![0, 1, 2]));
    assert_eq!(s.st.stack.len(), 3);
    to(&mut s, Step::EndOfCombat);
    assert_eq!(red(&s), 6);
    to(&mut s, Step::PostcombatMain);
    assert_eq!(red(&s), 1);
    to(&mut s, Step::End);
    assert_eq!(red(&s), 1);
}
#[test]
fn variable_amount_uses_power_at_resolution_or_last_known_power() {
    let text = SCOUT
        .replace(
            "Firebending:2",
            "Firebending:X:, where X is this creature's power.\nSVar:X:Count$CardPower",
        )
        .replace(
            "Firebending 2",
            "Firebending X, where X is this creature's power.",
        );
    for destroy in [false, true] {
        let mut sc = setup(&text);
        let scout = sc.card(A, Battlefield, NAME);
        sc.cards(A, Hand, &["Test Cinder Lift", "Test Cinder Burn"]);
        let mut s = Script::new(sc.build());
        attack(&mut s, scout);
        s.cast("Test Cinder Lift")
            .target_object(scout)
            .pay()
            .pass_all();
        if destroy {
            s.cast("Test Cinder Burn")
                .target_object(scout)
                .pay()
                .pass_all();
        }
        s.pass_all();
        assert_eq!(red(&s), 3);
    }
}
#[test]
fn malformed_counts_and_unbound_grants_remain_blocked() {
    for bad in ["0", "foo", "2:unknown", "X"] {
        assert!(
            !forge_test_blockers(&SCOUT.replace("Firebending:2", &format!("Firebending:{bad}")))
                .is_empty()
        );
    }
    assert!(!forge_test_blockers(&GIFT.replace("Firebending:3", "Firebending:X")).is_empty());
}

// D-1380. Cast triggers inspect the attack at cast time only.
const ECHO: &str = "Name:Test Cinder Scout\nManaCost:2\nTypes:Creature Knight\nPT:2/3\nK:Firebending:1\n\
T:Mode$ SpellCast | ValidCard$ Card | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | IsPresent$ Card.Self+attacking | NoResolvingCheck$ True | Execute$ Echo | TriggerDescription$ Text.\n\
SVar:Echo:DB$ CopySpellAbility | Defined$ TriggeredSpellAbility | MayChooseTarget$ True\nOracle:Firebending 1\\nWhenever you cast a spell while this creature is attacking, copy it. You may choose new targets for the copy.";

#[test]
fn cr_601_2i_cast_only_by_you_during_the_actual_attack() {
    let mut sc = setup(ECHO);
    let source = sc.card(A, Battlefield, NAME);
    sc.card(A, Battlefield, "Mountain");
    sc.cards(A, Hand, &["Test Cinder Warmth"; 2]);
    sc.card(B, Hand, "Test Cinder Burn");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        words.contains("while this creature is attacking") && words.contains("copy that spell"),
        "{words}"
    );
    s.cast("Test Cinder Warmth").pay();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    attack(&mut s, source);
    s.pass_all();
    assert_eq!(red(&s), 1);
    s.cast("Test Cinder Warmth").pay();
    assert_eq!(s.st.stack.len(), 2);
    s.pass().cast("Test Cinder Burn").target_object(source);
    assert_eq!(s.st.stack.len(), 3, "opponent's spell was not copied");
    s.pass_all();
    assert!(!s.st.still_there(source));
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.pass_all();
    assert_eq!(s.st.stack.len(), 2, "the copy did not trigger another copy");
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 46);
}

#[test]
fn cr_511_3_retarget_in_end_of_combat_then_stop_copying() {
    let mut sc = setup(ECHO);
    let source = sc.card(A, Battlefield, NAME);
    let second = sc.card(B, Battlefield, NAME);
    sc.cards(A, Hand, &["Test Cinder Lift"; 2]);
    let mut s = Script::new(sc.build());
    attack(&mut s, source);
    to(&mut s, Step::EndOfCombat);
    s.cast("Test Cinder Lift").target_object(source).pass_all();
    assert!(matches!(s.kind(), ChoiceKind::NewTarget { .. }));
    s.target_object(second).pass_all().pass_all();
    for object in [source, second] {
        assert_eq!(engine_core::layers::chars(&s.st, object).power, Some(3));
    }
    to(&mut s, Step::PostcombatMain);
    s.cast("Test Cinder Lift").target_object(source);
    assert_eq!(s.st.stack.len(), 1);
}

#[test]
fn cr_707_10_a_flash_permanent_copy_becomes_a_token() {
    let flash = "Name:Test Quick Ember\nManaCost:0\nTypes:Creature Elemental\nPT:1/1\nK:Flash\nOracle:Flash";
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[ECHO, flash], &[]),
        1380,
    );
    sc.turn(A, Step::PrecombatMain);
    let source = sc.card(A, Battlefield, NAME);
    sc.card(A, Hand, "Test Quick Ember");
    let mut s = Script::new(sc.build());
    attack(&mut s, source);
    s.pass_all()
        .cast("Test Quick Ember")
        .pass_all()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.zones.battlefield.len(), 3);
    assert_eq!(
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.st.object(id).is_token)
            .count(),
        1
    );
}

#[test]
fn reject_unverified_guards_on_casting() {
    for bad in [
        ECHO.replace("NoResolvingCheck$ True", "NoResolvingCheck$ False"),
        ECHO.replace("Card.Self+attacking", "Card.Self+blocking"),
        ECHO.replace("SpellCast", "SpellCastOrCopy"),
        ECHO.replace(
            "ValidActivatingPlayer$ You",
            "ValidActivatingPlayer$ Opponent",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
// D-1260. CR 508.3, 605.1b. One event per player's attack.
const BELL: &str = "Name:Test Cinder Bell\nManaCost:3\nTypes:Artifact\n\
 T:Mode$ AttackersDeclared | AttackingPlayer$ Player | TriggerZones$ Battlefield | Execute$ Glow | TriggerDescription$ Text.\n\
 SVar:Glow:DB$ Mana | Produced$ R | Amount$ 3 | CombatMana$ True\nOracle:Text.";
const CAT: &str = "Name:Test Dawn Stalker\nManaCost:0\nTypes:Creature Cat\nPT:2/2\nOracle:Text.";
#[test]
fn a_players_attack_gives_the_source_controller_mana_once_for_this_combat() {
    for who in [A, B] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[BELL, CAT, GAIN], &[]),
            1260,
        );
        for p in [A, B] {
            sc.library(p, "Island", 8);
        }
        sc.turn(A, Step::PrecombatMain);
        let id = sc.card(who, Battlefield, "Test Cinder Bell");
        sc.cards(A, Battlefield, &["Test Dawn Stalker"; 2]);
        sc.card(A, Battlefield, "Mountain");
        sc.card(A, Hand, "Test Cinder Warmth");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("Whenever a player attacks")
                && text.contains("end of combat")
                && !text.contains("Firebending"),
            "{text}"
        );
        s.pass_all().pass_all();
        assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
        s.respond(Response::Pick(vec![0]))
            .respond(Response::Pick(vec![0]));
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(s.st.player(who).mana_pool.total(), 0);
        s.pass_all().tap("Mountain", Red);
        to(&mut s, Step::CombatDamage);
        assert_eq!(s.st.player(who).mana_pool.amounts[Red.index()], 3);
        if who == A {
            s.cast("Test Cinder Warmth").pay().pass_all();
        }
        to(&mut s, Step::EndOfCombat);
        assert_eq!(
            s.st.player(who).mana_pool.total(),
            if who == A { 2 } else { 3 }
        );
        to(&mut s, Step::PostcombatMain);
        assert_eq!(s.st.player(who).mana_pool.total(), 0);
    }
}
#[test]
fn reject_other_durations_recipients_or_events() {
    for invalid in [
        BELL.replace("CombatMana$ True", "CombatMana$ False"),
        BELL.replace(
            "CombatMana$ True",
            "CombatMana$ True | PersistentMana$ True",
        ),
        BELL.replace("CombatMana$ True", "CombatMana$ True | Defined$ Opponent"),
        BELL.replace(
            "AttackersDeclared | AttackingPlayer$ Player",
            "Phase | Phase$ Upkeep | ValidPlayer$ You",
        ),
        BELL.replace("Amount$ 3", "Amount$ 0"),
    ] {
        assert!(!forge_test_blockers(&invalid).is_empty(), "{invalid}");
    }
}
