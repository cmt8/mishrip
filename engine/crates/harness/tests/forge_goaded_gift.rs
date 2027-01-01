//! D-2576. A lasting rule and a granted ability on an optional gift.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const HOST:&str="Name:Test Envoy
ManaCost:0
Types:Creature Wizard
PT:3/3
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Recipient | TriggerDescription$ Text.
SVar:Recipient:DB$ Pump | ValidTgts$ Opponent | SubAbility$ Donate
SVar:Donate:DB$ GainControl | ValidTgts$ Creature.YouCtrl | TargetMin$ 0 | TargetMax$ 1 | NewController$ ParentTarget | SubAbility$ Mark
SVar:Mark:DB$ PutCounter | Defined$ TargetedCard | CounterType$ P1P1 | CounterNum$ 2 | SubAbility$ Tap
SVar:Tap:DB$ Tap | Defined$ Targeted | SubAbility$ Provoke
SVar:Provoke:DB$ Goad | Defined$ Targeted | Duration$ Permanent | SubAbility$ Grant
SVar:Grant:DB$ Animate | Defined$ Targeted | staticAbilities$ Restrict | Duration$ Permanent
SVar:Restrict:Mode$ CantSacrifice | ValidCard$ Card.Self | Description$ Text.
T:Mode$ Attacks | ValidCard$ Creature.YouDontCtrl+YouOwn | TriggerZones$ Battlefield | Execute$ Draw | TriggerDescription$ Text.
SVar:Draw:DB$ Draw | Defined$ You | NumCards$ 1
Oracle:Target opponent gains control of up to one target creature you control. It is goaded for the rest of the game.";
const BODY: &str = "Name:Test Gift\nManaCost:0\nTypes:Creature Cat\nPT:1/2\nOracle:Text.";
const BLANK: &str = "Name:Test Dim\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Creature | RemoveAllAbilities$ True | SpellDescription$ Text.\nOracle:Text.";
const WARD: &str = "Name:Test Envoy Shield\nManaCost:0\nTypes:Instant\nA:SP$ Pump | Defined$ Player | KW$ Hexproof | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Retreat\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const ALTAR: &str = "Name:Test Envoy Altar\nManaCost:1\nTypes:Artifact\nA:AB$ Draw | Cost$ Sac<1/Creature/a creature> | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";

fn start() -> (Script, ObjectId, ObjectId, ObjectId) {
    let mut s = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[HOST, BODY, BLANK, WARD, REMOVE, ALTAR], &[]),
        2576,
    );
    for p in [A, B, C] {
        s.library(p, "Test Gift", 9);
    }
    s.turn(A, Step::PostcombatMain);
    let host = s.card(A, Battlefield, "Test Envoy");
    let id = s.card(A, Battlefield, "Test Gift");
    let altar = s.card(B, Battlefield, "Test Envoy Altar");
    s.card(B, Hand, "Test Dim");
    s.cards(A, Hand, &["Test Envoy Shield", "Test Retreat"]);
    let mut g = Script::new(s.build());
    let text = rules_text(g.st.card_def(host)).join(" ");
    assert!(
        text.contains("target opponent")
            && text.contains("up to one target creature you control")
            && text.contains("can't be sacrificed")
            && text.contains("goaded for the rest of the game"),
        "{text}"
    );
    g.pass_all().target_player(B);
    (g, id, host, altar)
}
fn goaded(g: &Script, id: ObjectId, by: &[PlayerId]) {
    for p in [A, B, C] {
        let v = player_view(&g.st, p);
        let card = v.battlefield.iter().find(|c| c.id == id).unwrap();
        assert_eq!(card.goaded, by);
    }
}
fn result(g: &Script, id: ObjectId, who: PlayerId) {
    assert_eq!(chars(&g.st, id).controller, who);
    assert_eq!(g.st.object(id).owner, A);
    assert_eq!(g.st.object(id).counters_of(CounterKind::PlusOne), 2);
    assert!(g.st.object(id).tapped);
    goaded(g, id, &[A]);
}
fn can_pay(g: &Script, altar: ObjectId) -> bool {
    assert_eq!(g.who(), B);
    g.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==altar))
}

