//! D-1108. CR 101.4a, 608.2b and 701.40.
use card_model::{FaceDown, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, client::Seat, layers::chars,
    seat_view, stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Veil Giant";
const GIANT: &str = "Name:Test Veil Giant\nManaCost:0\nTypes:Creature Giant\nPT:2/4\n\
T:Mode$ SpellCast | ValidCard$ Card.Self | Execute$ First | TriggerDescription$ Text.\n\
SVar:First:DB$ Manifest | ValidTgts$ Player | TargetMin$ 0 | Amount$ 2 | TargetMax$ 2 | RememberManifested$ True | SubAbility$ More | TgtPrompt$ Select players | Choices$ Card.TargetedPlayerOwn | ChoiceZone$ Hand | DefinedPlayer$ Targeted\n\
SVar:More:DB$ Draw | NumCards$ Seen | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nSVar:Seen:Remembered$Amount\n\
S:Mode$ Continuous | Affected$ Creature.Colorless+YouCtrl+Other | AddPower$ 1 | AddToughness$ 2 | Description$ Text.\nOracle:Text.";
const GUARD: &str = "Name:Test Veil Guard\nManaCost:0\nTypes:Enchantment\nK:Flash\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
const WATCH: &str = "Name:Test Veil Chime\nManaCost:2\nTypes:Artifact\n\
T:Mode$ ChangesZoneAll | ValidCards$ Creature | Destination$ Battlefield | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
SVar:Gain:DB$ GainLife | Defined$ You | LifeAmount$ 3\nOracle:Whenever one or more creatures enter, you gain 3 life.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[GIANT, GUARD, WATCH], &[]),
        1108,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    sc
}
fn down(s: &Script, p: PlayerId) -> usize {
    s.st.zones
        .battlefield
        .iter()
        .filter(|&&id| {
            s.st.object(id).face_down == Some(FaceDown::Manifest)
                && chars(&s.st, id).controller == p
        })
        .count()
}
fn choose(s: &mut Script, indices: &[usize]) {
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    s.respond(Response::Pick(indices.to_vec()));
}

#[test]
fn apnap_choices_are_private_and_all_manifestations_precede_the_draw() {
    let mut sc = scene();
    sc.cards(B, Hand, &["Forest", "Island", "Test Veil Guard"]);
    sc.cards(C, Hand, &["Island", "Test Veil Guard", "Forest"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("up to two target players each manifest two cards"),
        "{text}"
    );
    s.cast(NAME).pay().target_player(C);
    assert!(!s.has(|_, o| matches!(
        o,
        OptionDesc::Target {
            target: Target::Player(C)
        }
    )));
    s.target_player(B).pass_all();
    assert_eq!(s.who(), B);
    choose(&mut s, &[0, 2]);
    assert_eq!(s.who(), C);
    assert_eq!(s.st.zones.hands[B.index()].len(), 3);
    assert_eq!(down(&s, B), 0);
    assert!(seat_view(&s.st, Seat::Player(A)).decision.is_none());
    assert!(seat_view(&s.st, Seat::Player(B)).decision.is_none());
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        choose(g, &[0, 1]);
        assert_eq!(g.st.stack.len(), 1);
        assert_eq!((down(g, B), down(g, C)), (2, 2));
        assert!(g.find(B, Hand, "Island").is_some());
        assert!(g.find(C, Hand, "Forest").is_some());
        assert_eq!(g.st.zones.hands[A.index()].len(), 4);
        assert_eq!(g.count(|e| matches!(e, Event::Revealed { .. })), 0);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn cards_from_different_hands_share_a_single_entry_event() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Veil Chime");
    for p in [B, C] {
        sc.cards(p, Hand, &["Forest", "Island"]);
    }
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .pay()
        .target_player(B)
        .target_player(C)
        .pass_all();
    choose(&mut s, &[0, 1]);
    choose(&mut s, &[0, 1]);
    // One trigger above the unresolved creature spell.
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(s.st.player(A).life, 40);
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.player(A).life, 43);
}

#[test]
fn caster_can_be_a_target_and_a_short_hand_only_contributes_one() {
    let mut sc = scene();
    sc.card(A, Hand, "Island");
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .pay()
        .target_player(A)
        .target_player(B)
        .pass_all();
    choose(&mut s, &[0]);
    assert_eq!((down(&s, A), down(&s, B)), (1, 0));
    assert_eq!(s.st.zones.hands[A.index()].len(), 1);
    let id = s.st.zones.battlefield[0];
    assert_eq!(chars(&s.st, id).power, Some(2));
    s.pass_all();
    assert_eq!(chars(&s.st, id).power, Some(3));
    assert_eq!(chars(&s.st, id).toughness, Some(4));
}

#[test]
fn no_target_is_legal_and_an_illegal_target_does_not_supply_a_card() {
    for n in 0..=2 {
        let mut sc = scene();
        sc.cards(B, Hand, &["Test Veil Guard", "Forest"]);
        sc.card(C, Hand, "Island");
        let mut s = Script::new(sc.build());
        s.cast(NAME).pay();
        if n > 0 {
            s.target_player(B);
        }
        if n == 2 {
            s.target_player(C);
        } else {
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.st.stack.len(), 2);
        if n > 0 {
            s.pass().cast("Test Veil Guard").pay().pass_all();
        }
        s.pass_all();
        if n == 2 {
            assert_eq!(s.who(), C);
            choose(&mut s, &[0]);
        }
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(down(&s, B), 0);
        assert_eq!(down(&s, C), usize::from(n == 2));
        assert_eq!(s.st.zones.hands[A.index()].len(), usize::from(n == 2));
    }
}

#[test]
fn mismatched_owners_zones_or_accounting_remain_blocked() {
    for bad in [
        GIANT.replace("TargetedPlayerOwn", "YouOwn"),
        GIANT.replace("ChoiceZone$ Hand", "ChoiceZone$ Library"),
        GIANT.replace("TargetMin$ 0", "TargetMin$ 1"),
        GIANT.replace("RememberManifested$ True", "RememberManifested$ False"),
        GIANT.replace("Remembered$Amount", "Remembered$CardPower"),
        GIANT.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
