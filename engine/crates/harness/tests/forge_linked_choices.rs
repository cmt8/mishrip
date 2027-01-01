//! D-948. See docs/rules-notes/d948-linked-choice.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response,
    layers::chars,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield as Field, Exile, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);

const DIVER: &str = "Name:Test Relic Diver\nManaCost:0\nTypes:Creature Scout\nPT:3/2\nK:Haste\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Gather | TriggerDescription$ Text.\n\
 SVar:Gather:DB$ ChangeZoneAll | ValidTgts$ Player | Origin$ Graveyard | Destination$ Exile | ChangeType$ Card\n\
 T:Mode$ DamageDone | ValidSource$ Card.Self | CombatDamage$ True | ValidTarget$ Player | OptionalDecider$ You | TriggerZones$ Battlefield | Execute$ Raise | TriggerDescription$ Text.\n\
 SVar:Raise:DB$ ChangeZone | ChangeType$ Creature.ExiledWithSource | Origin$ Exile | Destination$ Battlefield | GainControl$ True | Hidden$ True\nOracle:Bring it to the battlefield under your control.";
const BUG: &str = "Name:Test Relic Beetle\nManaCost:1\nTypes:Creature Insect\nPT:1/1\nOracle:Text.";
const FOX: &str = "Name:Test Relic Fox\nManaCost:2\nTypes:Creature Fox\nPT:2/1\nOracle:Text.";
const WIND: &str = "Name:Test Relic Gust\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn attack(graveyard: &[&str]) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[DIVER, BUG, FOX, WIND], &[]),
        948,
    );
    for player in [A, B] {
        sc.library(player, "Forest", 6);
    }
    sc.turn(A, Step::PrecombatMain);
    let diver = sc.card(A, Hand, "Test Relic Diver");
    sc.card(A, Hand, "Test Relic Gust");
    let outside = sc.card(B, Exile, "Test Relic Beetle");
    sc.card(A, Graveyard, "Test Relic Fox");
    sc.cards(B, Graveyard, graveyard);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(diver)).join(" ");
    assert!(text.contains("you may put a creature card exiled with this creature onto the battlefield under your control"),"{text}");
    s.cast("Test Relic Diver")
        .pay()
        .pass_all()
        .target_player(B)
        .pass_all();
    assert_eq!(s.st.zones.exile.len(), graveyard.len() + 1);
    assert!(s.st.zones.exile.contains(&outside));
    assert!(s.find(A, Graveyard, "Test Relic Fox").is_some());
    for _ in 0..5 {
        if s.kind() == ChoiceKind::DeclareAttackers {
            break;
        }
        s.pass_all();
    }
    s.pick("attack", |_, o| {
        matches!(o, OptionDesc::Attack { defender: B, .. })
    });
    for _ in 0..20 {
        if !s.st.stack.is_empty() {
            break;
        }
        match s.kind() {
            ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
            ChoiceKind::Priority => s.pass(),
            other => panic!("unexpected {other:?}"),
        };
    }
    assert_eq!(s.st.stack.len(), 1);
    s
}

#[test]
fn cr_607_2a_608_2d_chooses_only_linked_creature_cards_as_the_ability_resolves() {
    let mut s = attack(&["Test Relic Beetle", "Test Relic Fox", "Forest"]);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    s.pick("accept", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.options().len(), 2);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick(
            "Fox",
            |g, o| matches!(o,OptionDesc::Card{card} if g.name(*card)=="Test Relic Fox"),
        );
        let fox = g.find(B, Field, "Test Relic Fox").unwrap();
        assert_eq!(chars(&g.st, fox).controller, A);
        assert!(g.find(B, Exile, "Forest").is_some());
        assert!(g.find(A, Graveyard, "Test Relic Fox").is_some());
        assert_eq!(g.st.zones.exile.len(), 3);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn cr_603_5_may_decline_and_no_inapplicable_offer_with_only_lands() {
    let mut s = attack(&["Test Relic Fox"]);
    s.pass_all()
        .pick("decline", |_, o| *o == OptionDesc::Decline);
    assert!(s.find(B, Exile, "Test Relic Fox").is_some());
    let mut s = attack(&["Forest"]);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.zones.exile.len(), 2);
}

#[test]
fn cr_113_7a_a_pending_ability_still_reads_the_link_of_the_departed_source() {
    let mut s = attack(&["Test Relic Fox"]);
    s.cast("Test Relic Gust")
        .target("Test Relic Diver")
        .pay()
        .pass_all();
    assert!(s.find(A, Hand, "Test Relic Diver").is_some());
    s.pass_all().pick("accept", |_, o| *o == OptionDesc::Accept);
    assert!(s.find(B, Field, "Test Relic Fox").is_some());
}

#[test]
fn mismatched_exiles_noncombat_and_unmodeled_choices_are_blocked() {
    for card in [
        DIVER.replace("CombatDamage$ True", "CombatDamage$ False"),
        DIVER.replace("Hidden$ True", "Hidden$ False"),
        DIVER.replace("GainControl$ True", "GainControl$ False"),
        DIVER.replace("ValidTgts$ Player", "ValidTgts$ Opponent"),
        DIVER.replace("Hidden$ True", "Hidden$ True | FutureConstraint$ True"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}