#[test]
fn optional_gift_and_each_illegal_target_are_handled_independently() {
    let (mut g, id, _, _) = start();
    g.respond(Response::Pick(vec![])).pass_all();
    assert_eq!(chars(&g.st, id).controller, A);
    assert!(!g.st.object(id).tapped);
    goaded(&g, id, &[]);
    let (mut g, id, _, _) = start();
    g.target_object(id)
        .cast("Test Retreat")
        .target_object(id)
        .pass_all()
        .pass_all();
    assert!(g.find(A, Hand, "Test Gift").is_some());
    assert!(g.st.stack.is_empty());
    let (mut g, id, _, _) = start();
    g.target_object(id)
        .cast("Test Envoy Shield")
        .pass_all()
        .pass_all();
    result(&g, id, A);
}

#[test]
fn the_prohibition_is_a_granted_ability_while_goad_is_an_independent_rule() {
    let (mut g, id, host, altar) = start();
    g.target_object(id)
        .cast("Test Retreat")
        .target_object(host)
        .pass_all();
    let mut saved = Script::new(load_json(&save_json(&g.st)).unwrap());
    for game in [&mut g, &mut saved] {
        game.pass_all();
        result(game, id, B);
        game.pass();
        assert!(!can_pay(game, altar));
        game.cast("Test Dim").target_object(id).pass_all();
        result(game, id, B);
        game.pass();
        assert!(can_pay(game, altar));
    }
}

#[test]
fn declaring_the_gift_as_an_attacker_draws_for_its_owner() {
    let (mut g, id, _, _) = start();
    g.target_object(id).pass_all();
    result(&g, id, B);
    for _ in 0..20 {
        if g.kind() == ChoiceKind::DeclareAttackers {
            break;
        }
        g.pass_all();
    }
    assert_eq!((g.kind(), g.who()), (ChoiceKind::DeclareAttackers, B));
    assert!(!g.has(|_, o| matches!(o, OptionDesc::Attack { defender: A, .. })));
    let hand = g.st.zones.hands[0].len();
    g.pick("attack the third player", |_, o| {
        *o == OptionDesc::Attack {
            attacker: id,
            defender: C,
        }
    });
    assert_eq!(g.st.stack.len(), 1);
    g.pass_all();
    assert_eq!(g.st.zones.hands[0].len(), hand + 1);
}

#[test]
fn refuse_mismatched_recipients_and_rules() {
    for (old, new) in [
        ("Creature.YouCtrl", "Creature"),
        ("TargetMin$ 0", "TargetMin$ 1"),
        ("TargetMax$ 1", "TargetMax$ 2"),
        ("P1P1", "M1M1"),
        ("Defined$ TargetedCard", "Defined$ Self"),
        ("Goad | Defined$ Targeted", "Goad | Defined$ Self"),
        ("Duration$ Permanent", "Duration$ EndOfTurn"),
        ("Card.Self", "Card.EquippedBy"),
    ] {
        assert!(
            !forge_test_blockers(&HOST.replace(old, new)).is_empty(),
            "{new}"
        );
    }
}
#[test]
fn control_goad_and_the_prohibition_outlast_the_turn_but_end_on_zone_change() {
    let (mut g, id, _, altar) = start();
    g.target_object(id).pass_all();
    // The second attack is after the goading player's next turn.
    let mut declarations = 0;
    for _ in 0..150 {
        match g.kind() {
            ChoiceKind::Priority => g.pass_all(),
            ChoiceKind::DeclareAttackers if g.who() == B => {
                declarations += 1;
                goaded(&g, id, &[A]);
                assert!(!g.has(|_, o| matches!(o, OptionDesc::Attack { defender: A, .. })));
                g.pick("attack the other opponent", |_, o| {
                    *o == OptionDesc::Attack {
                        attacker: id,
                        defender: C,
                    }
                })
            }
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                g.respond(Response::Pick(vec![]))
            }
            // The following turn's end-step trigger needn't donate a creature.
            ChoiceKind::ChooseTargets { .. } if g.who() == A => {
                g.target_player(B).respond(Response::Pick(vec![]))
            }
            other => panic!("{other:?}"),
        };
        if declarations == 2 {
            break;
        }
    }
    assert_eq!(declarations, 2);
    assert!(!can_pay(&g, altar));
    g.pass()
        .pass()
        .cast("Test Retreat")
        .target_object(id)
        .pass_all();
    assert!(g.find(A, Hand, "Test Gift").is_some());
}
