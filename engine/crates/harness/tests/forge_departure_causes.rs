//! D-921. CR 603.2d and 603.10a. Test both halves of an additional-trigger ability.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Response, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const ECHO: &str = "Name:Test Wisp Reader\nManaCost:0\nTypes:Creature Wizard\nPT:1/4\n\
 S:Mode$ CastWithFlash | ValidCard$ Artifact,Card.Legendary | ValidSA$ Spell | Caster$ You | Description$ Text.\n\
 S:Mode$ Panharmonicon | ValidMode$ ChangesZone,ChangesZoneAll | ValidCard$ Permanent.YouCtrl | ValidCause$ Permanent.Legendary,Artifact | Destination$ Battlefield | Description$ Text.\n\
 S:Mode$ Panharmonicon | ValidMode$ ChangesZone,ChangesZoneAll | ValidCard$ Permanent.YouCtrl | ValidCause$ Permanent.Legendary,Artifact | Origin$ Battlefield | Secondary$ True | Description$ Text.\nOracle:Text.";
const WATCH: &str = "Name:Test Wisp Light\nManaCost:0\nTypes:Enchantment\n\
 T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Any | ValidCard$ Creature | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
 SVar:Gain:DB$ GainLife | LifeAmount$ 1\nOracle:Whenever a creature leaves the battlefield, you gain 1 life.";
const GROUP: &str = "Name:Test Wisp Choir\nManaCost:0\nTypes:Enchantment\n\
 T:Mode$ ChangesZoneAll | Origin$ Battlefield | Destination$ Graveyard | ValidCards$ Creature | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
 SVar:Gain:DB$ GainLife | LifeAmount$ 1\nOracle:Whenever one or more creatures die, you gain 1 life.";
const GRAVE: &str = "Name:Test Wisp Rest\nManaCost:0\nTypes:Enchantment\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Graveyard | ValidCard$ Creature.!token+YouOwn | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
 SVar:Gain:DB$ GainLife | LifeAmount$ 1\nOracle:Whenever a creature card is put into your graveyard from anywhere, you gain 1 life.";
const GOLEM: &str =
    "Name:Test Rain Golem\nManaCost:0\nTypes:Artifact Creature Golem\nPT:2/2\nOracle:";
const KING: &str =
    "Name:Test Rain King\nManaCost:0\nTypes:Legendary Creature Human\nPT:2/2\nOracle:";
const BOTH: &str =
    "Name:Test Rain Crown\nManaCost:0\nTypes:Legendary Artifact Creature Golem\nPT:2/2\nOracle:";
