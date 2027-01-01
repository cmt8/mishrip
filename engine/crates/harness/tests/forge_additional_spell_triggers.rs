//! D-384, CR 603.2d, 707.10. Invented Forge scripts.
//! See docs/rules-notes/d384-additional-spell-triggers.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, PlayerId, Response,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const RUNE: &str = "Name:Test Spring Rune\nManaCost:2\nTypes:Enchantment\n\
 S:Mode$ Panharmonicon | ValidMode$ SpellCast,SpellCopy,SpellCastOrCopy | ValidCard$ Permanent.YouCtrl | ValidCause$ Instant,Sorcery | ValidActivator$ You | Description$ Text.\nOracle:Text.";
const WATCH: &str = "Name:Test Spring Bell\nManaCost:1\nTypes:Artifact\n\
 T:Mode$ SpellCastOrCopy | ValidCard$ Card | ValidActivatingPlayer$ Player | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\n\
 SVar:Reward:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
const WIDE: &str = "Name:Test Spring Lens\nManaCost:3\nTypes:Artifact\n\
 S:Mode$ Panharmonicon | ValidCard$ Card.YouCtrl+Colorless+Other | ValidZone$ Battlefield,Stack | Description$ Text.\n\
 T:Mode$ SpellCast | ValidCard$ Card.Colorless | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\n\
 SVar:Reward:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
const FOX: &str = "Name:Test Spring Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/1\n\
 T:Mode$ SpellCast | ValidCard$ Card.Self | TriggerZones$ Stack | Execute$ Reward | TriggerDescription$ Text.\n\
 SVar:Reward:DB$ GainLife | LifeAmount$ 5\nOracle:Text.";
const GIFT: &str = "Name:Test Spring Gift\nManaCost:0\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Spring Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target instant or sorcery spell.";

fn setup(rune: &str, watch: &str, wide: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[rune, watch, wide, FOX, GIFT, COPY], &[]),
        384,
    );
    sc.turn(P, Step::PrecombatMain);
    for p in [P, Q] {
        sc.library(p, "Forest", 10);
        sc.cards(
            p,
            Hand,
            &["Test Spring Gift", "Test Spring Echo", "Test Spring Fox"],
        );
    }
    sc
}

fn order(s: &mut Script) {
    while s.kind() == ChoiceKind::OrderTriggers {
        let n = s.options().len();
        s.respond(Response::Order((0..n).collect()));
    }
}

fn settle(s: &mut Script) {
    order(s);
    while !s.st.stack.is_empty() {
        s.pass_all();
        order(s);
    }
}

fn triggers(s: &Script, id: ObjectId) -> usize {
    s.count(|e| matches!(e, Event::Triggered{source,..}if *source==id))
}

#[test]
fn each_effect_adds_one_independent_occurrence_for_its_controllers_abilities() {
    let mut sc = setup(RUNE, WATCH, WIDE);
    let rune = sc.card(P, Battlefield, "Test Spring Rune");
    sc.card(P, Battlefield, "Test Spring Rune");
    let ours = sc.card(P, Battlefield, "Test Spring Bell");
    let theirs = sc.card(Q, Battlefield, "Test Spring Bell");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(rune)).join(" ");
    assert!(
        text.contains("you casting or copying an instant or sorcery spell"),
        "{text}"
    );
    s.cast("Test Spring Gift").pay();
    assert_eq!(triggers(&s, ours), 3);
    assert_eq!(triggers(&s, theirs), 1);
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    let before = s.events.len();
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        order(g);
        assert_eq!(g.st.stack.len(), 5);
        settle(g);
        assert_eq!(g.st.player(P).life, 47);
        assert_eq!(g.st.player(Q).life, 41);
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
    assert_eq!(&s.events[before..], restored.events);
}

