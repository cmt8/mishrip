//! D-1826. The mana value comes from the sacrificed permanent.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, events::Until, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH: &str = "Test Beacon Bear";
const SPELL: &str = "Test Beacon Spark";
const TRIGGER: &str = "Name:Test Beacon Bear\nManaCost:5\nTypes:Creature Bear\nPT:3/5\n\
 T:Mode$ Sacrificed | ValidPlayer$ You | ValidCard$ Creature.Other | TriggerZones$ Battlefield | Execute$ Look | TriggerDescription$ Text.\n\
 SVar:Look:DB$ Dig | DigNum$ Count | ChangeNum$ All | ValidTgts$ Player | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Permit\n\
 SVar:Permit:DB$ Effect | RememberObjects$ RememberedCard | StaticAbilities$ Play | SubAbility$ End | ForgetOnMoved$ Exile | Duration$ UntilYourNextEndStep\n\
 SVar:Play:Mode$ Continuous | MayPlay$ True | MayPlayIgnoreType$ True | Affected$ Card.IsRemembered | AffectedZone$ Exile | Description$ Text.\n\
 A:AB$ Pump | Cost$ Sac<1/Creature.Other/another creature> | Defined$ Self | KW$ Indestructible | ActivationLimit$ 1 | SubAbility$ Rest | SpellDescription$ Text.\n\
 SVar:Rest:DB$ Tap | Defined$ Self\n\
 SVar:End:DB$ Cleanup | ClearRemembered$ True\nSVar:Count:TriggeredCard$CardManaCost\n\
 Oracle:Until your next end step, you may play those cards and mana of any type can be spent to cast those spells.";
const SPARK: &str = "Name:Test Beacon Spark\nManaCost:C U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Banner Fox\nManaCost:1 R\nTypes:Creature Fox\nPT:4/3\nOracle:Text.";
const ASH: &str = "Name:Test Fine Ash\nManaCost:1\nTypes:Enchantment\n\
 R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | ReplaceWith$ Away | Description$ Text.\n\
 SVar:Away:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
const KILL: &str = "Name:Test Banner Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(step: Step, exile: bool, cost: &str) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[TRIGGER, SPARK, &FOX.replace("1 R", cost), ASH, KILL], &[]),
        1826,
    );
    sc.turn(A, step);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(B, Library, &["Island", SPELL]);
    sc.cards(
        A,
        Battlefield,
        &[WATCH, "Test Banner Fox", "Forest", "Forest"],
    );
    sc.card(A, Hand, "Test Banner Fall");
    if exile {
        sc.card(B, Battlefield, "Test Fine Ash");
    }
    Script::new(sc.build())
}
fn sacrifice(s: &mut Script) {
    s.activate(WATCH);
    if s.kind() == ChoiceKind::Sacrifice {
        assert_eq!(s.options().len(), 1);
        s.respond(Response::Pick(vec![0]));
    }
    s.target_player(B);
}
#[test]
fn cr_603_10a_use_last_value_after_replaced_move_and_source_departure() {
    for exile in [false, true] {
        let mut s = scene(Step::PrecombatMain, exile, "1 R");
        let text = rules_text(s.st.card_def(s.find(A, Battlefield, WATCH).unwrap())).join(" ");
        assert!(
            text.contains("mana value") && text.to_lowercase().contains("until your next end step"),
            "{text}"
        );
        sacrifice(&mut s);
        assert!(
            s.find(A, if exile { Exile } else { Graveyard }, "Test Banner Fox")
                .is_some()
        );
        s.cast("Test Banner Fall").target(WATCH).pass_all();
        assert!(
            s.find(A, if exile { Exile } else { Graveyard }, WATCH)
                .is_some()
        );
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.pass_all();
            let card = g.find(B, Exile, SPELL).unwrap();
            let land = g.find(B, Exile, "Island").unwrap();
            assert!(g.events.iter().any(|e|matches!(e,Event::MayPlay{player:A,cards,until:Until::YourNextEndStep,..} if cards.len()==2 && cards.contains(&card) && cards.contains(&land))));
            for p in [A, B] {
                assert_eq!(player_view(&g.st, p).lasting[0].objects.len(), 2);
            }
            assert!(g.can_cast(SPELL));
            assert!(!g.has(|_, o| *o == OptionDesc::PlayLand { card: land }));
            g.pass_all();
            g.pick("play the named land", |_, o| {
                *o == OptionDesc::PlayLand { card: land }
            });
            g.cast(SPELL).pay().pass_all();
            assert_eq!(g.st.player(A).life, 42);
            assert!(g.find(B, Graveyard, SPELL).is_some());
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn during_your_end_step_the_permission_survives_until_the_next_one() {
    let mut s = scene(Step::End, false, "1 R");
    sacrifice(&mut s);
    s.pass_all().pass_all();
    assert!(s.can_cast(SPELL));
    for step in [Step::PrecombatMain, Step::End] {
        for _ in 0..70 {
            if s.kind() == ChoiceKind::DeclareAttackers {
                s.respond(Response::Pick(vec![]));
            } else {
                s.pass();
            }
            if s.st.turn.active == A && s.st.turn.step == step && s.who() == A {
                break;
            }
        }
        assert_eq!((s.st.turn.active, s.st.turn.step), (A, step));
        assert_eq!(s.can_cast(SPELL), step == Step::PrecombatMain);
    }
    assert!(s.find(B, Exile, SPELL).is_some());
}
#[test]
fn no_permission_for_zero_value_or_for_an_unrelated_death() {
    let mut s = scene(Step::PrecombatMain, false, "0");
    sacrifice(&mut s);
    s.pass_all().pass_all();
    assert!(s.st.zones.exile.is_empty());
    assert!(!s.can_cast(SPELL));
    let mut s = scene(Step::PrecombatMain, false, "1 R");
    s.cast("Test Banner Fall")
        .target("Test Banner Fox")
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
}
#[test]
fn no_unrelated_trigger_or_target_reference() {
    for bad in [
        TRIGGER.replace("TriggeredCard$CardManaCost", "Targeted$CardManaCost"),
        TRIGGER.replace(
            "Mode$ Sacrificed | ValidPlayer$ You | ValidCard$ Creature.Other",
            "Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You",
        ),
        TRIGGER.replace(
            "Duration$ UntilYourNextEndStep",
            "Duration$ UntilYourNextTurn",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
