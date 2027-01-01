//! D-2427. Actual payment determines who chooses for each player.
use card_model::CardType;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const VERDICT: &str = "Name:Test Divided Verdict\nManaCost:2\nTypes:Sorcery\n\
    A:SP$ RepeatEach | ConditionManaSpent$ G U | RepeatPlayers$ Player | RepeatSubAbility$ YouPick | SubAbility$ Individual | SpellDescription$ Text.\n\
    SVar:YouPick:DB$ ChooseCard | Defined$ You | Choices$ Permanent.nonLand | ChooseEach$ Artifact & Creature | ControlledByPlayer$ Remembered | Reveal$ True | RememberChosen$ True | Mandatory$ True\n\
    SVar:Individual:DB$ ChooseCard | ConditionManaNotSpent$ G U | Defined$ Player | Choices$ Permanent.nonLand | ChooseEach$ Artifact & Creature | ControlledByPlayer$ Chooser | Reveal$ True | Mandatory$ True | RememberChosen$ True | SubAbility$ Rest\n\
    SVar:Rest:DB$ SacrificeAll | ValidCards$ Permanent.nonLand+!IsRemembered | SubAbility$ Clean\n\
    SVar:Clean:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const ECHO: &str = "Name:Test Divided Echo\nManaCost:0\nTypes:Instant\n\
    A:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const GOLEM: &str =
    "Name:Test Divided Golem\nManaCost:0\nTypes:Artifact Creature Golem\nPT:2/2\nOracle:Text.";
const BEAR: &str = "Name:Test Divided Bear\nManaCost:0\nTypes:Creature Bear\nPT:2/2\nOracle:Text.";
const RELIC: &str = "Name:Test Divided Relic\nManaCost:0\nTypes:Artifact\nOracle:Text.";
const MINE: &str = "Name:Test Divided Mine\nManaCost:no cost\nTypes:Artifact Land\nOracle:Text.";

fn game(lands: [&str; 2]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[VERDICT, ECHO, GOLEM, BEAR, RELIC, MINE], &[]),
        2427,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &lands);
    sc.cards(A, Hand, &["Test Divided Verdict", "Test Divided Echo"]);
    sc
}

fn keep(s: &mut Script, who: PlayerId, controller: PlayerId, kind: CardType, id: ObjectId) {
    assert_eq!(s.who(), who);
    assert_eq!(s.kind(), ChoiceKind::KeepPermanent { controller, kind });
    s.pick("keep", |_, o| *o == OptionDesc::Card { card: id });
}

// CR 601.2h, 608.2c. Both colors can be spent toward a generic cost.
// With either missing, each chooser knows the earlier choices.
#[test]
fn only_the_full_payment_lets_the_caster_choose_for_everyone() {
    for (lands, paid) in [
        (["Forest", "Island"], true),
        (["Forest", "Forest"], false),
        (["Swamp", "Island"], false),
        (["Plains", "Swamp"], false),
    ] {
        let mut sc = game(lands);
        let ours = sc.card(A, Battlefield, "Test Divided Bear");
        let golem = sc.card(B, Battlefield, "Test Divided Golem");
        let relic = sc.card(B, Battlefield, "Test Divided Relic");
        let bear = sc.card(B, Battlefield, "Test Divided Bear");
        let mine = sc.card(B, Battlefield, "Test Divided Mine");
        let other = sc.card(C, Battlefield, "Test Divided Bear");
        let last = sc.card(C, Battlefield, "Test Divided Bear");
        let mut s = Script::new(sc.build());
        s.cast("Test Divided Verdict").pay().pass_all();
        let chooser = if paid { A } else { B };
        assert_eq!(
            player_view(&s.st, chooser).public_choices,
            [(A, vec![ours])]
        );
        assert_eq!(s.options().len(), 2);
        assert!(!s.options().contains(&OptionDesc::Card { card: mine }));
        keep(&mut s, chooser, B, CardType::Artifact, golem);
        keep(&mut s, chooser, B, CardType::Creature, golem);
        let earlier = if paid {
            vec![(A, vec![ours, golem])]
        } else {
            vec![(A, vec![ours]), (B, vec![golem])]
        };
        assert_eq!(player_view(&s.st, C).public_choices, earlier);
        assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 0);
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        for game in [&mut s, &mut loaded] {
            keep(game, if paid { A } else { C }, C, CardType::Creature, other);
            game.keep_graveyard_order();
            for id in [ours, golem, mine, other] {
                assert!(game.st.objects.contains_key(&id));
            }
            for id in [bear, relic, last] {
                assert!(!game.st.objects.contains_key(&id));
            }
            assert_eq!(game.count(|e| matches!(e, Event::Sacrificed { .. })), 3);
        }
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    }
}

// CR 707.10. The copy has no payment. It can preserve two creatures
// (one also an artifact) so the paid original still has a choice.
#[test]
fn unpaid_copy_and_paid_original_have_different_choosers() {
    let mut sc = game(["Island", "Forest"]);
    let golem = sc.card(B, Battlefield, "Test Divided Golem");
    let bear = sc.card(B, Battlefield, "Test Divided Bear");
    let mut s = Script::new(sc.build());
    s.cast("Test Divided Verdict")
        .pay()
        .cast("Test Divided Echo")
        .target("Test Divided Verdict")
        .pass_all()
        .pass_all();
    keep(&mut s, B, B, CardType::Creature, bear);
    assert!(s.st.objects.contains_key(&golem));
    assert!(s.st.objects.contains_key(&bear));
    s.pass_all();
    keep(&mut s, A, B, CardType::Creature, golem);
    assert!(s.st.objects.contains_key(&golem));
    assert!(!s.st.objects.contains_key(&bear));
}

#[test]
fn mismatched_tests_choices_and_cleanup_remain_blocked() {
    for bad in [
        VERDICT.replace("ManaNotSpent$ G U", "ManaNotSpent$ G R"),
        VERDICT.replace("ManaNotSpent$ G U", "ManaSpent$ G U"),
        VERDICT.replacen("Artifact & Creature", "Artifact & Enchantment", 1),
        VERDICT.replacen("Permanent.nonLand", "Permanent", 1),
        VERDICT.replace(
            "ControlledByPlayer$ Chooser",
            "ControlledByPlayer$ Remembered",
        ),
        VERDICT.replace("!IsRemembered", "nonChosenCard"),
        VERDICT.replace("ClearRemembered$ True", "ClearChosenCard$ True"),
        VERDICT.replace("G U", "U U"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
