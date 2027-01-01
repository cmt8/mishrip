//! D-1087. The group is fixed when the attackers are declared.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{
    forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script,
    text::option_line,
};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH: &str = "Name:Test March Banner\nManaCost:3\nTypes:Artifact\n\
T:Mode$ AttackersDeclaredOneTarget | AttackedTarget$ Opponent,Planeswalker.OppCtrl | Execute$ Charge | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Charge:DB$ Pump | Defined$ TriggeredAttackers | KW$ Menace\nOracle:Whenever one or more creatures attack one of your opponents or a planeswalker they control, those creatures gain menace until end of turn.";
const PARTY: &str = "Name:Test March Corps\nManaCost:3\nTypes:Enchantment\n\
T:Mode$ AttackersDeclared | Execute$ Advance | ValidAttackers$ Creature | ValidAttackersAmount$ GE2 | TriggerZones$ Battlefield | AttackingPlayer$ You | TriggerDescription$ Text.\n\
SVar:Advance:DB$ Pump | Defined$ TriggeredAttackers | NumAtt$ +4 | NumDef$ +4\nOracle:Whenever you attack with two or more creatures, those creatures get +4/+4 until end of turn.";
const SCOUT: &str = "Name:Test March Scout\nManaCost:1\nTypes:Creature Scout\nPT:1/1\nOracle:";
const BLINK: &str = "Name:Test March Reset\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Creature | RememberChanged$ True | SubAbility$ Return | SpellDescription$ Text.\n\
SVar:Return:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | Defined$ Remembered | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const RALLY: &str = "Name:Test March Aid\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ test_march_ally | TokenTapped$ True | TokenAttacking$ True | SpellDescription$ Text.\nOracle:Create a 1/1 Soldier creature token that's tapped and attacking.";
const ALLY: &str =
    "Name:Test March Ally\nManaCost:no cost\nTypes:Creature Soldier\nPT:1/1\nOracle:";
const WALKER: &str = "Name:Test March Guard\nManaCost:2\nTypes:Legendary Planeswalker Ajani\nLoyalty:5\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SIEGE: &str = "Name:Test March Siege\nManaCost:2\nTypes:Battle Siege\nDefense:5\nAlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\nName:Test March Reward\nManaCost:no cost\nColors:red\nTypes:Creature Fox\nPT:4/4\nOracle:Text.";
fn board() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[WATCH, PARTY, SCOUT, WALKER, SIEGE, BLINK, RALLY],
            &[("test_march_ally", ALLY)],
        ),
        1087,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for player in [A, B, C] {
        sc.library(player, "Plains", 7);
    }
    sc
}
fn strike(attacker: ObjectId, defender: PlayerId) -> OptionDesc {
    OptionDesc::Attack { attacker, defender }
}

#[test]
fn separate_the_player_from_their_walker_and_exclude_the_source_controller_and_battle() {
    let mut sc = board();
    let source = sc.card(C, Battlefield, "Test March Banner");
    let walker = sc.card(B, Battlefield, "Test March Guard");
    sc.counters(walker, CounterKind::LOYALTY, 5);
    let siege = sc.card(C, Battlefield, "Test March Siege");
    sc.counters(siege, CounterKind::DEFENSE, 5);
    let ids = sc.cards(A, Battlefield, &["Test March Scout"; 5]);
    let mut s = Script::new(sc.build());
    s.pick("protector", |_, o| *o == OptionDesc::Player { player: B });
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("those creatures gain menace until end of turn"),
        "{text}"
    );
    s.pass_all();
    for option in [
        strike(ids[0], B),
        strike(ids[1], B),
        OptionDesc::AttackPlaneswalker {
            attacker: ids[2],
            planeswalker: walker,
        },
        strike(ids[3], C),
        OptionDesc::AttackBattle {
            attacker: ids[4],
            battle: siege,
        },
    ] {
        s.pick("attacker", |_, o| *o == option);
    }
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    assert_eq!(s.who(), C);
    assert!(player_view(&s.st, A).decision.is_none());
    let shown = player_view(&s.st, C);
    let labels: Vec<_> = s.options().iter().map(|o| option_line(&shown, o)).collect();
    assert_eq!(labels.len(), 2);
    assert_ne!(labels[0], labels[1]);
    for id in &ids[..3] {
        assert!(
            labels
                .iter()
                .any(|label| label.contains(&format!("#{}", id.0)))
        );
    }
    s.respond(Response::Order(vec![1, 0]));
    assert_eq!(s.st.stack.len(), 2);
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    let v = player_view(&s.st, A);
    let mut groups: Vec<_> = v.stack.iter().map(|item| item.attackers.clone()).collect();
    groups.sort();
    assert_eq!(groups, [ids[..2].to_vec(), vec![ids[2]]]);
    let first = v.stack.last().unwrap().attackers.clone();
    s.pass_all();
    for &id in &ids {
        assert_eq!(chars(&s.st, id).has(Keyword::Menace), first.contains(&id));
    }
    s.pass_all();
    for (i, &id) in ids.iter().enumerate() {
        assert_eq!(chars(&s.st, id).has(Keyword::Menace), i < 3);
    }
}

