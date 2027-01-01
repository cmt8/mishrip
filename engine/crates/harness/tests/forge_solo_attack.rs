//! D-1389. See docs/rules-notes/d1389-solo-attack.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId,
    declaration::{Duty, Refusal},
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Lone Raven";
const SOLO: &str = "Name:Test Lone Raven\nManaCost:3\nTypes:Creature Bird\nPT:2/5\nK:Double Strike\nK:CARDNAME can only attack alone.\n\
T:Mode$ AttackerUnblocked | ValidCard$ Card.Self | ValidDefender$ Player | Execute$ Set | TriggerDescription$ Text.\n\
SVar:Set:DB$ SetLife | Defined$ TriggeredDefender | LifeAmount$ 8 | SubAbility$ Hush\n\
SVar:Hush:DB$ Effect | StaticAbilities$ Silence | Duration$ UntilHostLeavesPlayOrEndOfCombat\n\
SVar:Silence:Mode$ AssignNoCombatDamage | ValidCard$ Card.EffectSource | Description$ Text.\n\
Oracle:Double strike\\nThis creature can only attack alone.\\nWhenever this creature attacks a player and isn't blocked, that player's life total becomes 8. This creature assigns no combat damage this combat.";
const BEAR: &str = "Name:Test Pine Bear\nManaCost:2\nTypes:Creature Bear\nPT:3/6\nOracle:";
const MUST: &str = "Name:Test Angry Bear\nManaCost:3\nTypes:Creature Bear\nPT:3/5\n\
S:Mode$ MustAttack | ValidCreature$ Card.Self | Description$ Text.\nOracle:This creature attacks each combat if able.";
const BOUNCE: &str = "Name:Test Cold Wind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const WALKER: &str = "Name:Test Cold Keeper\nManaCost:3\nTypes:Legendary Planeswalker Ajani\nLoyalty:7\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SIEGE: &str = "Name:Test Cold Pass\nManaCost:2\nTypes:Battle Siege\nDefense:7\n\
AlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\nName:Test Cold Peak\nManaCost:no cost\nColors:blue\nTypes:Creature Bird\nPT:2/2\nOracle:";
const RUSH: &str = "Name:Test Cold Call\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ test_raven | TokenAttacking$ True | SpellDescription$ Text.\nOracle:Text.";

const AURA: &str = "Name:Test Focus\nManaCost:2\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature | AddPower$ 1 | AddHiddenKeyword$ CARDNAME can only attack alone. | Description$ Text.\nOracle:Enchant creature\\nEnchanted creature gets +1/+0 and can only attack alone.";

