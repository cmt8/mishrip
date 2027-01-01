//! D-1884. CR 113.2c, 305.6, 509–510, 613.1f.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, layers::chars, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GUIDE: &str = "Name:Test Hive Guide\nManaCost:0\nTypes:Artifact\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Get | TriggerDescription$ Text.\n\
SVar:Get:DB$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Creature.NoAbilities+YouOwn\n\
S:Mode$ Continuous | Affected$ Creature.NoAbilities+YouCtrl | AddPower$ 1 | AddToughness$ 1 | Description$ Text.\n\
S:Mode$ AssignCombatDamageAsUnblocked | ValidCard$ Creature.NoAbilities+YouCtrl | Optional$ True | Description$ Text.\nOracle:Text.";
const GIFT: &str = "Name:Test Hive Gift\nManaCost:2\nTypes:Artifact\n\
A:AB$ Mana | Cost$ T | Produced$ G W | RestrictValid$ Spell.Creature+NoAbilities | SpellDescription$ Text.\n\
S:Mode$ CantBlockBy | ValidAttacker$ Creature.NoAbilities+YouCtrl | ValidBlocker$ Creature.!NoAbilities | Description$ Text.\nOracle:Text.";
const ANT: &str = "Name:Test Hive Ant\nManaCost:G W\nTypes:Creature Insect\nPT:2/4\nOracle:";
const BEE: &str = "Name:Test Hive Bee\nManaCost:G W\nTypes:Creature Insect\nPT:2/4\nK:Vigilance\nOracle:Vigilance";
const FLY: &str = "Name:Test Hive Fly\nManaCost:G W\nTypes:Creature Insect\nPT:2/4\nA:AB$ GainLife | Cost$ 10 | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const WOOD: &str =
    "Name:Test Hive Wood\nManaCost:no cost\nTypes:Land Creature Forest Dryad\nPT:2/4\nOracle:";
const DULL: &str = "Name:Test Hive Sleep\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Creature | RemoveAllAbilities$ True | SpellDescription$ Text.\nOracle:Text.";
const GRANT: &str = "Name:Test Hive Leap\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | KW$ Flying | SpellDescription$ Text.\nOracle:Text.";
const PLAIN: &str = "Test Hive Ant";
const KEYWORD: &str = "Test Hive Bee";
const ACTIVATED: &str = "Test Hive Fly";
const LAND: &str = "Test Hive Wood";
fn scene(step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GUIDE, GIFT, ANT, BEE, FLY, WOOD, DULL, GRANT], &[]),
        1884,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, step);
    sc
}
#[test]
fn only_a_creature_card_you_own_with_no_abilities_can_return() {
    let mut sc = scene(Step::PrecombatMain);
    sc.card(A, Hand, "Test Hive Guide");
    let ant = sc.card(A, Graveyard, PLAIN);
    sc.cards(A, Graveyard, &[KEYWORD, ACTIVATED, LAND]);
    sc.card(B, Graveyard, PLAIN);
    let mut s = Script::new(sc.build());
    s.cast("Test Hive Guide").pass_all();
    assert_eq!(
        s.options(),
        &[OptionDesc::Target {
            target: Target::Object(ant)
        }]
    );
    s.target_object(ant).pass_all();
    assert!(s.find(A, Hand, PLAIN).is_some());
    assert!(s.find(B, Graveyard, PLAIN).is_some());
}
#[test]
fn actual_abilities_including_intrinsic_and_granted_ones_change_the_bonus() {
    let mut sc = scene(Step::PrecombatMain);
    let guide = sc.card(A, Battlefield, "Test Hive Guide");
    let ant = sc.card(A, Battlefield, PLAIN);
    let other = sc.card(B, Battlefield, PLAIN);
    let bee = sc.card(A, Battlefield, KEYWORD);
    let fly = sc.card(A, Battlefield, ACTIVATED);
    let wood = sc.card(A, Battlefield, LAND);
    sc.cards(
        A,
        Hand,
        &["Test Hive Sleep", "Test Hive Sleep", "Test Hive Leap"],
    );
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(guide)).join(" ");
    assert!(text.contains("creature card with no abilities"), "{text}");
    assert!(text.contains("you control with no abilities"), "{text}");
    assert_eq!(chars(&s.st, ant).power, Some(3));
    for id in [other, bee, fly, wood] {
        assert_eq!(chars(&s.st, id).power, Some(2));
    }
    s.cast("Test Hive Leap").target_object(ant).pass_all();
    assert_eq!(chars(&s.st, ant).power, Some(2));
    for id in [fly, wood] {
        s.cast("Test Hive Sleep").target_object(id).pass_all();
        assert_eq!(chars(&s.st, id).power, Some(3));
    }
}
#[test]
fn withholding_or_granting_the_assignment_permission_is_per_creature() {
    for (name, allowed) in [(PLAIN, true), (KEYWORD, false)] {
        let mut sc = scene(Step::BeginningOfCombat);
        sc.card(A, Battlefield, "Test Hive Guide");
        let id = sc.card(A, Battlefield, name);
        let guard = sc.card(B, Battlefield, PLAIN);
        let mut s = Script::new(sc.build());
        s.pass_all()
            .pick("attack", |_, o| {
                *o == OptionDesc::Attack {
                    attacker: id,
                    defender: B,
                }
            })
            .pass_all();
        s.pick(
            "block",
            |_, o| matches!(o,OptionDesc::Block{blocker,..} if *blocker==guard),
        )
        .pass_all();
        if allowed {
            assert_eq!(
                s.kind(),
                ChoiceKind::AssignAsUnblocked {
                    attacker: id,
                    has_destination: true
                }
            );
            s.pick("through", |_, o| *o == OptionDesc::Accept);
        }
        assert_eq!(s.st.player(B).life, if allowed { 37 } else { 40 });
        assert_eq!(s.st.object(id).damage_marked, 2);
    }
}
#[test]
fn restricted_mana_and_blocking_use_the_same_property() {
    let mut sc = scene(Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Hive Gift");
    sc.cards(A, Hand, &[PLAIN, KEYWORD, ACTIVATED]);
    let mut s = Script::new(sc.build());
    let gift = s.find(A, Battlefield, "Test Hive Gift").unwrap();
    let text = rules_text(s.st.card_def(gift)).join(" ");
    assert!(text.contains("creature spells with no abilities"), "{text}");
    assert!(!s.can_cast(KEYWORD) && !s.can_cast(ACTIVATED));
    s.cast(PLAIN).pay().pass_all();
    assert!(s.find(A, Battlefield, PLAIN).is_some());
    let mut sc = scene(Step::BeginningOfCombat);
    sc.card(A, Battlefield, "Test Hive Gift");
    let attacker = sc.card(A, Battlefield, PLAIN);
    let blocker = sc.card(B, Battlefield, PLAIN);
    sc.cards(B, Battlefield, &[KEYWORD, ACTIVATED]);
    let mut s = Script::new(sc.build());
    s.pass_all()
        .pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        })
        .pass_all();
    let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
    let guards = g
        .options()
        .iter()
        .filter_map(|o| {
            if let OptionDesc::Block { blocker, .. } = o {
                Some(*blocker)
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(guards, [blocker]);
    g.respond(Response::Pick(vec![]));
    for bad in ["NoAbilities+!NoAbilities", "NoActivatedAbilities"] {
        assert!(!forge_test_blockers(&GUIDE.replace("NoAbilities", bad)).is_empty());
    }
}