#[test]
fn the_original_group_excludes_a_blinked_creature_and_one_that_enters_attacking() {
    let mut sc = board();
    sc.card(A, Battlefield, "Test March Corps");
    let ids = sc.cards(A, Battlefield, &["Test March Scout"; 3]);
    sc.cards(A, Hand, &["Test March Aid", "Test March Reset"]);
    let mut s = Script::new(sc.build());
    s.pass_all()
        .pick("first", |_, o| *o == strike(ids[0], B))
        .pick("second", |_, o| *o == strike(ids[1], C))
        .respond(Response::Pick(vec![]));
    assert_eq!(player_view(&s.st, C).stack[0].attackers, ids[..2]);
    s.cast("Test March Reset").target_object(ids[0]).pass_all();
    assert_eq!(player_view(&s.st, B).stack[0].attackers, [ids[1]]);
    s.cast("Test March Aid")
        .pass_all()
        .pick("ally attacks", |_, o| {
            matches!(o, OptionDesc::Attack { defender: C, .. })
        });
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(chars(&s.st, ids[1]).power, Some(5));
    for &id in &s.st.zones.battlefield {
        if id != ids[1] && chars(&s.st, id).power.is_some() {
            assert_eq!(chars(&s.st, id).power, Some(1));
        }
    }
}

#[test]
fn threshold_is_checked_when_the_creatures_attack() {
    let mut sc = board();
    sc.cards(A, Battlefield, &["Test March Corps", "Test March Scout"]);
    let mut s = Script::new(sc.build());
    s.pass_all().pick("attack", |_, o| {
        matches!(o, OptionDesc::Attack { defender: B, .. })
    });
    assert!(s.st.stack.is_empty());
}
#[test]
fn unsupported_group_shapes_are_rejected() {
    for bad in [
        WATCH.replace("Opponent,Planeswalker.OppCtrl", "Opponent,Battle"),
        WATCH.replace("KW$ Menace", "KW$ Menace | Duration$ Permanent"),
        WATCH.replace("KW$ Menace", "KW$ Menace | ValidTgts$ Creature"),
        PARTY.replace("GE2", "EQ2"),
        PARTY.replace(
            "ValidAttackers$ Creature",
            "ValidAttackers$ Creature.!UnknownFilter",
        ),
        PARTY.replace("TriggeredAttackers", "TriggeredDefenders"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn optional_goad_targets_cannot_replace_required_ones() {
    let optional = "Name:Test March Bell\nManaCost:2\nTypes:Artifact\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Provoke | TriggerDescription$ Text.\n\
SVar:Provoke:DB$ Goad | TargetMin$ 0 | TargetMax$ Each | ValidTgts$ Creature.OppCtrl | TargetsForEachPlayer$ True\n\
SVar:Each:PlayerCountOpponents$Amount\nOracle:When this artifact enters, for each opponent, goad up to one target creature that player controls.";
    assert!(forge_test_blockers(optional).is_empty());
    let mandatory = optional.replace("up to one target", "target");
    assert!(
        forge_test_blockers(&mandatory)
            .iter()
            .any(|b| b.contains("optional goad"))
    );
}

// D-1488. See docs/rules-notes/d1488-declared-group-power.md.
const METER: &str = "Name:Test March Measure\nManaCost:1\nTypes:Enchantment\n\
T:Mode$ AttackersDeclared | ValidAttackers$ Creature.YouCtrl | Execute$ Wake | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Wake:DB$ Untap | UntapUpTo$ True | UntapType$ Land | Amount$ X\n\
SVar:X:TriggerObjectsAttackers$GreatestCardPower\nOracle:Text.";
const BOOST: &str = "Name:Test March Lift\nManaCost:0\nTypes:Instant\n\
A:SP$ Pump | ValidTgts$ Creature | NumAtt$ +3 | SpellDescription$ Text.\nOracle:Text.";

fn measure_scene(watch: &str) -> (Script, Vec<ObjectId>) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[watch, SCOUT, BLINK, BOOST], &[]),
        1488,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Plains", 5);
    }
    sc.card(A, Battlefield, "Test March Measure");
    let ids = sc.cards(A, Battlefield, &["Test March Scout"; 3]);
    sc.counters(ids[1], CounterKind::PlusOne, 1);
    sc.counters(ids[2], CounterKind::PlusOne, 8);
    for _ in 0..8 {
        let land = sc.card(A, Battlefield, "Forest");
        sc.tapped(land);
    }
    sc.cards(A, Hand, &["Test March Lift", "Test March Reset"]);
    let mut s = Script::new(sc.build());
    s.pass_all()
        .pick("first", |_, o| *o == strike(ids[0], B))
        .pick("second", |_, o| *o == strike(ids[1], C))
        .respond(Response::Pick(vec![]));
    (s, ids.to_vec())
}