fn scene() -> Scenario {
    let token = SOLO
        .replace("Test Lone Raven", "Test Snow Raven")
        .replace("ManaCost:3", "ManaCost:no cost");
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[SOLO, BEAR, MUST, BOUNCE, WALKER, SIEGE, RUSH, AURA],
            &[("test_raven", &token)],
        ),
        1389,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc
}
fn attack(s: &mut Script, attacker: ObjectId, defender: PlayerId) {
    s.pick("attack player", |_, o| {
        *o == OptionDesc::Attack { attacker, defender }
    });
}
#[test]
fn both_orders_enforce_the_restriction_across_opponents_without_forcing_an_attack() {
    for first in [NAME, "Test Pine Bear"] {
        let mut sc = scene();
        let other = if first == NAME {
            "Test Pine Bear"
        } else {
            NAME
        };
        let ids = sc.cards(A, Battlefield, &[first, other]);
        let mut s = Script::new(sc.build());
        s.pass_all();
        let plan = player_view(&s.st, A).declaration_rules.unwrap().rules;
        assert!(!plan.plain());
        let at = usize::from(first != NAME);
        assert_eq!(
            plan.creatures[at].duties,
            [Duty::CanOnlyAttackAlone { source: ids[at] }]
        );
        assert_eq!(
            plan.judge(&[Some(0), Some(1)]),
            Err(Refusal::NotAlone { creature: ids[at] })
        );
        assert!(plan.judge(&[None, None]).is_ok());
        assert!(plan.judge(&[None, Some(1)]).is_ok());
        let legal = plan.legal(&[Some(Some(0))], 1);
        assert!(legal.none && !legal.choices.contains(&true));
        attack(&mut s, ids[0], B);
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.combat.as_ref().unwrap().attackers.len(), 1);
    }
}
#[test]
fn an_opponents_aura_only_restricts_its_host() {
    let mut sc = scene();
    let bears = sc.cards(A, Battlefield, &["Test Pine Bear"; 3]);
    let aura = sc.card(B, Battlefield, "Test Focus");
    sc.attach(aura, bears[1]);
    let mut s = Script::new(sc.build());
    s.pass_all();
    let plan = player_view(&s.st, A).declaration_rules.unwrap().rules;
    assert_eq!(
        plan.judge(&[Some(0), Some(1), None]),
        Err(Refusal::NotAlone { creature: bears[1] })
    );
    assert!(plan.judge(&[None, Some(1), None]).is_ok());
    attack(&mut s, bears[0], B);
    attack(&mut s, bears[2], C);
    assert_eq!(s.st.combat.unwrap().attackers.len(), 2);
}
#[test]
fn another_creature_required_to_attack_can_rule_out_the_solo_attacker() {
    let mut sc = scene();
    sc.card(A, Battlefield, NAME);
    let bear = sc.card(A, Battlefield, "Test Angry Bear");
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert!(
        s.options()
            .iter()
            .all(|o| matches!(o,OptionDesc::Attack{attacker,..} if *attacker==bear))
    );
    attack(&mut s, bear, C);
    assert_eq!(s.st.combat.unwrap().attackers.len(), 1);
}
#[test]
fn set_only_the_attacked_players_life_and_suppress_both_combat_damage_steps() {
    for gone in [true, false] {
        let mut sc = scene();
        let id = sc.card(A, Battlefield, NAME);
        sc.card(A, Hand, "Test Cold Wind");
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            words.contains("can only attack alone")
                && words.contains("attacks a player and isn't blocked")
                && words.contains("no combat damage this combat"),
            "{words}"
        );
        s.pass_all();
        attack(&mut s, id, C);
        s.pass_all();
        assert_eq!(s.st.stack.len(), 1);
        if gone {
            s.cast("Test Cold Wind").target_object(id).pay().pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.player(C).life, 8);
        assert_eq!(s.st.player(B).life, 40);
        if !gone {
            let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut saved] {
                let damage = |g: &Script| {
                    player_view(&g.st, A)
                        .battlefield
                        .iter()
                        .find(|o| o.id == id)
                        .unwrap()
                        .combat_damage_override
                };
                assert_eq!(damage(g), Some(0));
                g.pass_all().pass_all().pass_all().pass_all();
                assert_eq!(g.st.turn.step, Step::PostcombatMain);
                assert_eq!(damage(g), None);
                assert_eq!(g.st.player(C).life, 8);
                assert_eq!(
                    g.count(|e| matches!(e,Event::DamageDealt{source,..} if *source==id)),
                    0
                );
            }
            assert_eq!(s.st.state_hash(), saved.st.state_hash());
        }
    }
}
#[test]
fn a_blocked_creature_and_an_unblocked_attack_on_a_permanent_assign_normally() {
    for case in ["blocked", "walker", "battle"] {
        let mut sc = scene();
        let attacker = sc.card(A, Battlefield, NAME);
        let target = sc.card(
            B,
            Battlefield,
            match case {
                "blocked" => "Test Pine Bear",
                "walker" => "Test Cold Keeper",
                _ => "Test Cold Pass",
            },
        );
        let counter = if case == "walker" {
            CounterKind::LOYALTY
        } else {
            CounterKind::DEFENSE
        };
        if case != "blocked" {
            sc.counters(target, counter, 7);
        }
        let mut s = Script::new(sc.build());
        if case == "battle" {
            s.pick("protector", |_, o| *o == OptionDesc::Player { player: C });
        }
        s.pass_all();
        match case {
            "walker" => {
                s.pick("walker", |_, o| {
                    *o == OptionDesc::AttackPlaneswalker {
                        attacker,
                        planeswalker: target,
                    }
                });
            }
            "battle" => {
                s.pick("battle", |_, o| {
                    *o == OptionDesc::AttackBattle {
                        attacker,
                        battle: target,
                    }
                });
            }
            _ => attack(&mut s, attacker, B),
        }
        s.pass_all();
        if case == "blocked" {
            s.pick(
                "block",
                |_, o| matches!(o,OptionDesc::Block{blocker,..} if *blocker==target),
            );
        }
        assert!(s.st.stack.is_empty());
        s.pass_all().pass_all();
        assert_eq!(s.st.player(B).life, 40);
        assert_eq!(s.st.player(C).life, 40);
        if case == "blocked" {
            assert_eq!(s.st.object(target).damage_marked, 4);
        } else {
            assert_eq!(s.st.object(target).counters_of(counter), 3);
        }
    }
}
#[test]
fn an_entering_attacker_joins_the_attack_and_goes_unblocked() {
    let mut sc = scene();
    let bear = sc.card(A, Battlefield, "Test Pine Bear");
    sc.card(A, Hand, "Test Cold Call");
    let mut s = Script::new(sc.build());
    s.pass_all();
    attack(&mut s, bear, B);
    s.cast("Test Cold Call").pay().pass_all();
    s.pick("join", |_, o| {
        matches!(o, OptionDesc::Attack { defender: B, .. })
    });
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().pass_all().pass_all();
    assert_eq!(s.st.player(B).life, 5);
}
#[test]
fn do_not_treat_an_unrestricted_defender_as_the_attacked_player() {
    for bad in [
        SOLO.replace("ValidDefender$ Player | ", ""),
        SOLO.replace("ValidDefender$ Player", "ValidDefender$ Planeswalker"),
        SOLO.replace("Card.EffectSource", "Card"),
        SOLO.replace("AssignNoCombatDamage", "CantBlock"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
