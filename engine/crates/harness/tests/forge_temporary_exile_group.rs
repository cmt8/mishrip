//! D-1293. One public selection, one exile duration per object.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Cloud Marshal";
const HOST:&str="Name:Test Cloud Marshal
ManaCost:0
Types:Creature Human
PT:3/3
K:Flash
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Away | TriggerDescription$ Text.
SVar:Away:DB$ ChangeZone | Origin$ Battlefield | Destination$ Exile | Hidden$ True | ChangeType$ Permanent.Other+nonLand+YouCtrl | ChangeNum$ N | RememberLKI$ True | SelectPrompt$ Choose | Duration$ UntilHostLeavesPlay | SubAbility$ Make
SVar:Make:DB$ Token | TokenAmount$ X | TokenScript$ w_1_1_test_guard | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
SVar:X:Remembered$Amount
SVar:N:Count$Valid Permanent.Other+nonLand+YouCtrl
Oracle:Text.";
const WING:&str="Name:Test Dawn Guide
ManaCost:0
Types:Creature Angel
PT:2/3
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Away | TriggerDescription$ Text.
SVar:Away:DB$ ChangeZone | Origin$ Battlefield | Destination$ Exile | Hidden$ True | ChangeType$ Creature.nonAngel+YouCtrl | ChangeNum$ N | Duration$ UntilHostLeavesPlay
SVar:N:Count$Valid Creature.nonAngel+YouCtrl
Oracle:Text.";
const GUARD: (&str, &str) = (
    "w_1_1_test_guard",
    "Name:Test Guard\nManaCost:no cost\nColors:white\nTypes:Creature Soldier\nPT:1/1\nOracle:",
);
const FOX: &str =
    "Name:Test Ice Fox\nManaCost:2\nTypes:Creature Fox\nPT:2/2\nK:Shroud\nOracle:Shroud";
