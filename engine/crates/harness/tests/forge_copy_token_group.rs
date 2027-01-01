//! D-596. See docs/rules-notes/d596-copy-token-group.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Reef Mayor";
const MAYOR: &str = "Name:Test Reef Mayor\nManaCost:2\nTypes:Creature Human\nPT:2/4\n\
 T:Mode$ ChangesZoneAll | ValidCards$ Card.token+OppCtrl | Origin$ Any | Destination$ Battlefield | TriggerZones$ Battlefield | ActivationLimit$ 1 | Execute$ Mimic | TriggerDescription$ Text.\n\
 SVar:Mimic:DB$ CopyPermanent | Defined$ TriggeredCards | TokenTapped$ True\n\
 T:Mode$ ChangesZoneAll | ValidCards$ Card.token+YouCtrl | Origin$ Any | Destination$ Battlefield | TriggerZones$ Battlefield | Execute$ Drain | TriggerDescription$ Text.\n\
 SVar:Drain:DB$ LoseLife | Defined$ Opponent | LifeAmount$ 1 | SubAbility$ Gain\n\
 SVar:Gain:DB$ GainLife | LifeAmount$ 1\n\
 Oracle:Whenever one or more tokens enter under your opponents' control, for each of them, create a tapped token that's a copy of it. This ability triggers only once each turn.\\nWhenever one or more tokens you control enter, each opponent loses 1 life and you gain 1 life.";
const MAKER: &str = "Name:Test Shell Fair\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenAmount$ 1 | TokenScript$ test_shell,test_food | TokenOwner$ You | SpellDescription$ Text.\nOracle:Text.";
const FADING: &str = "Name:Test Passing Mist\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenAmount$ 1 | TokenScript$ test_mist | TokenOwner$ You | SpellDescription$ Text.\nOracle:Text.";
const ANGEL: &str =
    "Name:Test Reef Angel\nManaCost:4\nTypes:Creature Angel\nPT:3/5\nK:Flying\nOracle:Flying";
const KILL: &str = "Name:Test Reef Storm\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Reef Twin\nManaCost:2\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const EXIT: &str = "Name:Test Last Spark\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Player | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const TOKENS: [(&str, &str); 3] = [
    (
        "test_shell",
        "Name:Test Shell\nManaCost:no cost\nTypes:Artifact\nA:AB$ Clone | Cost$ 0 | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.",
    ),
    (
        "test_food",
        "Name:Test Reef Food\nManaCost:no cost\nTypes:Artifact Food\nOracle:",
    ),
    (
        "test_mist",
        "Name:Test Mist\nManaCost:no cost\nTypes:Creature Spirit\nPT:0/0\nOracle:",
    ),
];
const FAIR: &str = "Test Shell Fair";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[MAYOR, MAKER, FADING, ANGEL, KILL, DOUBLE, EXIT], &TOKENS),
        596,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
    }
    sc.card(B, Battlefield, NAME);
    sc.cards(
        A,
        Hand,
        &[FAIR, FAIR, "Test Passing Mist", "Test Reef Storm"],
    );
    sc.card(C, Hand, FAIR);
    sc
}
fn copies(s: &Script) -> Vec<String> {
    let mut names: Vec<_> =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .filter(|&id| {
                let o = s.st.object(id);
                o.owner == B && o.is_token
            })
            .map(|id| {
                assert!(s.st.object(id).tapped);
                chars(&s.st, id).name
            })
            .collect();
    names.sort();
    names
}
#[test]
fn a_mixed_group_uses_current_or_last_copiable_values() {
    for kill in [false, true] {
        let mut sc = scene();
        let angel = sc.card(C, Battlefield, "Test Reef Angel");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(B, Battlefield, NAME).unwrap())).join(" ");
        assert!(
            text.contains("for each of those tokens")
                && text.contains("a tapped token")
                && text.contains("only once each turn"),
            "{text}"
        );
        s.cast(FAIR).pay().pass_all();
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(s.st.stack[0].token_group.len(), 2);
        let shell = s.find(A, Battlefield, "Test Shell").unwrap();
        s.activate("Test Shell")
            .target_object(angel)
            .pay()
            .pass_all();
        assert_eq!(chars(&s.st, shell).name, "Test Reef Angel");
        if kill {
            s.cast("Test Reef Storm").target_object(shell).pass_all();
        }
        let n = s.events.len();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(copies(g), ["Test Reef Angel", "Test Reef Food"]);
            assert_eq!(g.st.stack.len(), 1);
            g.pass_all();
            assert_eq!(g.st.player(A).life, 39);
            assert_eq!(g.st.player(B).life, 41);
            assert_eq!(g.st.player(C).life, 39);
        }
        assert_eq!(&s.events[n..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn a_token_that_dies_before_stacking_can_still_be_copied() {
    let mut s = Script::new(scene().build());
    s.cast("Test Passing Mist").pay().pass_all();
    assert!(s.find(A, Battlefield, "Test Mist").is_none());
    assert!(s.st.stack[0].token_group[0].last.is_some());
    s.pass_all();
    assert!(copies(&s).is_empty());
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(B).life, 41);
}
#[test]
fn once_each_turn_across_opponents_and_creation_replacements() {
    let mut sc = scene();
    sc.turn(A, Step::End);
    sc.card(B, Battlefield, "Test Reef Twin");
    let mut s = Script::new(sc.build());
    s.cast(FAIR).pay().pass_all();
    s.pass().pass().cast(FAIR).pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().pass_all();
    assert_eq!(copies(&s).len(), 4);
    assert_eq!(s.st.player(B).life, 41);
    for _ in 0..30 {
        if s.st.turn.active == B {
            break;
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        s.pass();
    }
    assert_eq!(s.st.turn.active, B);
    s.pass().pass().cast(FAIR).pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(B).life, 42);
}
#[test]
fn the_creator_leaving_does_not_lose_the_group() {
    let mut sc = scene();
    sc.life(A, 2);
    sc.card(A, Hand, "Test Last Spark");
    let mut s = Script::new(sc.build());
    s.cast(FAIR).pay().pass_all();
    s.cast("Test Last Spark").target_player(A).pay().pass_all();
    assert!(!s.st.in_game(A));
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(copies(&s), ["Test Reef Food", "Test Shell"]);
    s.pass_all();
    assert_eq!(s.st.player(B).life, 41);
    assert_eq!(s.st.player(C).life, 39);
}
#[test]
fn reject_wrong_event_group_and_copy_parameters() {
    for bad in [
        MAYOR.replace("Card.token+OppCtrl", "Card.OppCtrl"),
        MAYOR.replace("ActivationLimit$ 1", "ActivationLimit$ 2"),
        MAYOR.replace("TokenTapped$ True", "TokenTapped$ False"),
        MAYOR.replace("TriggeredCards", "TriggeredCard"),
        MAYOR.replace("TokenTapped$ True", "TokenTapped$ True | NumCopies$ 3"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
