//! D-1774. Select an entire group first, then assign its destinations.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{
    forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script,
    text::decision_prompt,
};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Tactical Signal";
const SIGNAL: &str = "Name:Test Tactical Signal\nManaCost:0\nTypes:Instant\n\
A:SP$ Effect | StaticAbilities$ Direct | ActivationPhases$ Upkeep->BeginCombat | ActivationFirstCombat$ True | SpellDescription$ Text.\n\
SVar:Direct:Mode$ Continuous | Affected$ Player | DeclaresAttackers$ You | DeclaresBlockers$ You | Description$ Text.\nOracle:Cast this spell only before attackers are declared.";
const RAM: &str = "Test Garrison Ram";
const BODY: &str =
    "Name:Test Garrison Ram\nManaCost:0\nTypes:Creature Sheep\nPT:2/3\nK:Haste\nOracle:Haste";
const WOLF: &str = "Name:Test Pack Wolf\nManaCost:0\nTypes:Creature Wolf\nPT:2/3\nK:CARDNAME can't attack alone.\nOracle:Text.";
const TAX: &str = "Name:Test Road Fee\nManaCost:1\nTypes:Enchantment\nS:Mode$ CantAttackUnless | ValidCard$ Creature | Target$ You | Cost$ 1 | Description$ Text.\nOracle:Text.";
const LIMIT: &str = "Name:Test Small Bridge\nManaCost:1\nTypes:Artifact\nS:Mode$ AttackRestrict | MaxAttackers$ 1 | ValidDefender$ You | Description$ Text.\nOracle:Text.";
const GOAD: &str = "Name:Test Loud Horn\nManaCost:1\nTypes:Artifact\nS:Mode$ Continuous | Affected$ Creature.OppCtrl | Goad$ True | Description$ Text.\nOracle:Text.";
const WALKER: &str = "Name:Test Camp Leader\nManaCost:1\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SIEGE: &str = "Name:Test Camp Siege\nManaCost:0\nTypes:Battle Siege\nDefense:4\nAlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\nName:Test Camp Fiend\nManaCost:no cost\nColors:red\nTypes:Creature Devil\nPT:3/1\nOracle:";
fn scene(n: u8) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(n),
        forge_test_catalog(&[SIGNAL, BODY, WOLF, TAX, LIMIT, GOAD, WALKER, SIEGE], &[]),
        1774,
    );
    for i in 0..n {
        sc.library(PlayerId(i), "Island", 8);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc.cards(B, Hand, &[NAME, NAME]);
    sc
}
fn start(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(B, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("which creatures attack") && text.contains("which creatures block"),
        "{text}"
    );
    s.pass().cast(NAME).pay().pass_all().pass_all();
    s
}
fn choose(s: &mut Script, id: ObjectId, yes: bool) {
    assert_eq!(
        (s.who(), s.kind()),
        (B, ChoiceKind::ChooseAttacker { creature: id })
    );
    assert!(player_view(&s.st, B).declaration_rules.is_none());
    assert!(player_view(&s.st, A).decision.is_none());
    s.pick("group", |_, o| {
        *o == if yes {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        }
    });
}
fn attack(s: &mut Script, id: ObjectId, player: PlayerId) {
    assert_eq!(
        (s.who(), s.kind()),
        (A, ChoiceKind::AttackDestination { attacker: id })
    );
    s.pick("destination", |_, o| {
        *o == OptionDesc::Attack {
            attacker: id,
            defender: player,
        }
    });
}
fn reload(s: &mut Script) {
    let hash = s.st.state_hash();
    s.st = load_json(&save_json(&s.st)).unwrap();
    assert_eq!(s.st.state_hash(), hash);
}
#[test]
fn cr_508_and_509_choose_the_group_then_all_defenders_then_the_actual_blocks() {
    let mut sc = scene(3);
    let a = sc.cards(A, Battlefield, &[RAM; 3]);
    let b = sc.card(B, Battlefield, RAM);
    let c = sc.card(C, Battlefield, RAM);
    let mut s = start(sc);
    choose(&mut s, a[0], true);
    reload(&mut s);
    choose(&mut s, a[1], false);
    choose(&mut s, a[2], true);
    let view = player_view(&s.st, A);
    assert_eq!(
        view.proposed_attackers
            .iter()
            .map(|c| c.creature)
            .collect::<Vec<_>>(),
        [a[0], a[2]]
    );
    assert!(player_view(&s.st, C).proposed_attackers.is_empty());
    assert!(decision_prompt(&view, s.decision()).contains(RAM));
    assert!(!s.st.object(a[0]).tapped);
    attack(&mut s, a[0], C);
    assert!(!s.st.object(a[0]).tapped);
    reload(&mut s);
    attack(&mut s, a[2], B);
    assert!(s.st.object(a[0]).tapped && s.st.object(a[2]).tapped);
    assert!(!s.st.object(a[1]).tapped);
    s.pass();
    assert_eq!(s.who(), B);
    assert!(!s.can_cast(NAME));
    s.pass_all();
    for (blocker, attacker) in [(b, a[2]), (c, a[0])] {
        assert_eq!((s.who(), s.kind()), (B, ChoiceKind::DeclareBlockers));
        s.pick("block", |_, o| {
            *o == OptionDesc::Block { blocker, attacker }
        });
    }
    assert_eq!(s.count(|e| matches!(e, Event::BlockerDeclared { .. })), 2);
}
#[test]
fn requirements_restrict_the_group_and_the_active_players_destinations() {
    let mut sc = scene(3);
    let a = sc.card(A, Battlefield, RAM);
    sc.card(B, Battlefield, "Test Loud Horn");
    let mut s = start(sc);
    assert_eq!(
        s.options(),
        [OptionDesc::Attack {
            attacker: a,
            defender: C
        }]
    );
    attack(&mut s, a, C);

    let mut sc = scene(3);
    let first = sc.card(A, Battlefield, "Test Pack Wolf");
    let second = sc.card(A, Battlefield, RAM);
    sc.card(B, Battlefield, "Test Small Bridge");
    let mut s = start(sc);
    choose(&mut s, first, true);
    // The other creature must accompany it. Only one can attack B.
    attack(&mut s, first, B);
    assert_eq!(
        s.options(),
        [OptionDesc::Attack {
            attacker: second,
            defender: C
        }]
    );
    attack(&mut s, second, C);
}
#[test]
fn a_refusal_redoes_only_membership_and_cannot_force_a_loop() {
    let mut sc = scene(2);
    let a = sc.cards(A, Battlefield, &[RAM, RAM]);
    let land = sc.card(A, Battlefield, "Forest");
    sc.card(B, Battlefield, "Test Road Fee");
    let mut s = start(sc);
    choose(&mut s, a[0], true);
    choose(&mut s, a[1], true);
    assert_eq!(s.who(), A);
    assert_eq!(s.options(), [OptionDesc::Decline]);
    assert!(player_view(&s.st, B).decision.is_none());
    s.respond(Response::Pick(vec![0]));
    choose(&mut s, a[0], true);
    // Both attackers together are no longer possible. The first
    // alone is affordable, but its controller may still decline.
    assert_eq!(s.who(), A);
    assert!(s.options().contains(&OptionDesc::Attack {
        attacker: a[0],
        defender: B
    }));
    assert!(s.options().contains(&OptionDesc::Decline));
    let view = player_view(&s.st, A);
    assert!(harness::text::option_line(&view, &s.options()[0]).contains("{1}"));
    reload(&mut s);
    s.pick("decline", |_, o| *o == OptionDesc::Decline);
    assert!(a.iter().all(|&id| !s.st.object(id).tapped));
    assert!(!s.st.object(land).tapped);
    choose(&mut s, a[1], true);
    attack(&mut s, a[1], B);
    s.pay();
    assert!(s.st.object(land).tapped);
    assert!(!s.st.object(a[0]).tapped);
    assert!(s.st.object(a[1]).tapped);
}
#[test]
fn an_untaxed_destination_keeps_the_group_mandatory() {
    let mut sc = scene(3);
    let a = sc.card(A, Battlefield, RAM);
    sc.card(B, Battlefield, "Test Road Fee");
    let mut s = start(sc);
    choose(&mut s, a, true);
    assert_eq!(
        s.options(),
        [OptionDesc::Attack {
            attacker: a,
            defender: C
        }]
    );
    attack(&mut s, a, C);
}
#[test]
fn battle_and_planeswalker_are_selected_by_the_active_player() {
    let mut sc = scene(3);
    sc.turn(A, Step::PrecombatMain);
    let a = sc.cards(A, Battlefield, &[RAM, RAM]);
    let walker = sc.card(B, Battlefield, "Test Camp Leader");
    sc.counters(walker, CounterKind::LOYALTY, 4);
    sc.card(A, Hand, "Test Camp Siege");
    let mut s = Script::new(sc.build());
    s.cast("Test Camp Siege")
        .pass_all()
        .pick("protector", |_, o| *o == OptionDesc::Player { player: C });
    let battle = s.find(A, Battlefield, "Test Camp Siege").unwrap();
    s.pass().cast(NAME).pass_all().pass_all().pass_all();
    for &id in &a {
        choose(&mut s, id, true);
    }
    assert_eq!(s.who(), A);
    s.pick("walker", |_, o| {
        *o == OptionDesc::AttackPlaneswalker {
            attacker: a[0],
            planeswalker: walker,
        }
    });
    assert_eq!(s.who(), A);
    s.pick("battle", |_, o| {
        *o == OptionDesc::AttackBattle {
            attacker: a[1],
            battle,
        }
    });
    assert_eq!(
        s.count(|e| matches!(e, Event::AttacksBattle { protector: C, .. })),
        1
    );
}
#[test]
fn reject_other_choosers_and_unsupported_scopes() {
    for bad in [
        SIGNAL.replace("DeclaresAttackers$ You", "DeclaresAttackers$ Opponent"),
        SIGNAL.replace("Affected$ Player", "Affected$ Player.Opponent"),
        SIGNAL.replace(
            "ActivationFirstCombat$ True",
            "ActivationFirstCombat$ False",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