const RING: &str = "Name:Test Green Ring\nManaCost:1\nTypes:Artifact\nOracle:";
const KILL: &str = "Name:Test Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Keep\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const MAKE: &str = "Name:Test Recruit\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ w_1_1_test_guard | SpellDescription$ Text.\nOracle:Text.";
const FIRST: &str = "Test Lunar Gate";
const SECOND: &str = "Test Lunar Herald";
const BOTH: &str = "Test Joined Being";
const GATE: &str = "Name:Test Lunar Gate\nManaCost:2 W\nTypes:Creature Angel\nPT:2/3\n\
T:Mode$ Phase | Phase$ End of Turn | IsPresent$ Card.Self+YouCtrl+YouOwn | IsPresent2$ Creature.YouCtrl+YouOwn+namedTest Lunar Herald | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Pair | TriggerDescription$ Text.\n\
SVar:Pair:DB$ Meld | Primary$ Test Lunar Gate | Secondary$ Test Lunar Herald | Name$ Test Joined Being\n\
MeldPair:Test Lunar Herald\nAlternateMode:Meld\nOracle:Text.\nALTERNATE\n\
Name:Test Joined Being\nManaCost:no cost\nTypes:Creature Angel\nPT:9/9\nK:Flying\nK:Haste\nOracle:Flying, haste";
const MATE: &str = "Name:Test Lunar Herald\nManaCost:1 W\nTypes:Creature Angel\nPT:2/2\nMeldPair:Test Lunar Gate\nAlternateMode:Meld\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[HOST, WING, FOX, RING, KILL, TAKE, MAKE, GATE, MATE],
            &[GUARD],
        ),
        1293,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(A, Hand, &[NAME, "Test Fall"]);
    sc
}
fn tokens(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|id| s.st.object(*id).is_token)
        .collect()
}
fn remove(s: &mut Script) {
    let host = s.find(A, Battlefield, NAME).unwrap();
    s.cast("Test Fall").target_object(host).pass_all();
}
#[test]
fn exile_uses_control_not_ownership_counts_tokens_and_returns_only_cards_to_owners() {
    let mut sc = scene();
    let fox = sc.card(A, Battlefield, "Test Ice Fox");
    let ring = sc.card(B, Battlefield, "Test Green Ring");
    sc.card(A, Battlefield, "Forest");
    sc.card(B, Battlefield, "Test Ice Fox");
    sc.cards(A, Hand, &["Test Keep", "Test Recruit"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Keep")
        .target_object(ring)
        .pass_all()
        .cast("Test Recruit")
        .pass_all();
    let guard = tokens(&s)[0];
    s.cast(NAME).pass_all().pass_all();
    let host = s.find(A, Battlefield, NAME).unwrap();
    let text = rules_text(s.st.card_def(host)).join(" ");
    assert!(
        text.contains("other nonland permanents you control until")
            && text.contains("for each permanent exiled this way"),
        "{text}"
    );
    assert_eq!(s.options().len(), 3);
    for card in [fox, ring, guard] {
        assert!(s.options().contains(&OptionDesc::Card { card }));
    }
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        let mark = g.events.len();
        g.respond(Response::Pick(vec![2, 0, 1]));
        assert_eq!(g.st.zones.exile.len(), 2);
        for &id in &g.st.zones.exile {
            assert_eq!(g.st.object(id).exiled_until, Some(host));
        }
        assert_eq!(tokens(g).len(), 3);
        assert!(!g.st.objects.contains_key(&guard));
        assert_eq!(
            g.events[mark..]
                .iter()
                .filter(|e| matches!(e, Event::TokenCreated { controller: A, .. }))
                .count(),
            3
        );
        remove(g);
        assert!(g.st.zones.exile.is_empty());
        let r = g.find(B, Battlefield, "Test Green Ring").unwrap();
        assert_ne!(r, ring);
        assert_eq!(chars(&g.st, r).controller, B);
        assert!(g.find(A, Battlefield, "Test Ice Fox").is_some());
        assert_eq!(tokens(g).len(), 3);
        g.st.check_invariants().unwrap();
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn an_empty_choice_or_an_absent_source_never_exiles_or_creates_tokens() {
    for kill in [false, true] {
        let mut sc = scene();
        let fox = sc.card(A, Battlefield, "Test Ice Fox");
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all();
        if kill {
            remove(&mut s);
        }
        s.pass_all();
        if !kill {
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.find(A, Battlefield, "Test Ice Fox"), Some(fox));
        assert!(tokens(&s).is_empty() && s.st.zones.exile.is_empty());
    }
}
#[test]
fn a_non_angel_group_can_be_exiled_without_a_token_reward() {
    let mut sc = scene();
    let fox = sc.card(A, Battlefield, "Test Ice Fox");
    sc.card(A, Battlefield, "Test Green Ring");
    let id = sc.card(A, Battlefield, "Test Dawn Guide");
    sc.card(A, Hand, "Test Dawn Guide");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("you may exile any number of non-Angel creatures you control"),
        "{text}"
    );
    s.cast("Test Dawn Guide").pass_all().pass_all();
    assert_eq!(s.options(), [OptionDesc::Card { card: fox }]);
    s.respond(Response::Pick(vec![0]));
    assert!(tokens(&s).is_empty());
    assert!(s.find(A, Exile, "Test Ice Fox").is_some());
}
#[test]
fn two_melded_cards_are_one_permanent_for_the_reward_but_both_return() {
    let mut sc = scene();
    sc.turn(A, Step::PostcombatMain);
    sc.card(A, Battlefield, FIRST);
    sc.card(A, Battlefield, SECOND);
    let mut s = Script::new(sc.build());
    s.pass_all().pass_all();
    let id = s.find(A, Battlefield, BOTH).unwrap();
    s.cast(NAME).pass_all().pass_all();
    assert_eq!(s.options(), [OptionDesc::Card { card: id }]);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(
        s.kind(),
        ChoiceKind::OrderMeld {
            object: id,
            zone: Exile
        }
    );
    s.respond(Response::Order(vec![0, 1]));
    assert_eq!(tokens(&s).len(), 1);
    assert_eq!(s.st.zones.exile.len(), 2);
    remove(&mut s);
    assert!(s.find(A, Battlefield, FIRST).is_some());
    assert!(s.find(A, Battlefield, SECOND).is_some());
    s.st.check_invariants().unwrap();
}
#[test]
fn reject_a_mismatched_group_duration_or_token_count() {
    for bad in [
        HOST.replace(
            "Count$Valid Permanent.Other+nonLand+YouCtrl",
            "Count$Valid Permanent",
        ),
        HOST.replace("Remembered$Amount", "Count$LifeTotal"),
        HOST.replace("RememberLKI$ True", "RememberLKI$ False"),
        HOST.replace(
            "Duration$ UntilHostLeavesPlay",
            "Duration$ UntilHostLeavesPlay | Tapped$ True",
        ),
        HOST.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        WING.replace("Creature.nonAngel+YouCtrl", "Creature.nonAngel+OppCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
