//! D-853. CR 120.9 and 614.5. Name the affected player.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const CHIME: &str = "Name:Test Herd Chime\nManaCost:2\nTypes:Artifact\n\
T:Mode$ DamageDoneOnce | CombatDamage$ True | ValidSource$ Creature.YouCtrl+withTrample | TriggerZones$ Battlefield | ValidTarget$ Player | Execute$ Reward | TriggerDescription$ Text.\n\
SVar:Reward:DB$ Token | TokenScript$ test_herd_bird | TokenPower$ N | TokenToughness$ N | TokenOwner$ You\nSVar:N:TriggerCount$DamageAmount\n\
Oracle:Whenever one or more creatures you control with trample deal combat damage to a player, create an X/X blue Bird creature token with flying, where X is the damage they dealt to that player.";
const BIRD: &str = "Name:Test Herd Bird\nManaCost:no cost\nTypes:Creature Bird\nColors:blue\nPT:*/*\nK:Flying\nOracle:Flying";
const DOUBLE: &str = "Name:Test Herd Fury\nManaCost:3 R\nTypes:Enchantment\n\
R:Event$ DamageDone | ActiveZones$ Battlefield | ValidSource$ Card,Emblem | ValidTarget$ Opponent | ReplaceWith$ Boost | Description$ Text.\n\
SVar:Boost:DB$ ReplaceEffect | VarName$ DamageAmount | VarValue$ X\nSVar:X:ReplaceCount$DamageAmount/Twice\nOracle:If a source would deal damage to an opponent, it deals double that damage to that player instead.";
const FOX: &str =
    "Name:Test Herd Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/4\nK:Trample\nOracle:Trample";
const CAT: &str =
    "Name:Test Herd Cat\nManaCost:1\nTypes:Creature Cat\nPT:3/4\nK:Trample\nOracle:Trample";
const BAT: &str = "Name:Test Herd Bat\nManaCost:1\nTypes:Creature Bat\nPT:1/4\nOracle:";
const BURN: &str = "Name:Test Herd Spark\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[CHIME, DOUBLE, FOX, CAT, BAT, BURN],
            &[("test_herd_bird", BIRD)],
        ),
        853,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc
}
#[test]
fn each_player_gets_a_separate_total_of_the_matching_sources_only() {
    for scale in [1, 2] {
        let mut sc = scene();
        let watcher = sc.card(A, Battlefield, "Test Herd Chime");
        if scale == 2 {
            sc.card(A, Battlefield, "Test Herd Fury");
        }
        let fox = sc.card(A, Battlefield, "Test Herd Fox");
        let cat = sc.card(A, Battlefield, "Test Herd Cat");
        let bat = sc.card(A, Battlefield, "Test Herd Bat");
        let other = sc.card(A, Battlefield, "Test Herd Fox");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(watcher)).join(" ");
        assert!(
            text.contains("one or more")
                && text.contains("where X is the amount of that damage dealt to that player"),
            "{text}"
        );
        s.pass_all();
        for (attacker, defender) in [(fox, B), (cat, B), (bat, B), (other, C)] {
            s.pick("attack", |_, o| {
                *o == OptionDesc::Attack { attacker, defender }
            });
        }
        for _ in 0..30 {
            match s.kind() {
                ChoiceKind::OrderTriggers => break,
                ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
                ChoiceKind::Priority => s.pass(),
                k => panic!("{k:?}"),
            };
        }
        assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
        assert_eq!(s.st.player(B).life, 40 - 6 * scale);
        assert_eq!(s.st.player(C).life, 40 - 2 * scale);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut saved] {
            g.respond(Response::Order(vec![1, 0])).pass_all().pass_all();
            assert!(g.st.stack.is_empty());
            let mut sizes = Vec::new();
            for &id in &g.st.zones.battlefield {
                if g.st.object(id).is_token {
                    let c = chars(&g.st, id);
                    assert!(c.has(Keyword::Flying));
                    assert_eq!(c.power, c.toughness);
                    sizes.push(c.power.unwrap());
                }
            }
            sizes.sort();
            assert_eq!(sizes, [2 * scale, 5 * scale]);
        }
        assert_eq!(&s.events[mark..], saved.events.as_slice());
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn damage_by_an_opponent_doubles_only_to_other_opponents_and_not_to_permanents() {
    let mut sc = scene();
    let doubler = sc.card(B, Battlefield, "Test Herd Fury");
    let cat = sc.card(C, Battlefield, "Test Herd Cat");
    sc.cards(A, Hand, &["Test Herd Spark"; 3]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(doubler)).join(" ");
    assert!(
        text.contains("to an opponent, it deals double that damage to that player instead"),
        "{text}"
    );
    s.cast("Test Herd Spark").target_player(B).pass_all();
    s.cast("Test Herd Spark").target_player(C).pass_all();
    s.cast("Test Herd Spark").target_object(cat).pass_all();
    assert_eq!(s.st.player(B).life, 38);
    assert_eq!(s.st.player(C).life, 36);
    assert_eq!(s.st.object(cat).damage_marked, 2);
}
#[test]
fn a_replacement_for_damage_to_you_cannot_satisfy_the_other_player_check() {
    let blocked = forge_test_blockers(&DOUBLE.replace("ValidTarget$ Opponent", "ValidTarget$ You"));
    assert!(
        blocked.iter().any(|b| b.contains("another player")),
        "{blocked:?}"
    );
}

