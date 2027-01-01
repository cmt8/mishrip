//! D-2364. See docs/rules-notes/d2364-random-graveyard-copy.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Mist Scribe";
const SCRIBE: &str = "Name:Test Mist Scribe\nManaCost:0\nTypes:Creature Devil\nPT:2/3\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Pick | TriggerDescription$ Text.\n\
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | Execute$ Pick | TriggerZones$ Battlefield | Secondary$ True | TriggerDescription$ Text.\n\
SVar:Pick:DB$ ChoosePlayer | Defined$ You | Choices$ Player | Random$ True | SubAbility$ Move\n\
SVar:Move:DB$ ChangeZone | Origin$ Graveyard | Destination$ Exile | DefinedPlayer$ ChosenPlayer | Mandatory$ True | ChangeType$ Instant,Sorcery | ChangeNum$ 1 | Hidden$ True | Chooser$ ChosenPlayer | RememberChanged$ True | SubAbility$ Cast\n\
SVar:Cast:DB$ Play | Valid$ Card.IsRemembered+ExiledWithSource | ValidSA$ Spell | ValidZone$ Exile | Amount$ All | WithoutManaCost$ True | Optional$ True | CopyCard$ True | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True | ClearChosenPlayer$ True\nOracle:Text.";
const DART: &str = "Name:Test Mist Dart\nManaCost:4 R\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Player | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const AID: &str = "Name:Test Mist Aid\nManaCost:3 W\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
const FADE: &str = "Name:Test Mist Fade\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scenario(seed: u64) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SCRIBE, DART, AID, FADE], &[]),
        seed,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn enter(mut sc: Scenario) -> Script {
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(
        s.count(|e| matches!(e, Event::RandomPlayerChosen { .. })),
        0
    );
    s
}
fn picked(s: &Script) -> PlayerId {
    assert_eq!(
        s.count(|e| matches!(e, Event::RandomPlayerChosen { .. })),
        1
    );
    s.events
        .iter()
        .find_map(|e| match e {
            Event::RandomPlayerChosen { chooser: A, player } => Some(*player),
            _ => None,
        })
        .unwrap()
}
#[test]
fn random_seat_chooses_its_card_but_the_trigger_controller_casts_the_copy() {
    let mut seen = [false; 3];
    for seed in 1..=32 {
        let mut sc = scenario(seed);
        for p in [A, B, C] {
            sc.cards(
                p,
                Graveyard,
                &["Test Mist Dart", "Test Mist Aid", "Forest", NAME],
            );
        }
        let mut s = enter(sc);
        let words = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
        assert!(
            words.contains("at random") && words.contains("cast the copy"),
            "{words}"
        );
        s.pass_all();
        let p = picked(&s);
        seen[p.0 as usize] = true;
        assert_eq!((s.who(), s.kind()), (p, ChoiceKind::ChooseCards));
        assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
        let dart = s.find(p, Graveyard, "Test Mist Dart").unwrap();
        let aid = s.find(p, Graveyard, "Test Mist Aid").unwrap();
        assert_eq!(
            s.options(),
            [
                OptionDesc::Card { card: dart },
                OptionDesc::Card { card: aid }
            ]
        );
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.pick("dart", |_, o| *o == OptionDesc::Card { card: dart });
            assert!(matches!(g.kind(), ChoiceKind::PlayNow { free: true, .. }));
            assert_eq!(g.who(), A);
            assert!(
                matches!(g.options(),[OptionDesc::Card{card}] if g.st.object(*card).spell_copy)
            );
            g.respond(Response::Pick(vec![0])).target_player(C);
            assert_eq!(g.st.stack.len(), 1);
            assert_eq!(g.st.stack[0].controller, A);
            assert_eq!(g.st.zones.exile.len(), 1);
            assert!(g.find(p, Exile, "Test Mist Dart").is_some());
            assert!(g.st.still_there(aid));
            g.pass_all();
            assert_eq!(g.st.player(C).life, 37);
            assert_eq!(g.st.zones.exile.len(), 1);
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
        if seen.iter().all(|b| *b) {
            break;
        }
    }
    assert_eq!(seen, [true; 3]);
}
#[test]
fn a_miss_never_rerolls_or_copies_an_older_exile() {
    let mut saw_miss = false;
    for seed in 1..=12 {
        let mut sc = scenario(seed);
        sc.card(A, Exile, "Test Mist Dart");
        let card = sc.card(B, Graveyard, "Test Mist Aid");
        let mut s = enter(sc);
        s.pass_all();
        if picked(&s) == B {
            continue;
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.count(|e| matches!(e, Event::CopiedInExile { .. })), 0);
        assert!(s.st.still_there(card));
        saw_miss = true;
        break;
    }
    assert!(saw_miss);
}
#[test]
fn upkeep_still_resolves_after_source_removal_and_the_copy_can_be_declined() {
    let mut sc = scenario(2364);
    sc.turn(C, Step::End);
    let source = sc.card(A, Battlefield, NAME);
    sc.card(A, Hand, "Test Mist Fade");
    for p in [A, B, C] {
        sc.card(p, Graveyard, "Test Mist Aid");
    }
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::Upkeep);
    s.cast("Test Mist Fade")
        .target_object(source)
        .pass_all()
        .pass_all();
    let p = picked(&s);
    if p == A {
        s.pick(
            "aid",
            |g, o| matches!(o,OptionDesc::Card{card} if g.name(*card)=="Test Mist Aid"),
        );
    }
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    s.respond(Response::Pick(vec![]));
    assert_eq!(s.st.zones.exile.len(), 1);
    assert!(s.find(p, Exile, "Test Mist Aid").is_some());
    assert!(s.st.stack.is_empty());
}
#[test]
fn reject_mismatched_chooser_move_or_copy() {
    for bad in [
        SCRIBE.replace("Chooser$ ChosenPlayer", "Chooser$ You"),
        SCRIBE.replace("Mandatory$ True", "Mandatory$ False"),
        SCRIBE.replace("Random$ True", "Random$ False"),
        SCRIBE.replace("ChangeNum$ 1", "ChangeNum$ 2"),
        SCRIBE.replace("CopyCard$ True", "CopyCard$ False"),
        SCRIBE.replace("ClearChosenPlayer$ True", "ClearChosenPlayer$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
