//! D-2178. See docs/rules-notes/d2178-target-controller-sacrifice.md.
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GATE: &str = "Test Brass Gate";
const OX: &str = "Test Clockwork Ox";
const TOOL: &str = "Test Brass Hammer";
const SAC: &str = "Name:Test Brass Gate\nManaCost:3\nTypes:Artifact\n\
 A:AB$ SacrificeAll | Cost$ T | Defined$ Targeted | ValidTgts$ Creature.Artifact | SubAbility$ Fetch | SpellDescription$ Text.\n\
 SVar:Fetch:DB$ ChangeZone | Optional$ True | Origin$ Library | Destination$ Battlefield | ChangeType$ Artifact.nonCreature | DefinedPlayer$ TargetedController | ShuffleNonMandatory$ True\nOracle:Text.";
fn start(protected: bool) -> Script {
    let safe = if protected {
        "S:Mode$ CantSacrifice | ValidCard$ Card.Self | Secondary$ True | Description$ Text.\n"
    } else {
        ""
    };
    let ox =
        format!("Name:{OX}\nManaCost:2\nTypes:Artifact Creature Ox\nPT:1/3\n{safe}Oracle:Text.");
    let tool = format!("Name:{TOOL}\nManaCost:1\nTypes:Artifact\nOracle:");
    let take = "Name:Test Brass Lure\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let destroy = "Name:Test Brass Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SAC, &ox, &tool, take, destroy], &[]),
        2178,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 6);
        sc.card(p, Library, TOOL);
        sc.card(p, Library, OX);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, GATE);
    sc.card(B, Battlefield, OX);
    sc.cards(A, Hand, &["Test Brass Lure", "Test Brass Break"]);
    let mut s = Script::new(sc.build());
    s.activate(GATE).target(OX).pay();
    s
}
fn shuffled(s: &Script, who: PlayerId) -> usize {
    s.count(|e| matches!(e, Event::Shuffled {player} if *player==who))
}
#[test]
fn cr_608_2h_current_controller_decides_even_after_a_sacrifice() {
    for take in [true, false] {
        let mut s = start(false);
        let who = if take {
            s.cast("Test Brass Lure").target(OX).pay().pass_all();
            A
        } else {
            B
        };
        s.pass_all();
        assert!(s.find(B, Graveyard, OX).is_some());
        assert_eq!((s.who(), s.kind()), (who, ChoiceKind::MayAbility));
        s.pick("search", |_, o| matches!(o, OptionDesc::Accept));
        assert_eq!((s.who(), s.kind()), (who, ChoiceKind::SearchLibrary));
        s.respond(Response::Pick(vec![0]));
        assert!(s.find(who, Battlefield, TOOL).is_some());
        assert_eq!(shuffled(&s, who), 1);
    }
}
#[test]
fn cr_608_2b_failed_sacrifice_still_offers_search_but_illegal_target_does_not() {
    let mut s = start(true);
    s.pass_all();
    assert!(s.find(B, Battlefield, OX).is_some());
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::MayAbility));
    s.pick("decline", |_, o| matches!(o, OptionDesc::Decline));
    assert_eq!(shuffled(&s, B), 0);
    let mut s = start(false);
    s.cast("Test Brass Break")
        .target(OX)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert_eq!(shuffled(&s, B), 0);
}
#[test]
fn ambiguous_sacrifice_sets_remain_blocked() {
    for field in [
        "TargetMax$ 2",
        "Controller$ You",
        "ValidCards$ Creature",
        "TgtZone$ Graveyard",
    ] {
        assert!(
            !forge_test_blockers(&SAC.replace("Cost$ T |", &format!("Cost$ T | {field} |")))
                .is_empty(),
            "{field}"
        );
    }
}

#[test]
fn cr_608_2h_later_instructions_can_use_the_sacrificed_permanents_power() {
    let ox = "Name:Test Clockwork Ox\nManaCost:3\nTypes:Artifact Creature Ox\nPT:3/3\nOracle:";
    let fox = "Name:Test Brass Fox\nManaCost:no cost\nTypes:Creature Fox\nPT:1/1\nOracle:";
    let spell = "Name:Test Brass Exchange\nManaCost:0\nTypes:Instant\n\
 A:SP$ SacrificeAll | Defined$ Targeted | ValidTgts$ Creature | SubAbility$ Give | SpellDescription$ Text.\n\
 SVar:Give:DB$ Token | TokenAmount$ Count | TokenScript$ test_brass_fox | TokenOwner$ TargetedController\n\
 SVar:Count:Targeted$CardPower\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[ox, spell], &[("test_brass_fox", fox)]),
        2178,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(B, Battlefield, OX);
    let id = sc.card(A, Hand, "Test Brass Exchange");
    let mut s = Script::new(sc.build());
    let text = card_model::describe::rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("The controller of target creature sacrifices it"),
        "{text}"
    );
    s.cast("Test Brass Exchange").target(OX).pass_all();
    assert!(s.find(B, Graveyard, OX).is_some());
    assert_eq!(
        s.st.zones
            .battlefield
            .iter()
            .filter(|id| s.name(**id) == "Test Brass Fox" && s.st.object(**id).owner == B)
            .count(),
        3
    );
}