#[test]
fn measure_the_declared_group_at_resolution_with_last_known_power_after_a_blink() {
    for (total, expected) in [(false, 4), (true, 6)] {
        let watch = if total {
            METER.replace("GreatestCardPower", "CardPower")
        } else {
            METER.into()
        };
        let (mut s, ids) = measure_scene(&watch);
        assert_eq!(player_view(&s.st, B).stack[0].attackers, ids[..2]);
        s.cast("Test March Lift")
            .target_object(ids[0])
            .pay()
            .pass_all();
        assert_eq!(chars(&s.st, ids[0]).power, Some(4));
        s.cast("Test March Reset")
            .target_object(ids[0])
            .pay()
            .pass_all();
        assert_eq!(player_view(&s.st, B).stack[0].attackers, [ids[1]]);
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut copy] {
            g.pass_all();
            assert_eq!(g.kind(), ChoiceKind::Untap);
            assert_eq!(
                g.decision().prim,
                engine_core::Primitive::PickN {
                    min: 0,
                    max: expected
                }
            );
            g.respond(Response::Pick(vec![0, 1, 2]));
        }
        assert_eq!(s.st.state_hash(), copy.st.state_hash());
    }
}

#[test]
fn a_new_power_is_used_even_while_the_declared_attacker_stays_in_play() {
    let (mut s, ids) = measure_scene(METER);
    s.cast("Test March Lift")
        .target_object(ids[1])
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(
        s.decision().prim,
        engine_core::Primitive::PickN { min: 0, max: 5 }
    );
}

#[test]
fn power_needs_an_attacker_declaration_and_a_supported_aggregate() {
    for bad in [
        METER.replace(
            "AttackersDeclared | ValidAttackers$ Creature.YouCtrl",
            "Attacks | ValidCard$ Card.Self",
        ),
        METER.replace("GreatestCardPower", "GreatestCardToughness"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty());
    }
}

#[test]
fn count_power_only_from_the_requested_kind_among_declared_creatures() {
    let watch = METER
        .replace("Creature.YouCtrl", "Creature.Artifact+YouCtrl")
        .replace("ValidAttackers$", "AttackingPlayer$ You | ValidAttackers$");
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[
                &watch,
                SCOUT,
                "Name:Test Big Gear\nManaCost:3\nTypes:Artifact Creature Construct\nPT:3/4\nOracle:",
            ],
            &[],
        ),
        1488,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Plains", 5);
    }
    sc.card(A, Battlefield, "Test March Measure");
    let ids = sc.cards(
        A,
        Battlefield,
        &["Test March Scout", "Test Big Gear", "Test March Scout"],
    );
    let big = ids[1];
    sc.counters(ids[0], CounterKind::PlusOne, 7);
    for _ in 0..8 {
        let land = sc.card(A, Battlefield, "Forest");
        sc.tapped(land);
    }
    let mut s = Script::new(sc.build());
    s.pass_all()
        .pick("first", |_, o| *o == strike(ids[0], B))
        .pick("second", |_, o| *o == strike(big, C))
        .respond(Response::Pick(vec![]));
    assert_eq!(player_view(&s.st, B).stack[0].attackers, [big]);
    s.pass_all();
    assert_eq!(
        s.decision().prim,
        engine_core::Primitive::PickN { min: 0, max: 3 }
    );
}
