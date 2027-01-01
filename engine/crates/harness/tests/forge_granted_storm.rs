//! D-900. CR 114.4, 601.2i, 702.40 and 707.10.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Response, stack::StackKind, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const EMBLEM: &str = "Name:Test Cloud Seal\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ Draw | NumCards$ 1 | SubAbility$ Emblem | SpellDescription$ Text.\n\
 SVar:Emblem:DB$ Effect | Name$ Emblem — Test Sky | StaticAbilities$ Teach | Duration$ Permanent\n\
 SVar:Teach:Mode$ Continuous | Affected$ Instant.YouCtrl,Sorcery.YouCtrl | AffectedZone$ Stack | AddKeyword$ Storm | Description$ Text.\n\
 Oracle:Draw a card. You get an emblem with \"Instant and sorcery spells you cast have storm.\"";
const GRANT: &str = "Name:Test Cloud Loom\nManaCost:0\nTypes:Artifact\n\
 S:Mode$ Continuous | Affected$ Instant.wasCastByYou,Sorcery.wasCastByYou | AffectedZone$ Stack | AddKeyword$ Storm | Description$ Text.\n\
 Oracle:Instant and sorcery spells you cast have storm.";
const WATCH: &str = "Name:Test Cloud Gauge\nManaCost:1\nTypes:Artifact\n\
 T:Mode$ SpellCast | ValidCard$ Card.nonCreature+YouCtrl | TriggerZones$ Battlefield | Execute$ Grow | TriggerDescription$ Text.\n\
 SVar:Grow:DB$ PutCounter | Defined$ Self | CounterType$ CHARGE | CounterNum$ 1\nOracle:Whenever you cast a noncreature spell, put a charge counter on this artifact.";
const CAT: &str = "Name:Test Cloud Cat\nManaCost:0\nTypes:Creature Cat\nPT:1/2\nOracle:";
const BOLT: &str = "Name:Test Cloud Spark\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const GIFT: &str = "Name:Test Cloud Gift\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const STORM: &str = "Name:Test Cloud Shower\nManaCost:0\nTypes:Sorcery\nK:Storm\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Storm\\nYou gain 2 life.";
const STOP: &str = "Name:Test Cloud Break\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card | TargetType$ Spell | SpellDescription$ Text.\nOracle:Counter target spell.";
const REMOVE: &str = "Name:Test Cloud Tear\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[EMBLEM, GRANT, WATCH, CAT, BOLT, GIFT, STORM, STOP, REMOVE],
            &[],
        ),
        900,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(
        A,
        Hand,
        &["Test Cloud Spark", "Test Cloud Gift", "Test Cloud Cat"],
    );
    sc.cards(
        B,
        Hand,
        &["Test Cloud Gift", "Test Cloud Break", "Test Cloud Tear"],
    );
    sc
}
#[test]
fn an_emblem_grants_storm_only_to_its_controllers_instants_and_sorceries() {
    let mut sc = setup();
    let card = sc.card(A, Hand, "Test Cloud Seal");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(card)).join(" ");
    assert!(
        text.contains("Instant and sorcery spells you cast have storm"),
        "{text}"
    );
    s.cast("Test Cloud Seal").pass_all();
    s.cast("Test Cloud Cat");
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().pass().cast("Test Cloud Gift");
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().cast("Test Cloud Spark").target_player(B);
    let spell = s.st.stack[0].id;
    let trigger = &s.st.stack[1];
    assert!(matches!(trigger.kind,StackKind::Ability{source,triggered:true,..} if source==spell));
    assert_eq!(trigger.facts.amount, 3);
    s.pass()
        .cast("Test Cloud Break")
        .target_object(spell)
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Cloud Spark").is_some());
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut restored] {
        g.pass_all();
        for player in [A, B, B] {
            assert!(matches!(g.kind(), ChoiceKind::NewTarget { .. }));
            g.target_player(player);
        }
        assert_eq!(g.st.stack.len(), 3);
        assert!(g.st.stack.iter().all(|s| s.kind == StackKind::Spell));
        g.pass_all().pass_all().pass_all();
        assert_eq!(g.st.player(A).life, 39);
        assert_eq!(g.st.player(B).life, 39);
        assert_eq!(g.st.player(A).cast_this_turn.len(), 3);
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
    assert_eq!(&s.events[mark..], restored.events);
}
#[test]
fn a_permanent_and_printed_storm_each_give_one_independent_trigger() {
    let mut sc = setup();
    let loom = sc.card(A, Battlefield, "Test Cloud Loom");
    sc.card(A, Hand, "Test Cloud Shower");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(loom)).join(" ");
    assert!(text.contains("spells you cast have storm"), "{text}");
    s.cast("Test Cloud Cat")
        .pass_all()
        .cast("Test Cloud Shower");
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    assert_eq!(s.options().len(), 2);
    s.respond(Response::Order(vec![1, 0]));
    assert_eq!(s.st.stack.len(), 3);
    s.pass()
        .cast("Test Cloud Tear")
        .target_object(loom)
        .pass_all();
    for _ in 0..5 {
        s.pass_all();
    }
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(A).life, 46);
    s.cast("Test Cloud Gift");
    assert_eq!(s.st.stack.len(), 1);
}
#[test]
fn the_noncreature_caster_filter_ignores_creatures_opponents_and_copies() {
    let mut sc = setup();
    let gauge = sc.card(A, Battlefield, "Test Cloud Gauge");
    sc.card(A, Hand, "Test Cloud Loom");
    let mut s = Script::new(sc.build());
    s.cast("Test Cloud Cat")
        .pass_all()
        .pass()
        .cast("Test Cloud Gift")
        .pass_all();
    assert_eq!(s.st.object(gauge).counters_of(CounterKind::CHARGE), 0);
    s.cast("Test Cloud Loom").pass_all().pass_all();
    assert_eq!(s.st.object(gauge).counters_of(CounterKind::CHARGE), 1);
    s.cast("Test Cloud Gift");
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![0, 1]));
    for _ in 0..6 {
        s.pass_all();
    }
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.object(gauge).counters_of(CounterKind::CHARGE), 2);
    assert_eq!(s.st.player(A).life, 44);
}
#[test]
fn refuse_partial_or_inconsistent_spell_filters_and_temporary_grants() {
    for bad in [
        GRANT.replace("Sorcery.wasCastByYou", "Sorcery"),
        GRANT.replace("AffectedZone$ Stack", "AffectedZone$ Battlefield"),
        GRANT.replace(
            "AddKeyword$ Storm",
            "AddKeyword$ Storm | RemoveAllAbilities$ True",
        ),
        EMBLEM.replace("Duration$ Permanent", "Duration$ UntilEndOfTurn"),
        WATCH.replace(
            "Card.nonCreature+YouCtrl",
            "Card.nonCreature+YouCtrl,Artifact",
        ),
        WATCH.replace("ValidCard$", "ValidActivatingPlayer$ Opponent | ValidCard$"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
