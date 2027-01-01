//! D-2255. See docs/rules-notes/d2255-combat-meld.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    layers::{chars, combat_role},
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const FIRST: &str = "Test Moon Scout";
const SECOND: &str = "Test Moon Gull";
const BOTH: &str = "Test Moon Dragon";
const SCOUT: &str = "Name:Test Moon Scout\nManaCost:1\nTypes:Legendary Creature Scout\nPT:1/2\n\
T:Mode$ AttackersDeclared | AttackingPlayer$ You | Execute$ Lose | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Lose:DB$ LoseLife | Defined$ Player.Opponent | LifeAmount$ N | SubAbility$ Gain\n\
SVar:Gain:DB$ GainLife | LifeAmount$ N | SubAbility$ Join\n\
SVar:Join:DB$ Meld | ConditionPresent$ Card.Self+YouCtrl+YouOwn+attacking | ConditionCheckSVar$ Check | Name$ Test Moon Dragon | Tapped$ True | Attacking$ True | Primary$ Test Moon Scout | Secondary$ Test Moon Gull\n\
SVar:N:Count$Valid Creature.attacking+YouCtrl\nSVar:Check:Count$Valid Creature.YouCtrl+YouOwn+namedTest Moon Gull+attacking\n\
MeldPair:Test Moon Gull\nAlternateMode:Meld\nOracle:Text.\nALTERNATE\n\
Name:Test Moon Dragon\nManaCost:no cost\nTypes:Legendary Artifact Creature Dragon\nPT:8/8\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Actions | TriggerDescription$ Text.\n\
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Actions | TriggerZones$ Battlefield | Secondary$ True | TriggerDescription$ Text.\n\
SVar:Actions:DB$ Charm | Choices$ Draw,Heal,Grow,Hit | CharmNum$ 3\n\
SVar:Draw:DB$ Draw | Defined$ You | NumCards$ 1 | SpellDescription$ Text.\n\
SVar:Heal:DB$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\n\
SVar:Grow:DB$ PumpAll | ValidCards$ Card.Creature+YouCtrl | KW$ Menace & Trample | SpellDescription$ Text.\n\
SVar:Hit:DB$ DealDamage | NumDmg$ 3 | ValidTgts$ Any | SpellDescription$ Text.\nOracle:Choose three.";
const GULL: &str = "Name:Test Moon Gull\nManaCost:2\nTypes:Creature Bird\nPT:2/2\nK:Unearth:1\nMeldPair:Test Moon Scout\nAlternateMode:Meld\nOracle:Unearth {1}";
const RETURN: &str = "Name:Test Moon Lift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Moon Rule\nManaCost:2\nTypes:Enchantment\n\
R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Battlefield | ValidCard$ Creature.!token+!wasCast | ReplaceWith$ Away | Description$ Text.\n\
SVar:Away:DB$ ChangeZone | Origin$ All | Destination$ Exile | Defined$ ReplacedCard | Hidden$ True\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SCOUT, GULL, RETURN, STOP], &[]),
        2255,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc
}
fn attack(s: &mut Script, attacker: ObjectId, defender: PlayerId) {
    s.pick("attack", |_, o| {
        *o == OptionDesc::Attack { attacker, defender }
    });
}
fn declare(s: &mut Script, attackers: &[ObjectId]) {
    s.pass_all();
    let mut declared = 0;
    while s.kind() == ChoiceKind::DeclareAttackers {
        let Some(OptionDesc::Attack { attacker: id, .. }) = s.options().first().cloned() else {
            panic!("expected a player attack")
        };
        if attackers.contains(&id) {
            attack(s, id, if declared == 0 { B } else { C });
            declared += 1;
        } else {
            s.respond(Response::Pick(vec![]));
        }
    }
    assert_eq!(declared, attackers.len());
    assert_eq!(s.st.stack.len(), 1);
}
fn life(s: &Script, n: i32) {
    assert_eq!(s.st.player(A).life, 40 + n);
    for p in [B, C] {
        assert_eq!(s.st.player(p).life, 40 - n);
    }
}
#[test]
fn cr_508_4_one_choice_of_defender_one_entry_trigger_and_a_single_commander() {
    let mut sc = scene();
    let first = sc.commander(A, Battlefield, FIRST);
    let second = sc.card(A, Battlefield, SECOND);
    sc.card(A, Hand, "Test Moon Lift");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(first)).join(" ");
    assert!(
        text.contains("meld them into Test Moon Dragon") && text.contains("tapped and attacking"),
        "{text}"
    );
    declare(&mut s, &[first, second]);
    s.pass_all();
    life(&s, 2);
    let melded = s.find(A, Battlefield, BOTH).unwrap();
    assert_eq!(s.kind(), ChoiceKind::ChooseDefender { attacker: melded });
    assert!(s.st.object(melded).tapped && s.st.is_commander(melded));
    assert!(s.st.zones.exile.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::Melded { .. })), 1);
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        attack(g, melded, C);
        assert!(combat_role(&g.st, melded).0);
        assert_eq!(g.kind(), ChoiceKind::ChooseModes);
        g.respond(Response::Pick(vec![0, 1, 2]));
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert!(chars(&g.st, melded).has(Keyword::Menace));
        assert_eq!(g.st.player(A).life, 43);
        assert!(g.st.stack.is_empty());
        g.cast("Test Moon Lift")
            .target_object(melded)
            .pay()
            .pass_all();
        g.pick("commander", |_, o| *o == OptionDesc::Accept);
        assert!(g.find(A, Command, FIRST).is_some());
        assert!(g.find(A, Hand, SECOND).is_some());
        assert!(!combat_role(&g.st, melded).0);
        g.st.check_invariants().unwrap();
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}

