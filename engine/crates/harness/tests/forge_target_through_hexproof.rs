//! D-1076. Targeting as though an object or player lacked hexproof.
use card_model::{Keyword, TargetFilter, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, PlayerId, layers::chars, players::has_hexproof,
    stack::Target, targeting::is_legal, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const OPEN: &str = "Name:Test Open Sky\nManaCost:0\nTypes:Enchantment\nK:Flash\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Drain | TriggerDescription$ Text.\n\
SVar:Drain:DB$ Pump | ValidTgts$ Creature.OppCtrl | NumAtt$ -3 | NumDef$ -3 | IsCurse$ True\n\
S:Mode$ IgnoreHexproof | ValidEntity$ Creature.OppCtrl | Description$ Text.\n\
S:Mode$ DisableTriggers | Secondary$ True | ValidTrigger$ Triggered.Ward | ValidCard$ Creature.OppCtrl+inZoneBattlefield | Description$ Text.\nOracle:Text.";
const LENS: &str = "Name:Test Snow Lens\nManaCost:0\nTypes:Artifact\n\
S:Mode$ IgnoreHexproof | Activator$ You | ValidEntity$ Creature.OppCtrl | Description$ Text.\nOracle:Text.";
const LAMP: &str = "Name:Test Snow Lamp\nManaCost:0\nTypes:Artifact\n\
S:Mode$ IgnoreHexproof | Activator$ You | ValidEntity$ Permanent.OppCtrl,Opponent | Description$ Text.\nOracle:Text.";
const SIGNAL: &str = "Name:Test Signal\nManaCost:no cost\nTypes:Land\n\
A:AB$ Effect | Cost$ 1 T | StaticAbilities$ Clear | SpellDescription$ Text.\n\
SVar:Clear:Mode$ IgnoreHexproof | Activator$ You | ValidEntity$ Opponent,Creature.OppCtrl | Description$ Text.\nOracle:Text.";
const BIRD: &str = "Name:Test Hidden Bird\nManaCost:0\nTypes:Creature Bird\nPT:2/2\nK:Flash\nK:Hexproof\nK:Ward:2\nOracle:Text.";
const MAGE: &str = "Name:Test Hidden Mage\nManaCost:0\nTypes:Creature Wizard\nPT:2/2\nK:Hexproof\nK:Ward:2\n\
T:Mode$ BecomesTarget | ValidTarget$ Card.Self | ValidSource$ SpellAbility.OppCtrl | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
SVar:Gain:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";
const COVER: &str = "Name:Test Hidden Shield\nManaCost:0\nTypes:Artifact\nK:Hexproof\n\
S:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
const STATUE: &str = "Name:Test Cold Statue\nManaCost:0\nTypes:Artifact\nK:Ward:3\nOracle:Text.";
const SHROUD: &str = "Name:Test Secret Bird\nManaCost:0\nTypes:Creature Bird\nPT:2/2\nK:Shroud\nK:Hexproof\nOracle:Text.";
const PROTECTED: &str = "Name:Test Guard Bird\nManaCost:0\nTypes:Creature Bird\nPT:2/2\nK:Protection from everything\nK:Hexproof\nOracle:Text.";
const MONO: &str = "Name:Test Moon Bird\nManaCost:0\nTypes:Creature Bird\nPT:2/2\nK:Hexproof:Card.MonoColor:monocolored\nOracle:Text.";
const WAVE: &str = "Name:Test Sky Wave\nManaCost:U\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Sky Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact,Enchantment | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(
            &[
                OPEN, LENS, LAMP, SIGNAL, BIRD, MAGE, COVER, STATUE, SHROUD, PROTECTED, MONO, WAVE,
                BREAK,
            ],
            &[],
        ),
        1076,
    );
    for p in [A, B, C] {
        sc.library(p, "Island", 7);
        sc.card(p, Battlefield, "Island");
        sc.card(p, Hand, "Test Sky Wave");
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &["Test Open Sky", "Test Sky Break"]);
    sc
}
fn legal(s: &Script, by: PlayerId, target: Target) -> bool {
    let source = s.find(by, Hand, "Test Sky Wave").unwrap();
    is_legal(
        &s.st,
        &TargetFilter::AnyTarget,
        target,
        by,
        Some(source),
        None,
    )
}
fn artifact(s: &Script, by: PlayerId, target: ObjectId) -> bool {
    is_legal(
        &s.st,
        &TargetFilter::Permanent(vec![Default::default()]),
        Target::Object(target),
        by,
        None,
        None,
    )
}
#[test]
fn the_entry_trigger_itself_can_target_through_both_defenses() {
    let mut sc = scene();
    let bird = sc.card(B, Battlefield, "Test Hidden Bird");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Open Sky").unwrap())).join(" ");
    assert!(
        text.contains("as though they didn't have hexproof")
            && text.contains("Ward abilities of creatures your opponents control don't trigger"),
        "{text}"
    );
    assert!(!legal(&s, A, Target::Object(bird)));
    s.cast("Test Open Sky").pass_all().target_object(bird);
    assert_eq!(s.st.stack.len(), 1, "no ward");
    s.st = load_json(&save_json(&s.st)).unwrap();
    assert!(chars(&s.st, bird).has(Keyword::Hexproof));
    s.pass_all();
    assert!(s.find(B, Graveyard, "Test Hidden Bird").is_some());
}
#[test]
fn removing_the_source_restores_hexproof_before_resolution() {
    let mut sc = scene();
    let bird = sc.card(B, Battlefield, "Test Hidden Bird");
    let mut s = Script::new(sc.build());
    s.cast("Test Open Sky").pass_all().target_object(bird);
    s.cast("Test Sky Break")
        .target("Test Open Sky")
        .pass_all()
        .pass_all();
    assert!(!legal(&s, A, Target::Object(bird)));
    assert_eq!(s.find(B, Battlefield, "Test Hidden Bird"), Some(bird));
}
#[test]
fn ward_is_specific_to_opposing_creatures_and_other_target_triggers_still_work() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Open Sky");
    let mage = sc.card(B, Battlefield, "Test Hidden Mage");
    let statue = sc.card(B, Battlefield, "Test Cold Statue");
    let own = sc.card(A, Battlefield, "Test Hidden Bird");
    let mut s = Script::new(sc.build());
    assert!(legal(&s, C, Target::Object(mage)));
    assert!(!legal(&s, C, Target::Object(own)));
    s.cast("Test Sky Wave").target_object(mage).pay();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(B).life, 23);
    assert!(s.find(B, Graveyard, "Test Hidden Mage").is_some());
    s.cast("Test Sky Break").target_object(statue);
    assert_eq!(s.st.stack.len(), 2, "ward on noncreature still triggers");
}
#[test]
fn when_only_your_spells_and_abilities_are_allowed_ward_is_unchanged() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Snow Lens");
    let bird = sc.card(B, Battlefield, "Test Hidden Bird");
    let mono = sc.card(B, Battlefield, "Test Moon Bird");
    let guard = sc.card(B, Battlefield, "Test Guard Bird");
    let hidden = sc.card(B, Battlefield, "Test Secret Bird");
    let artifact_id = sc.card(B, Battlefield, "Test Hidden Shield");
    let mut s = Script::new(sc.build());
    for id in [bird, mono] {
        assert!(legal(&s, A, Target::Object(id)));
        assert!(!legal(&s, C, Target::Object(id)));
    }
    for id in [hidden, guard] {
        assert!(!legal(&s, A, Target::Object(id)));
    }
    assert!(!legal(&s, A, Target::Player(B)));
    assert!(!artifact(&s, A, artifact_id));
    s.cast("Test Sky Wave").target_object(bird).pay();
    assert_eq!(s.st.stack.len(), 2, "ward still triggers");
}
#[test]
fn broader_scope_reaches_noncreatures_and_players() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Snow Lamp");
    let shield = sc.card(B, Battlefield, "Test Hidden Shield");
    let s = Script::new(sc.build());
    for by in [A, C] {
        assert_eq!(artifact(&s, by, shield), by == A);
        assert_eq!(legal(&s, by, Target::Player(B)), by == A);
    }
}
#[test]
fn a_temporary_permission_applies_to_later_entries_and_expires() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Signal");
    let shield = sc.card(B, Battlefield, "Test Hidden Shield");
    sc.card(B, Hand, "Test Hidden Bird");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, "Test Signal").unwrap())).join(" ");
    assert!(
        text.contains("this turn") && text.contains("abilities you control"),
        "{text}"
    );
    assert!(!legal(&s, A, Target::Player(B)));
    s.activate("Test Signal").pay().pass_all();
    s.st = load_json(&save_json(&s.st)).unwrap();
    assert!(has_hexproof(&s.st, B));
    assert!(legal(&s, A, Target::Player(B)));
    assert!(!legal(&s, C, Target::Player(B)));
    assert!(!artifact(&s, A, shield));
    s.pass().cast("Test Hidden Bird").pass_all();
    let bird = s.find(B, Battlefield, "Test Hidden Bird").unwrap();
    assert!(legal(&s, A, Target::Object(bird)));
    for _ in 0..30 {
        if s.st.turn.active == B {
            assert!(!legal(&s, A, Target::Player(B)));
            assert!(!legal(&s, A, Target::Object(bird)));
            return;
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        s.pass_all();
    }
    panic!("missed cleanup")
}
#[test]
fn unsupported_scopes_do_not_compile() {
    for bad in [
        OPEN.replace("Triggered.Ward", "Triggered.Ability"),
        OPEN.replace("Creature.OppCtrl+inZoneBattlefield", "Creature.YouCtrl"),
        LENS.replace("Activator$ You", "Activator$ Opponent"),
        LENS.replace("Creature.OppCtrl", "Creature.YouCtrl"),
        SIGNAL.replace("Opponent,Creature.OppCtrl", "Opponent,Artifact.OppCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