const SEEK: &str = "Name:Test Grove Tracker\nManaCost:1\nTypes:Creature Elf\nPT:1/3\n\
S:Mode$ Continuous | AffectedDefined$ Self | AddPower$ N | Description$ Text.\n\
T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ Study | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Study:DB$ Surveil | Amount$ D\nSVar:D:TriggerCount$DamageAmount\n\
SVar:N:Count$Valid Elf.YouCtrl+Other/Plus.M\nSVar:M:Count$ValidGraveyard Elf.YouCtrl\n\
Oracle:When this deals combat damage to a player, surveil X based on the damage dealt to that player.";
#[test]
fn surveil_uses_only_the_damage_this_creature_dealt_after_replacements() {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SEEK, DOUBLE, BAT], &[]),
        1474,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
    }
    let name = "Test Grove Tracker";
    let source = sc.card(A, Battlefield, name);
    let resting = sc.card(A, Battlefield, name);
    sc.tapped(resting);
    sc.card(A, Graveyard, name);
    sc.card(B, Graveyard, name);
    sc.card(C, Battlefield, name);
    let other = sc.card(A, Battlefield, "Test Herd Bat");
    sc.card(A, Battlefield, "Test Herd Fury");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("surveil X, where X is the damage this creature dealt to that player"),
        "{text}"
    );
    assert_eq!(chars(&s.st, source).power, Some(3));
    s.pass_all();
    for attacker in [source, other] {
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        });
    }
    for _ in 0..38 {
        match s.kind() {
            ChoiceKind::SurveilGraveyard => break,
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            ChoiceKind::Priority => s.pass(),
            k => panic!("{k:?}"),
        };
    }
    assert_eq!(s.st.player(B).life, 32);
    assert_eq!(
        (s.who(), s.kind(), s.options().len()),
        (A, ChoiceKind::SurveilGraveyard, 6)
    );
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        g.respond(Response::Pick((1..6).collect()));
        assert_eq!(
            g.count(|e| matches!(
                e,
                engine_core::Event::Surveilled {
                    player: A,
                    count: 6,
                    graveyard: 5
                }
            )),
            1
        );
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}
#[test]
fn unrelated_amounts_cannot_claim_to_measure_damage_to_that_player() {
    for bad in [
        SEEK.replace("Amount$ D", "Amount$ 1"),
        SEEK.replace("ValidTarget$ Player", "ValidTarget$ You"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
