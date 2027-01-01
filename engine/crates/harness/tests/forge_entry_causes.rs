//! D-832. CR 401.5, 603.2d. Invented cards for overlapping entry causes.
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const ECHO: &str = "Name:Test Nest Keeper\nManaCost:2\nTypes:Enchantment\n\
S:Mode$ Continuous | Affected$ Card.TopLibrary+YouCtrl | AffectedZone$ Library | MayLookAt$ You | Description$ Text.\n\
S:Mode$ Continuous | Affected$ Card.TopLibrary+YouCtrl+Bird,Card.TopLibrary+YouCtrl+Land | AffectedZone$ Library | MayPlay$ True | Description$ Text.\n\
S:Mode$ Panharmonicon | ValidMode$ ChangesZone,ChangesZoneAll | ValidCard$ Permanent.YouCtrl | ValidCause$ Land.YouCtrl,Bird.YouCtrl | Destination$ Battlefield | Description$ Text.\n\
Oracle:You may look at the top card of your library any time.\\nYou may play lands and cast Bird spells from the top of your library.\\nIf a Bird or land you control entering the battlefield causes a triggered ability of a permanent you control to trigger, that ability triggers an additional time.";
const WATCH: &str = "Name:Test Nest Watch\nManaCost:1\nTypes:Artifact\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Permanent | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
SVar:Gain:DB$ GainLife | LifeAmount$ 1\nOracle:Whenever a permanent enters, you gain 1 life.";
const FOWL: &str = "Name:Test Grey Gull\nManaCost:0\nTypes:Creature Bird\nPT:1/1\nOracle:";
const BOTH: &str =
    "Name:Test Gull Rock\nManaCost:no cost\nTypes:Land Creature Bird\nPT:0/2\nOracle:";
const FISH: &str = "Name:Test Sand Fish\nManaCost:0\nTypes:Creature Fish\nPT:0/1\nOracle:";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[ECHO, WATCH, FOWL, BOTH, FISH], &[]),
        832,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Nest Keeper");
    sc
}
#[test]
fn cr_603_2d_the_same_object_matching_both_branches_adds_only_one_trigger() {
    for (top, land) in [
        ("Test Grey Gull", false),
        ("Island", true),
        ("Test Gull Rock", true),
    ] {
        let mut sc = scene();
        sc.card(A, Battlefield, "Test Nest Watch");
        let id = sc.card(A, Library, top);
        let mut s = Script::new(sc.build());
        assert_eq!(
            player_view(&s.st, A).players[0]
                .library_top
                .as_ref()
                .unwrap()
                .id,
            id
        );
        assert!(player_view(&s.st, B).players[0].library_top.is_none());
        if land {
            s.pick(
                "play land",
                |_, o| matches!(o,OptionDesc::PlayLand{card} if *card==id),
            );
        } else {
            s.cast(top).pay().pass_all();
        }
        assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
        assert_eq!(s.options().len(), 2);
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.respond(Response::Order(vec![1, 0])).pass_all().pass_all();
            assert_eq!(g.st.player(A).life, 22);
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn cr_401_5_top_card_and_both_controller_restrictions_are_independent() {
    for (caster, watcher, spell) in [
        (B, A, "Test Grey Gull"),
        (A, B, "Test Grey Gull"),
        (A, A, "Test Sand Fish"),
    ] {
        let mut sc = scene();
        sc.turn(caster, Step::PrecombatMain);
        sc.card(watcher, Battlefield, "Test Nest Watch");
        sc.card(A, Library, "Test Sand Fish");
        let s = Script::new(sc.build());
        assert!(!s.can_cast("Test Sand Fish"));
        let mut sc = scene();
        sc.turn(caster, Step::PrecombatMain);
        sc.card(watcher, Battlefield, "Test Nest Watch");
        sc.card(caster, Hand, spell);
        let mut s = Script::new(sc.build());
        s.cast(spell).pay().pass_all();
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.st.player(watcher).life, 21);
    }
}
#[test]
fn an_unsupported_alternative_does_not_collapse_to_the_other_one() {
    for bad in [
        ECHO.replace("Bird.YouCtrl", "Bird.YouCtrl+UnknownTest"),
        ECHO.replace("Bird.YouCtrl", "Card.Self"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