#[test]
fn copying_is_one_event_and_uses_the_copier() {
    let mut sc = setup(RUNE, WATCH, WIDE);
    sc.card(Q, Battlefield, "Test Spring Rune");
    let watcher = sc.card(Q, Battlefield, "Test Spring Bell");
    let mut s = Script::new(sc.build());
    s.cast("Test Spring Gift").pay();
    assert_eq!(triggers(&s, watcher), 1);
    s.pass()
        .cast("Test Spring Echo")
        .target("Test Spring Gift")
        .pay();
    assert_eq!(triggers(&s, watcher), 3);
    settle(&mut s);
    assert_eq!(triggers(&s, watcher), 5);
    assert_eq!(s.st.player(Q).life, 49);
    assert_eq!(s.st.player(P).life, 44);
}

#[test]
fn casting_a_creature_fails_the_cause_but_the_watcher_still_triggers_once() {
    let mut sc = setup(RUNE, WATCH, WIDE);
    sc.card(P, Battlefield, "Test Spring Rune");
    let watch = sc.card(P, Battlefield, "Test Spring Bell");
    let mut s = Script::new(sc.build());
    s.cast("Test Spring Fox").pay();
    assert_eq!(triggers(&s, watch), 1);
    settle(&mut s);
    assert_eq!(s.st.player(P).life, 46);
}

#[test]
fn stack_sources_require_explicit_coverage_and_the_static_never_doubles_its_own_trigger() {
    for include in [false, true] {
        let wide = if include {
            WIDE.to_string()
        } else {
            WIDE.replace(" | ValidZone$ Battlefield,Stack", "")
        };
        let mut sc = setup(RUNE, WATCH, &wide);
        let lens = sc.card(P, Battlefield, "Test Spring Lens");
        let watch = sc.card(P, Battlefield, "Test Spring Bell");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(lens)).join(" ");
        assert_eq!(
            text.contains(
                "a colorless spell you control or another colorless permanent you control"
            ),
            include,
            "{text}"
        );
        s.cast("Test Spring Fox").pay();
        order(&mut s);
        let spell = s.st.stack[0].id;
        assert_eq!(triggers(&s, lens), 1);
        assert_eq!(triggers(&s, watch), 2);
        assert_eq!(triggers(&s, spell), 1 + usize::from(include));
        settle(&mut s);
        assert_eq!(s.st.player(P).life, if include { 54 } else { 49 });
    }
}

#[test]
fn once_each_turn_caps_the_bonus() {
    let watch = WATCH.replace("Execute$ Reward", "ActivationLimit$ 1 | Execute$ Reward");
    let mut sc = setup(RUNE, &watch, WIDE);
    sc.card(P, Battlefield, "Test Spring Rune");
    let watcher = sc.card(P, Battlefield, "Test Spring Bell");
    let mut s = Script::new(sc.build());
    s.cast("Test Spring Gift").pay();
    settle(&mut s);
    assert_eq!(triggers(&s, watcher), 1);
}

#[test]
fn unsupported_activators_zones_and_causes_remain_diagnostic() {
    for bad in [
        RUNE.replace("ValidActivator$ You", "ValidActivator$ Player.Active"),
        RUNE.replace("Instant,Sorcery", "Instant.YouCtrl,Sorcery"),
        RUNE.replace("SpellCast,SpellCopy,SpellCastOrCopy", "SpellCast,SpellCopy"),
        WIDE.replace("Battlefield,Stack", "Stack"),
        WIDE.replace("Card.YouCtrl", "Permanent.YouCtrl"),
        WIDE.replace("Colorless+Other", "tapped+Other"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "compiled {bad}");
    }
}

#[test]
fn a_permanent_can_add_an_occurrence_to_its_own_ability() {
    let rune = RUNE.replace(
        "Oracle:Text.",
        "T:Mode$ SpellCastOrCopy | ValidCard$ Instant,Sorcery | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Prize | TriggerDescription$ Text.\n\
         SVar:Prize:DB$ GainLife | LifeAmount$ 1\nOracle:Text.",
    );
    let mut sc = setup(&rune, WATCH, WIDE);
    let source = sc.card(P, Battlefield, "Test Spring Rune");
    let mut s = Script::new(sc.build());
    s.cast("Test Spring Gift").pay();
    assert_eq!(triggers(&s, source), 2);
    settle(&mut s);
    assert_eq!(s.st.player(P).life, 46);
}
