//! D-275. CR 508.1, 508.4, 608.2i. See docs/rules-notes/d275-attack-history.md.
use card_model::CounterKind;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SHIELD: &str = "Name:Test Rampart\nManaCost:2\nTypes:Legendary Planeswalker Ajani\nLoyalty:6\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const EXTRA: &str = "Name:Test Encore Turn\nManaCost:0\nTypes:Instant\nA:SP$ AddTurn | NumTurns$ 1 | SpellDescription$ Text.\nOracle:Text.";
const REPEAT: &str =
    "S:Mode$ CantAttack | ValidCard$ Card.Self | Target$ Player.attackedBySourceThisTurn";
const FIRST: &str = "K:Vigilance\nT:Mode$ Attacks | ValidCard$ Card.Self | FirstAttack$ True | TriggerZones$ Battlefield | Execute$ More | TriggerDescription$ Text.\nSVar:More:DB$ AddPhase | ExtraPhase$ Combat | AfterPhase$ EndCombat";
const LAST: &str = "S:Mode$ CantAttack | ValidCard$ Card.Self+attackedLastTurn";
const SLEEP: &str = "R:Event$ Untap | ActiveZones$ Battlefield | ValidCard$ Card.Self+attackedLastTurn | ValidStepTurnToController$ You | Layer$ CantHappen";
const SCOUT: &str = "Test Cliff Scout";

