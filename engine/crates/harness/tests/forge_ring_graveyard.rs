//! D-2252. See docs/rules-notes/d2252-graveyard-temptation.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Mountain Hound";
const CRUMB: &str = "Test Mountain Bread";
const HOUND: &str = "Name:Test Mountain Hound\nManaCost:0\nTypes:Creature Dog\nPT:3/3\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Shrink | TriggerDescription$ Text.\n\
SVar:Shrink:DB$ Pump | NumAtt$ -3 | NumDef$ -3 | IsCurse$ True | ValidTgts$ Creature.OppCtrl | SubAbility$ Drain\n\
SVar:Drain:DB$ LoseLife | Defined$ TargetedController | LifeAmount$ 3 | ConditionDefined$ Targeted | ConditionPresent$ Legendary\n\
T:Mode$ RingTemptsYou | ValidPlayer$ You | Execute$ Fetch | TriggerZones$ Graveyard | TriggerDescription$ Text.\n\
SVar:Fetch:DB$ ChangeZone | Origin$ Graveyard | Destination$ Hand | Defined$ Self\nOracle:When the Ring tempts you, return this card from your graveyard to your hand.";
const TEMPT: &str = "Name:Test Mountain Bread\nManaCost:0\nTypes:Instant\nA:SP$ RingTemptsYou | SpellDescription$ Text.\nOracle:Text.";
const WAKE: &str = "Name:Test Mountain Rise\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature.YouOwn | Origin$ Graveyard | Destination$ Battlefield | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Mountain Ash\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const LORD: &str =
    "Name:Test Mountain King\nManaCost:1\nTypes:Legendary Creature Bird\nPT:1/1\nOracle:";
const BIRD: &str = "Name:Test Mountain Bird\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nOracle:";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[HOUND, TEMPT, WAKE, KILL, LORD, BIRD], &[]),
        2252,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    sc.card(A, Hand, CRUMB);
    sc
}

#[test]
fn cr_701_54d_only_the_tempted_players_graveyard_cards_trigger_even_without_a_bearer() {
    for count in [1, 2] {
        let mut sc = scene();
        let cards = sc.cards(A, Graveyard, &vec![NAME; count]);
        let other = sc.card(B, Graveyard, NAME);
        let excluded = sc.card(A, Exile, NAME);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(cards[0])).join(" ");
        assert!(
            text.contains("the Ring tempts you, return this card from your graveyard to your hand"),
            "{text}"
        );
        s.cast(CRUMB).pay().pass_all();
        assert_eq!(s.st.ring_bearer(A), None);
        if s.kind() == ChoiceKind::OrderTriggers {
            s.respond(Response::Order(vec![1, 0]));
        }
        assert_eq!(s.st.stack.len(), count);
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut loaded] {
            for _ in 0..count {
                g.pass_all();
            }
            assert_eq!(g.st.zones.hands[A.index()].len(), count);
            assert!(cards.iter().all(|&id| !g.st.still_there(id)));
            assert!(g.st.still_there(other) && g.st.still_there(excluded));
        }
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    }
}

#[test]
fn cr_113_6m_reselecting_the_bearer_watches_no_battlefield_copy_and_returns_once() {
    let mut sc = scene();
    let bearer = sc.card(A, Battlefield, NAME);
    sc.card(A, Battlefield, "Test Mountain Bird");
    sc.card(A, Graveyard, NAME);
    sc.card(A, Hand, CRUMB);
    let mut s = Script::new(sc.build());
    for _ in 0..2 {
        s.cast(CRUMB).pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseRingBearer);
        s.pick("same bearer", |_, o| {
            *o == OptionDesc::Card { card: bearer }
        });
        assert_eq!(s.st.ring_bearer(A), Some(bearer));
    }
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert!(s.st.still_there(bearer));
    assert_eq!(s.st.zones.hands[A.index()].len(), 1);
    assert!(s.find(A, Hand, NAME).is_some());
}

#[test]
fn cr_400_7_leaving_and_returning_to_the_graveyard_breaks_the_link() {
    let mut sc = scene();
    let old = sc.card(A, Graveyard, NAME);
    sc.cards(A, Hand, &["Test Mountain Rise", "Test Mountain Ash"]);
    let mut s = Script::new(sc.build());
    s.cast(CRUMB).pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.cast("Test Mountain Rise")
        .target_object(old)
        .pay()
        .pass_all();
    let permanent = s.find(A, Battlefield, NAME).unwrap();
    s.cast("Test Mountain Ash")
        .target_object(permanent)
        .pay()
        .pass_all();
    let new = s.find(A, Graveyard, NAME).unwrap();
    assert_ne!(old, new);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    assert!(s.st.still_there(new));
    assert!(s.find(A, Hand, NAME).is_none());
}

#[test]
fn cr_608_2b_the_entry_ability_checks_a_legal_legendary_target_before_state_based_actions() {
    for (name, remove, loss) in [
        ("Test Mountain King", false, 3),
        ("Test Mountain Bird", false, 0),
        ("Test Mountain King", true, 0),
    ] {
        let mut sc = scene();
        sc.cards(A, Hand, &[NAME, "Test Mountain Ash"]);
        let target = sc.card(B, Battlefield, name);
        let mut s = Script::new(sc.build());
        s.cast(NAME).pay().pass_all().target_object(target);
        if remove {
            s.cast("Test Mountain Ash")
                .target_object(target)
                .pay()
                .pass_all();
        }
        s.pass_all();
        assert!(!s.st.still_there(target));
        assert_eq!(s.st.player(B).life, 40 - loss);
    }
}

#[test]
fn reject_other_players_bearer_choices_and_unrelated_moves() {
    for (from, to) in [
        ("ValidPlayer$ You", "ValidPlayer$ Opponent"),
        ("ValidPlayer$ You", "ValidCard$ Creature.YouCtrl"),
        ("Destination$ Hand", "Destination$ Battlefield"),
        ("Defined$ Self", "Defined$ Targeted"),
        ("Defined$ Self", "Defined$ Self | Tapped$ True"),
        ("TriggerZones$ Graveyard", "TriggerZones$ Battlefield"),
    ] {
        let bad = HOUND.replace(from, to);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