#[test]
fn cr_608_2c_a_source_at_home_or_a_pair_separated_in_response_still_drains_once() {
    for (stay, remove) in [(true, None), (false, Some(0)), (false, Some(1))] {
        let mut sc = scene();
        let first = sc.card(A, Battlefield, FIRST);
        let second = sc.card(A, Battlefield, SECOND);
        sc.card(A, Hand, "Test Moon Lift");
        let mut s = Script::new(sc.build());
        let both = [first, second];
        declare(&mut s, if stay { &both[1..] } else { &both });
        if let Some(index) = remove {
            s.cast("Test Moon Lift")
                .target_object(both[index])
                .pay()
                .pass_all();
        }
        s.pass_all();
        life(&s, 1);
        assert!(s.find(A, Battlefield, BOTH).is_none() && s.st.zones.exile.is_empty());
    }
}

#[test]
fn cr_701_42_only_owned_attacking_partners_can_be_chosen_and_a_token_fails_after_exile() {
    let mut sc = scene();
    let first = sc.commander(A, Battlefield, FIRST);
    let one = sc.card(A, Battlefield, SECOND);
    let token = sc.card(A, Battlefield, SECOND);
    sc.st.objects.get_mut(&token).unwrap().is_token = true;
    let stolen = sc.card(B, Battlefield, SECOND);
    let home = sc.card(A, Battlefield, SECOND);
    let mut st = sc.build();
    let object = st.objects.get_mut(&stolen).unwrap();
    object.controller = A;
    object.last_controller = A;
    let mut s = Script::new(st);
    declare(&mut s, &[first, one, token, stolen]);
    s.pass_all();
    life(&s, 4);
    assert_eq!(
        s.options(),
        [
            OptionDesc::Card { card: one },
            OptionDesc::Card { card: token }
        ]
    );
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    copy.pick("physical partner", |_, o| {
        *o == OptionDesc::Card { card: one }
    });
    assert!(matches!(copy.kind(), ChoiceKind::ChooseDefender { .. }));
    assert!(copy.find(A, Battlefield, BOTH).is_some());
    s.pick("token", |_, o| *o == OptionDesc::Card { card: token });
    assert_eq!(s.kind(), ChoiceKind::CommanderToCommandZone);
    assert!(s.find(A, Exile, FIRST).is_some());
    s.pick("commander", |_, o| *o == OptionDesc::Accept);
    assert!(s.find(A, Command, FIRST).is_some());
    assert!(s.find(A, Battlefield, BOTH).is_none());
    for id in [home, one, stolen] {
        assert!(s.st.still_there(id));
    }
    s.st.check_invariants().unwrap();
}

#[test]
fn cr_614_6_replacing_the_join_leaves_both_cards_in_exile_and_no_attacker() {
    let mut sc = scene();
    let first = sc.card(A, Battlefield, FIRST);
    let second = sc.card(A, Battlefield, SECOND);
    sc.card(B, Battlefield, "Test Moon Rule");
    let mut s = Script::new(sc.build());
    declare(&mut s, &[first, second]);
    s.pass_all();
    life(&s, 2);
    assert!(s.find(A, Exile, FIRST).is_some() && s.find(A, Exile, SECOND).is_some());
    assert_eq!(
        s.count(|e| matches!(e, Event::Melded { .. } | Event::EnteredAttacking { .. })),
        0
    );
    assert!(s.st.stack.is_empty());
    s.st.check_invariants().unwrap();
}

#[test]
fn cr_702_84_unearthed_partner_can_be_exiled_and_the_old_delay_leaves_the_join_alone() {
    let mut sc = scene();
    sc.turn(A, Step::PrecombatMain);
    let first = sc.card(A, Battlefield, FIRST);
    sc.card(A, Graveyard, SECOND);
    sc.card(A, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    s.activate(SECOND).pay().pass_all().pass_all();
    let second = s.find(A, Battlefield, SECOND).unwrap();
    declare(&mut s, &[first, second]);
    s.pass_all();
    let id = s.find(A, Battlefield, BOTH).unwrap();
    attack(&mut s, id, B);
    s.respond(Response::Pick(vec![0, 1, 2])).pass_all();
    for _ in 0..30 {
        if s.st.turn.active == B {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass_all(),
            ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
            other => panic!("{other:?}"),
        };
    }
    assert_eq!(s.st.turn.active, B);
    assert!(s.st.still_there(id));
    s.st.check_invariants().unwrap();
}

#[test]
fn reject_missing_attacks_ownership_and_mismatched_material() {
    for (from, to) in [
        ("Self+YouCtrl+YouOwn+attacking", "Self+YouCtrl+YouOwn"),
        ("Creature.YouCtrl+YouOwn+named", "Creature.YouCtrl+named"),
        ("namedTest Moon Gull+attacking", "namedTest Moon Gull"),
        (
            "LifeAmount$ N | SubAbility$ Join",
            "LifeAmount$ 2 | SubAbility$ Join",
        ),
        ("Tapped$ True", "Tapped$ False"),
        ("Attacking$ True", "Attacking$ False"),
        ("Primary$ Test Moon Scout", "Primary$ Test Moon Gull"),
        ("MeldPair:Test Moon Gull", "MeldPair:Test Moon Gull Two"),
    ] {
        let bad = SCOUT.replace(from, to);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
