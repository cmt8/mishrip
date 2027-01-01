//! D-590. See docs/rules-notes/d590-exile-and-search.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::controller_of,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const RIDER: &str = "Test Hearth Rider";
const LINK: &str = "Name:Test Hearth Rider\nManaCost:3\nTypes:Creature Knight\nPT:2/2\n\
 T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ Away | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Away:DB$ ChangeZone | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | ValidTgts$ Creature.YouOwn | TargetMin$ 0 | TargetMax$ 1 | TgtPrompt$ Select creature | SubAbility$ Find\n\
 SVar:Find:DB$ ChangeZone | Origin$ Library | Destination$ Library | ChangeType$ Land.Basic | ChangeTypeDesc$ basic land | RememberChanged$ True | SubAbility$ Return\n\
 SVar:Return:DB$ ChangeZone | Defined$ Remembered | Origin$ All | Destination$ Battlefield | GainControl$ True | SubAbility$ End\n\
 SVar:End:DB$ Cleanup | ClearRemembered$ True\n\
 Oracle:Whenever Test Hearth Rider deals combat damage to a player, exile up to one target creature you own, then search your library for a basic land card. Put both cards onto the battlefield under your control, then shuffle.";
const WATCH: &str = "Name:Test Hearth Watch\nManaCost:1\nTypes:Artifact\n\
 T:Mode$ ChangesZoneAll | ValidCards$ Permanent | Destination$ Battlefield | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
 SVar:Gain:DB$ GainLife | LifeAmount$ 3\nOracle:Whenever one or more permanents enter, gain 3 life.";
const KILL: &str = "Name:Test Hearth Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Hearth Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/2\nOracle:";
const TAKE: &str = "Name:Test Hearth Loan\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn attack(take: bool, empty: bool) -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LINK, WATCH, KILL, FOX, TAKE], &[]),
        590,
    );
    sc.turn(A, Step::BeginningOfCombat);
    sc.library(B, "Forest", 9);
    sc.library(A, "Test Hearth Fox", 3);
    if !empty {
        sc.card(A, Library, "Forest");
    }
    let who = sc.card(A, Battlefield, RIDER);
    let fox = sc.card(A, Battlefield, "Test Hearth Fox");
    sc.card(A, Battlefield, "Test Hearth Watch");
    sc.cards(B, Hand, &["Test Hearth Fall", "Test Hearth Loan"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(who)).join(" ");
    assert!(
        text.contains("up to one target creature you own")
            && text.contains("both cards")
            && text.contains("then shuffle"),
        "{text}"
    );
    if take {
        s.pass()
            .cast("Test Hearth Loan")
            .target_object(fox)
            .pass_all();
    }
    s.pass_all().pick(
        "attack",
        |_, o| matches!(o,OptionDesc::Attack{attacker,defender:B} if *attacker==who),
    );
    for _ in 0..12 {
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            ChoiceKind::ChooseTargets { .. } => return (s, who, fox),
            other => panic!("{other:?}"),
        };
    }
    panic!("no damage trigger");
}
#[test]
fn choose_zero_or_one_target_and_zero_or_one_matching_card() {
    for (target, find) in [(true, true), (true, false), (false, true), (false, false)] {
        let (mut s, who, _) = attack(false, false);
        if target {
            s.target_object(who);
        } else {
            s.respond(Response::Pick(vec![]));
        }
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
        assert_eq!(s.options().len(), 1);
        assert_eq!(s.find(A, Exile, RIDER).is_some(), target);
        assert!(player_view(&s.st, B).revealed.is_empty());
        assert!(player_view(&s.st, B).decision.is_none());
        assert_eq!(player_view(&s.st, A).revealed.len(), 4);
        let n = s.events.len();
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut loaded] {
            g.respond(Response::Pick(if find { vec![0] } else { vec![] }));
            let back = g.find(A, Battlefield, RIDER).unwrap();
            assert_eq!(back != who, target);
            assert_eq!(g.find(A, Battlefield, "Forest").is_some(), find);
            assert_eq!(g.st.stack.len(), usize::from(target || find));
            assert!(player_view(&g.st, A).revealed.is_empty());
        }
        assert_eq!(&s.events[n..], loaded.events);
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
        let searches = s.count(|e| matches!(e, Event::SearchedLibrary { player: A }));
        assert_eq!(searches, 1);
        assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
        let moves = s
            .events
            .iter()
            .filter_map(|e| match e {
                Event::ZoneChange {
                    to: Battlefield, ..
                } => Some("enter"),
                Event::Shuffled { player: A } => Some("shuffle"),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(moves.last(), Some(&"shuffle"));
        assert_eq!(moves.len(), usize::from(target) + usize::from(find) + 1);
    }
}
#[test]
fn ownership_allows_a_stolen_creature_and_no_match_still_shuffles() {
    let (mut s, _, fox) = attack(true, true);
    assert_eq!(controller_of(&s.st, fox), B);
    s.target_object(fox).pass_all();
    if s.kind() == ChoiceKind::SearchLibrary {
        s.respond(Response::Pick(vec![]));
    }
    let back = s.find(A, Battlefield, "Test Hearth Fox").unwrap();
    assert_ne!(back, fox);
    assert_eq!(controller_of(&s.st, back), A);
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
    assert_eq!(
        s.count(|e| matches!(e, Event::SearchedLibrary { player: A })),
        1
    );
}
#[test]
fn losing_the_only_chosen_target_prevents_the_search() {
    let (mut s, _, fox) = attack(false, false);
    s.target_object(fox)
        .pass()
        .cast("Test Hearth Fall")
        .target_object(fox)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Hearth Fox").is_some());
    assert_eq!(
        s.count(|e| matches!(e, Event::Shuffled { .. } | Event::SearchedLibrary { .. })),
        0
    );
}
#[test]
fn reject_unlinked_or_different_searches() {
    for bad in [
        LINK.replace("Creature.YouOwn", "Creature.YouCtrl"),
        LINK.replace("TargetMax$ 1", "TargetMax$ 2"),
        LINK.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        LINK.replace("Origin$ All", "Origin$ Exile"),
        LINK.replace("GainControl$ True", "GainControl$ False"),
        LINK.replace("Land.Basic", "Card"),
        LINK.replace(
            "ChangeType$ Land.Basic",
            "Shuffle$ False | ChangeType$ Land.Basic",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