const ELF: &str = "Name:Test Rain Elf\nManaCost:0\nTypes:Creature Elf\nPT:2/2\nOracle:";
const BACK: &str = "Name:Test Soft Rain\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Drop\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const STORM: &str = "Name:Test Sudden Storm\nManaCost:0\nTypes:Sorcery\nA:SP$ DestroyAll | ValidCards$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene(echo: &str, watch: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[echo, watch, GOLEM, KING, BOTH, ELF, BACK, KILL, STORM],
            &[],
        ),
        921,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc
}
fn resolve(s: &mut Script) {
    for _ in 0..50 {
        match s.kind() {
            ChoiceKind::Priority if s.st.stack.is_empty() => return,
            ChoiceKind::Priority => s.pass_all(),
            ChoiceKind::OrderTriggers => {
                s.respond(Response::Order((0..s.options().len()).rev().collect()))
            }
            k => panic!("{k:?}"),
        };
    }
    panic!("did not finish resolving")
}
#[test]
fn flash_permission_and_entry_cause_use_independent_alternatives() {
    let enter = WATCH
        .replace(
            "Origin$ Battlefield | Destination$ Any",
            "Origin$ Any | Destination$ Battlefield",
        )
        .replace("leaves the battlefield", "enters");
    for (card, ok) in [
        ("Test Rain Golem", true),
        ("Test Rain King", true),
        ("Test Rain Crown", true),
        ("Test Rain Elf", false),
    ] {
        let mut sc = scene(ECHO, &enter);
        sc.turn(B, Step::PrecombatMain);
        let id = sc.card(A, Battlefield, "Test Wisp Reader");
        sc.card(A, Battlefield, "Test Wisp Light");
        sc.card(A, Hand, card);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert_eq!(text.matches("additional time").count(), 1, "{text}");
        assert!(
            text.contains("artifact spells or legendary spells"),
            "{text}"
        );
        assert!(
            text.contains("entering or leaving the battlefield"),
            "{text}"
        );
        s.pass();
        assert_eq!(s.can_cast(card), ok);
        if ok {
            s.cast(card).pay().pass_all();
            assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
            assert_eq!(s.options().len(), 2);
            resolve(&mut s);
            assert_eq!(s.st.player(A).life, 42);
        }
    }
}
#[test]
fn a_departure_checks_the_permanent_leaving_and_the_trigger_source_separately() {
    for (watcher, card, life) in [
        (A, "Test Rain Golem", 42),
        (A, "Test Rain King", 42),
        (A, "Test Rain Crown", 42),
        (A, "Test Rain Elf", 41),
        (B, "Test Rain Crown", 41),
    ] {
        let mut sc = scene(ECHO, WATCH);
        sc.card(A, Battlefield, "Test Wisp Reader");
        sc.card(watcher, Battlefield, "Test Wisp Light");
        let id = sc.card(B, Battlefield, card);
        sc.card(A, Hand, "Test Soft Rain");
        let mut s = Script::new(sc.build());
        s.cast("Test Soft Rain").target_object(id).pay().pass_all();
        resolve(&mut s);
        assert_eq!(s.st.player(watcher).life, life);
        assert!(s.find(B, Hand, card).is_some());
    }
}
#[test]
fn grouped_deaths_consult_all_departing_permanents_and_add_once_per_ability() {
    let mut sc = scene(ECHO, GROUP);
    sc.cards(A, Battlefield, &["Test Wisp Reader"; 2]);
    sc.card(A, Battlefield, "Test Wisp Choir");
    sc.cards(
        B,
        Battlefield,
        &["Test Rain Elf", "Test Rain Golem", "Test Rain Crown"],
    );
    sc.card(A, Hand, "Test Sudden Storm");
    let mut s = Script::new(sc.build());
    s.cast("Test Sudden Storm")
        .pay()
        .pass_all()
        .keep_graveyard_order();
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    assert_eq!(s.options().len(), 3);
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        resolve(g);
        assert_eq!(g.st.player(A).life, 43);
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn a_graveyard_trigger_from_anywhere_checks_the_static_ability_after_the_move() {
    for (spell, life) in [("Test Drop", 42), ("Test Sudden Storm", 42)] {
        let mut sc = scene(ECHO, GRAVE);
        sc.card(A, Battlefield, "Test Wisp Reader");
        sc.card(A, Battlefield, "Test Wisp Rest");
        let id = sc.card(A, Battlefield, "Test Rain Crown");
        sc.card(A, Hand, spell);
        let mut s = Script::new(sc.build());
        s.cast(spell);
        if spell == "Test Drop" {
            s.target_object(id);
        }
        s.pay().pass_all().keep_graveyard_order();
        resolve(&mut s);
        // Killing one qualifying creature adds a trigger. Killing the
        // reader as well gives two ordinary arrivals, no additional one.
        assert_eq!(s.st.player(A).life, life);
    }
}
#[test]
fn a_standalone_departure_ability_does_not_double_entrants() {
    let echo = ECHO
        .lines()
        .filter(|line| !line.contains("Destination$"))
        .collect::<Vec<_>>()
        .join("\n")
        .replace("Secondary$ True | ", "");
    let enter = WATCH
        .replace(
            "Origin$ Battlefield | Destination$ Any",
            "Origin$ Any | Destination$ Battlefield",
        )
        .replace("leaves the battlefield", "enters");
    let mut sc = scene(&echo, &enter);
    sc.card(A, Battlefield, "Test Wisp Reader");
    sc.card(A, Battlefield, "Test Wisp Light");
    sc.card(A, Hand, "Test Rain Crown");
    let mut s = Script::new(sc.build());
    s.cast("Test Rain Crown").pay();
    resolve(&mut s);
    assert_eq!(s.st.player(A).life, 41);
}
#[test]
fn reject_incompatible_secondary_clauses_and_partial_spell_permissions() {
    for card in [
        ECHO.replacen("Permanent.Legendary,Artifact", "Artifact", 1),
        ECHO.replacen("Permanent.YouCtrl", "Permanent.OppCtrl", 1),
        ECHO.replace("Origin$ Battlefield", "Origin$ Hand"),
        ECHO.replace(
            "Origin$ Battlefield",
            "Origin$ Battlefield | ValidZone$ Stack",
        ),
        ECHO.replace("Artifact,Card.Legendary", "Artifact,Card.Self"),
        ECHO.replace("Artifact,Card.Legendary", "Artifact,Creature.cmcGE2"),
        ECHO.replace("Secondary$ True", "Secondary$ False"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}

#[test]
fn an_ability_on_the_departing_permanent_itself_can_trigger_twice() {
    let echo=ECHO.replace("Types:Creature Wizard","Types:Legendary Creature Wizard").replace("Oracle:Text.", "T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Any | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Gift | TriggerDescription$ Text.\nSVar:Gift:DB$ GainLife | LifeAmount$ 1\nOracle:Text.");
    let mut sc = scene(&echo, WATCH);
    sc.card(A, Battlefield, "Test Wisp Reader");
    sc.card(A, Hand, "Test Soft Rain");
    let mut s = Script::new(sc.build());
    s.cast("Test Soft Rain").target("Test Wisp Reader").pay();
    resolve(&mut s);
    assert_eq!(s.st.player(A).life, 42);
}
