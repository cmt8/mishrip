//! D-420. See docs/rules-notes/d420-attack-requirements.md.
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, declaration::Duty,
    layers::chars, player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Sunset Caller";
const CALLER: &str = "Name:Test Sunset Caller\nManaCost:0\nTypes:Creature Human\nPT:1/1\nK:Flash\nT:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Start | TriggerDescription$ Text.\nSVar:Start:DB$ Effect | StaticAbilities$ Attack,Away | Duration$ UntilYourNextTurn\nSVar:Attack:Mode$ MustAttack | ValidCreature$ Creature.OppCtrl | Description$ Text.\nSVar:Away:Mode$ MustAttack | ValidCreature$ Creature.OppCtrl | MustAttack$ Player.Other | Secondary$ True | Description$ Text.\nOracle:Text.";
const BEAR: &str =
    "Name:Test Quick Bear\nManaCost:0\nTypes:Creature Bear\nPT:2/2\nK:Haste\nOracle:Haste";
const DROP: &str = "Name:Test Dismiss\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const RULE: &str = "Name:Test Banner\nManaCost:0\nTypes:Enchantment\nS:Mode$ MustAttack | ValidCreature$ Creature.OppCtrl | MustAttack$ You | Description$ Text.\nOracle:Text.";
const GOAD: &str = "Name:Test Noise\nManaCost:0\nTypes:Artifact\nS:Mode$ Continuous | Affected$ Creature.OppCtrl | Goad$ True | Description$ Text.\nOracle:Text.";
const EEL: &str = "Name:Test Mad Eel\nManaCost:0\nTypes:Creature Fish\nPT:1/1\nS:Mode$ Continuous | AffectedDefined$ Self | AddPower$ 2 | AddToughness$ 2 | Condition$ Delirium | Description$ Text.\nS:Mode$ MustAttack | ValidCreature$ Card.Self | Condition$ Delirium | Secondary$ True\nOracle:Text.";
fn scene(n: u8) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(n),
        forge_test_catalog(&[CALLER, BEAR, DROP, RULE, GOAD, EEL], &[]),
        420,
    );
    for p in 0..n {
        sc.library(PlayerId(p), "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn summon(s: &mut Script) -> ObjectId {
    s.pass().cast(NAME).pay().pass_all().pass_all();
    assert!(!s.st.lasting.is_empty());
    s.find(B, Battlefield, NAME).unwrap()
}
fn declaration(s: &mut Script, min: usize) {
    s.pass_all().pass_all();
    assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
    assert_eq!(s.decision().prim, Primitive::PickN { min, max: 1 });
}
#[test]
fn cr_611_2c_new_attackers_follow_the_rule_after_its_source_leaves() {
    let mut sc = scene(3);
    sc.card(B, Hand, NAME);
    sc.cards(A, Hand, &["Test Quick Bear", "Test Dismiss"]);
    let mut s = Script::new(sc.build());
    let id = summon(&mut s);
    s.cast("Test Dismiss").target_object(id).pay().pass_all();
    s.cast("Test Quick Bear").pay().pass_all();
    let attacker = s.find(A, Battlefield, "Test Quick Bear").unwrap();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        declaration(g, 1);
        assert_eq!(
            g.options(),
            &[OptionDesc::Attack {
                attacker,
                defender: C
            }]
        );
        let view = player_view(&g.st, A);
        assert!(
            view.battlefield
                .iter()
                .find(|o| o.id == attacker)
                .unwrap()
                .goaded
                .is_empty()
        );
        let rules = view.declaration_rules.unwrap();
        assert_eq!(
            rules.rules.creatures[0].duties,
            [
                Duty::AttacksIfAble { source: id },
                Duty::AttacksOtherPlayerIfAble { other_than: B }
            ]
        );
        g.pick("attack the third player", |_, o| {
            matches!(o, OptionDesc::Attack { defender: C, .. })
        });
        for _ in 0..50 {
            if g.st.turn.active == B {
                break;
            }
            g.pass_all();
        }
        assert_eq!(g.st.turn.active, B);
        assert!(g.st.lasting.is_empty());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_508_1d_in_two_seats_the_first_requirement_still_applies() {
    let mut sc = scene(2);
    let attacker = sc.card(A, Battlefield, "Test Quick Bear");
    sc.card(B, Hand, NAME);
    let mut s = Script::new(sc.build());
    summon(&mut s);
    declaration(&mut s, 1);
    assert_eq!(
        s.options(),
        &[OptionDesc::Attack {
            attacker,
            defender: B
        }]
    );
}
#[test]
fn cr_701_15_separate_requirements_stack_with_an_actual_goad() {
    let mut sc = scene(3);
    let attacker = sc.card(A, Battlefield, "Test Quick Bear");
    sc.card(B, Hand, NAME);
    sc.cards(B, Battlefield, &["Test Noise", "Test Banner"]);
    let mut s = Script::new(sc.build());
    summon(&mut s);
    declaration(&mut s, 1);
    assert_eq!(
        s.options(),
        &[OptionDesc::Attack {
            attacker,
            defender: C
        }]
    );
    let rules = player_view(&s.st, A).declaration_rules.unwrap();
    let c = &rules.rules.creatures[0];
    assert_eq!(c.duties.len(), 4);
    assert!(c.duties.contains(&Duty::Goaded { by: B }));
    assert!(c.duties.contains(&Duty::AttacksPlayerIfAble { player: B }));
    for choice in &c.choices {
        assert_eq!(
            choice.obeys,
            if matches!(choice.option, OptionDesc::Attack { defender: B, .. }) {
                3
            } else {
                4
            }
        );
    }
}
#[test]
fn cr_508_1d_a_single_destination_is_a_requirement_of_its_own() {
    let mut sc = scene(3);
    let attacker = sc.card(A, Battlefield, "Test Quick Bear");
    sc.card(B, Battlefield, "Test Banner");
    let mut s = Script::new(sc.build());
    declaration(&mut s, 1);
    assert_eq!(
        s.options(),
        &[OptionDesc::Attack {
            attacker,
            defender: B
        }]
    );
}
#[test]
fn cr_611_3a_test_the_current_graveyard_at_declaration() {
    for fourth in [false, true] {
        let mut sc = scene(2);
        let id = sc.card(A, Battlefield, "Test Mad Eel");
        sc.cards(
            A,
            Graveyard,
            &["Test Quick Bear", "Test Dismiss", "Test Noise"],
        );
        if fourth {
            sc.card(A, Graveyard, "Forest");
        }
        let mut s = Script::new(sc.build());
        let words = card_model::describe::rules_text(s.st.card_def(id)).join(" ");
        assert!(
            words.contains("As long as") && !words.contains("if able if"),
            "{words}"
        );
        assert_eq!(chars(&s.st, id).power, Some(if fourth { 3 } else { 1 }));
        declaration(&mut s, usize::from(fourth));
    }
}
#[test]
fn reject_unsupported_destinations_and_conditions() {
    for bad in [
        CALLER.replace("Player.Other", "ChosenPlayer"),
        EEL.replace("Delirium", "Unsupported"),
        RULE.replace("MustAttack$ You", "MustAttack$ CardOwner"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