fn creature(body: &str) -> String {
    format!("Name:{SCOUT}\nManaCost:0\nTypes:Creature Scout\nPT:2/4\n{body}\nOracle:Text.")
}
fn setup(body: &str, extra: &[&str]) -> Scenario {
    let card = creature(body);
    let mut list = vec![&card[..], SHIELD, EXTRA];
    list.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&list, &[]),
        275,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc
}
fn attack(a: ObjectId, p: PlayerId) -> OptionDesc {
    OptionDesc::Attack {
        attacker: a,
        defender: p,
    }
}
fn begin(s: &mut Script, p: PlayerId, step: Step) {
    for _ in 0..180 {
        if s.st.turn.step == step && s.st.turn.active == p && s.kind() == ChoiceKind::Priority {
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
    panic!("missed {step:?}");
}
fn choose(s: &mut Script, option: OptionDesc) {
    s.pass_all().pick("attack", |_, o| *o == option);
}
fn replay(s: &Script) -> Script {
    let again = Script::new(load_json(&save_json(&s.st)).unwrap());
    assert_eq!(again.st.state_hash(), s.st.state_hash());
    again
}

#[test]
fn only_direct_attacks_on_a_player_count_for_that_player() {
    for direct in [true, false] {
        let mut sc = setup(&format!("{FIRST}\n{REPEAT}"), &[]);
        let id = sc.card(A, Zone::Battlefield, SCOUT);
        let pw = sc.card(B, Zone::Battlefield, "Test Rampart");
        sc.counters(pw, CounterKind::LOYALTY, 6);
        let walker = OptionDesc::AttackPlaneswalker {
            attacker: id,
            planeswalker: pw,
        };
        let mut s = Script::new(sc.build());
        choose(
            &mut s,
            if direct {
                attack(id, B)
            } else {
                walker.clone()
            },
        );
        assert_eq!(s.st.player(B).attacked_by_this_turn.contains(&id), direct);
        begin(&mut s, A, Step::BeginningOfCombat);
        s.pass_all();
        let mut s = replay(&s);
        assert_eq!(s.st.turn.turn_number, 1);
        assert_eq!(s.options().contains(&attack(id, B)), !direct);
        assert!(s.options().contains(&walker));
        assert!(s.options().contains(&attack(id, C)));
        assert_eq!(player_view(&s.st, A).declaration[0].options, s.options());
        s.pick("attack again", |_, o| *o == attack(id, C));
        assert!(s.st.player(C).attacked_by_this_turn.contains(&id));
        begin(&mut s, B, Step::Upkeep);
        assert!(s.st.player(B).attacked_by_this_turn.is_empty());
        assert!(s.st.player(C).attacked_by_this_turn.is_empty());
        assert_eq!(s.st.player(A).attackers_last_turn.len(), 1);
    }
}

#[test]
fn the_previous_turn_is_per_player_and_expires_after_a_turn_without_attacks() {
    let global = "Name:Test Calm\nManaCost:3\nTypes:Enchantment\nS:Mode$ CantAttack | ValidCard$ Creature.attackedLastTurn\nOracle:Creatures that attacked during their controller's last turn can't attack.";
    for extra in [false, true] {
        for common in [false, true] {
            let mut sc = setup(if common { "K:Vigilance" } else { LAST }, &[global]);
            let id = sc.card(A, Zone::Battlefield, SCOUT);
            if common {
                sc.card(B, Zone::Battlefield, "Test Calm");
            }
            sc.card(A, Zone::Hand, "Test Encore Turn");
            let mut s = Script::new(sc.build());
            if extra {
                s.cast("Test Encore Turn").pay().pass_all();
            }
            choose(&mut s, attack(id, B));
            begin(&mut s, A, Step::BeginningOfCombat);
            let mut s = replay(&s);
            assert_eq!(s.st.turn.turn_number, if extra { 2 } else { 4 });
            assert!(s.st.player(A).attackers_last_turn.contains(&id));
            assert!(!s.st.object(id).tapped);
            s.pass_all();
            assert_ne!(s.kind(), ChoiceKind::DeclareAttackers);
            begin(&mut s, A, Step::BeginningOfCombat);
            assert!(s.st.player(A).attackers_last_turn.is_empty());
            s.pass_all();
            assert!(s.options().contains(&attack(id, B)));
        }
    }
}

#[test]
fn a_previous_attack_prevents_exactly_one_untap_for_the_current_controller() {
    for scope in ["self", "aura", "all"] {
        let aura = format!(
            "Name:Test Web\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Creature\n{}\nOracle:Enchant creature.",
            SLEEP.replace("Card.Self", "Creature.AttachedBy")
        );
        let all = format!(
            "Name:Test Dew\nManaCost:1\nTypes:Artifact\n{}\nOracle:Text.",
            SLEEP.replace("Card.Self+", "Creature.")
        );
        let mut sc = setup(
            if scope == "self" { SLEEP } else { "K:Reach" },
            &[&aura, &all],
        );
        let id = sc.card(A, Zone::Battlefield, SCOUT);
        let other = sc.card(A, Zone::Battlefield, SCOUT);
        sc.tapped(other);
        if scope == "aura" {
            let web = sc.card(B, Zone::Battlefield, "Test Web");
            sc.attach(web, id);
        }
        if scope == "all" {
            sc.card(C, Zone::Battlefield, "Test Dew");
        }
        let mut s = Script::new(sc.build());
        choose(&mut s, attack(id, B));
        begin(&mut s, A, Step::Upkeep);
        assert!(s.st.object(id).tapped);
        assert!(!s.st.object(other).tapped);
        s.pass_all();
        begin(&mut s, A, Step::Upkeep);
        assert!(!s.st.object(id).tapped);
    }
}

#[test]
fn the_previous_controller_is_not_the_current_controller() {
    let steal = "Name:Test Wind\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Gain control of target creature.";
    let mut sc = setup(&format!("{SLEEP}\n{LAST}"), &[steal]);
    let id = sc.card(A, Zone::Battlefield, SCOUT);
    sc.card(B, Zone::Hand, "Test Wind");
    let mut s = Script::new(sc.build());
    choose(&mut s, attack(id, B));
    begin(&mut s, A, Step::PostcombatMain);
    s.pass()
        .cast("Test Wind")
        .target_object(id)
        .pay()
        .pass_all();
    begin(&mut s, B, Step::BeginningOfCombat);
    assert!(s.st.player(A).attackers_last_turn.contains(&id));
    assert!(!s.st.object(id).tapped);
    s.pass_all();
    assert!(s.options().contains(&attack(id, A)));
}

const FINISH: &str = "T:Mode$ DamageDone | ValidSource$ Creature.YouCtrl | ValidTarget$ Player | CombatDamage$ True | Execute$ Aid | TriggerZones$ Battlefield | TriggerDescription$ Text.\nSVar:Aid:DB$ GainLife | Defined$ You & TriggeredTarget | LifeAmount$ X\nSVar:X:TriggerCount$DamageAmount\nT:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | CheckSVar$ Z | SVarCompare$ GEY | Execute$ Close | TriggerDescription$ Text.\nSVar:Close:DB$ LosesGame | Defined$ Player.attackedBySourceThisTurn\nSVar:Z:Count$YourLifeTotal\nSVar:Y:Count$YourStartingLife/Plus.2";

#[test]
fn life_is_checked_again_but_the_declared_attack_remains_after_the_source_leaves() {
    for life in [false, true] {
        let drain = "Name:Test Fee\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:You lose 1 life.";
        let kill = "Name:Test Crumble\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.";
        let mut sc = setup(FINISH, &[drain, kill]);
        let id = sc.card(A, Zone::Battlefield, SCOUT);
        sc.cards(A, Zone::Hand, &["Test Fee", "Test Crumble"]);
        let mut s = Script::new(sc.build());
        choose(&mut s, attack(id, B));
        begin(&mut s, A, Step::End);
        assert_eq!(s.st.player(A).life, 42);
        assert_eq!(s.st.player(B).life, 40);
        assert_eq!(s.st.stack.len(), 1);
        s.cast("Test Crumble").target_object(id).pay().pass_all();
        if life {
            s.cast("Test Fee").pay().pass_all();
        }
        let mut s = replay(&s);
        assert!(s.find(A, Zone::Graveyard, SCOUT).is_some());
        s.pass_all();
        assert_eq!(s.st.in_game(B), life);
        assert!(s.st.in_game(C));
    }
}

#[test]
fn unknown_history_window_and_wrong_event_are_rejected() {
    for bad in [
        REPEAT.replace("ThisTurn", "LastTurn"),
        format!("{LAST} | Target$ Opponent"),
        SLEEP.replace("attackedLastTurn", "attackedLastCombat"),
        SLEEP.replace("Card.Self", "Creature.AttachedBy"),
        FINISH.replace("CombatDamage$ True", "CombatDamage$ False"),
    ] {
        assert!(!forge_test_blockers(&creature(&bad)).is_empty(), "{bad}");
    }
}

#[test]
fn one_loss_per_attacked_player_across_combats() {
    for second in [B, C] {
        let mut sc = setup(&format!("{FIRST}\n{FINISH}"), &[]);
        let id = sc.card(A, Zone::Battlefield, SCOUT);
        let mut s = Script::new(sc.build());
        choose(&mut s, attack(id, B));
        begin(&mut s, A, Step::BeginningOfCombat);
        choose(&mut s, attack(id, second));
        begin(&mut s, A, Step::End);
        assert_eq!(s.st.player(A).life, 44);
        s.pass_all();
        assert!(!s.st.in_game(B));
        assert_eq!(s.st.in_game(C), second == B);
        assert_eq!(
            s.count(|e| matches!(e, engine_core::Event::PlayerLost { player: B, .. })),
            1
        );
    }
}
