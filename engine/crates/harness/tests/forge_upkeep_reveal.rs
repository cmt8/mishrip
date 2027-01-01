//! D-2563. Reveal once at upkeep, complete entry, then move the rest.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Response,
    actions::{GameAction, execute},
    events::LossReason,
    layers::chars,
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Wake Bell";
const AURA:&str="Name:Test Wake Bell
ManaCost:1
Types:Enchantment Aura
K:Enchant:Player
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ Player.EnchantedBy | TriggerZones$ Battlefield | Execute$ Find | TriggerDescription$ Text.
SVar:Find:DB$ DigUntil | Defined$ Player.EnchantedBy | Valid$ Creature | FoundDestination$ Battlefield | RevealedDestination$ Graveyard | GainControl$ True
Oracle:Enchant player. At the beginning of enchanted player's upkeep, that player reveals cards until they reveal a creature card. Put it onto the battlefield under your control. That player puts the rest in their graveyard.";
const OWL: &str =
    "Name:Test Wake Owl\nManaCost:2\nTypes:Creature Bird\nPT:2/2\nK:Riot\nOracle:Riot";
const DROP: &str = "Name:Test Silence Bell\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Take Bell\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const SHIFT: &str = "Name:Test Shift Bell\nManaCost:0\nTypes:Instant\nA:SP$ Attach | Defined$ Targeted | ValidTgts$ Permanent,Player | Object$ Valid Aura.YouCtrl | Optional$ True | SpellDescription$ Text.\nOracle:You may attach any number of Auras you control to target permanent or player.";
const PACT: &str = "Name:Test Wake Pact\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Opponent\nOracle:Enchant opponent";
const STOP: &str = "Name:Test Quiet Street\nManaCost:1\nTypes:Artifact\n\
R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Graveyard,Library | Destination$ Battlefield | ValidLKI$ Creature.Other | Prevent$ True | Layer$ CantHappen | Description$ Text.\n\
S:Mode$ CantBeCast | Origin$ Graveyard,Library | Description$ Text.\nOracle:Creature cards in graveyards and libraries can't enter the battlefield.";
fn scene(host: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[AURA, OWL, DROP, TAKE, SHIFT, STOP, PACT], &[]),
        2563,
    );
    let aura = sc.card(A, Battlefield, NAME);
    sc.attach_to_player(aura, host);
    sc.turn(A, Step::End);
    sc
}

#[test]
fn the_upkeep_player_and_trigger_controller_survive_changed_attachments_and_control() {
    for response in ["Test Silence Bell", "Test Shift Bell", "Test Take Bell"] {
        let mut sc = scene(B);
        sc.card(
            if response == "Test Shift Bell" { A } else { B },
            Hand,
            response,
        );
        let untouched = sc.card(C, Library, "Island");
        let prefix = sc.cards(
            B,
            Library,
            &["Plains", "Test Wake Owl", "Swamp", "Mountain"],
        );
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
        assert!(
            words.contains("that player reveals")
                && words.contains("under your control. That player puts"),
            "{words}"
        );
        s.pass_all();
        assert_eq!((s.st.turn.step, s.st.stack.len()), (Step::Upkeep, 1));
        if response == "Test Shift Bell" {
            s.pass().pass().cast(response).target_player(C).pass_all();
            assert_eq!(
                (s.who(), s.kind()),
                (A, ChoiceKind::ChoosePlayerAuras { player: C })
            );
            s.respond(Response::Pick(vec![0]));
            assert_eq!(
                s.st.object(s.find(A, Battlefield, NAME).unwrap())
                    .attached_player,
                Some(C)
            );
        } else {
            s.cast(response).target(NAME).pass_all();
        }
        let previous = s.st.zones.graveyards[B.index()].len();
        s.pass_all();
        assert!(matches!(s.kind(), ChoiceKind::AsEnters { .. }));
        assert_eq!(s.who(), A);
        assert_eq!(s.st.zones.graveyards[B.index()].len(), previous);
        let shown = prefix[1..].iter().rev().copied().collect::<Vec<_>>();
        assert_eq!(
            s.count(|e| matches!(e,Event::Revealed{player:B,cards} if cards==&shown)),
            1
        );
        for p in [A, B, C] {
            assert_eq!(
                player_view(&s.st, p)
                    .revealed
                    .iter()
                    .map(|o| o.id)
                    .collect::<Vec<_>>(),
                shown
            );
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.respond(Response::Pick(vec![0]));
            assert_eq!((g.who(), g.kind()), (B, ChoiceKind::OrderGraveyard));
            let owl =
                g.st.zones
                    .battlefield
                    .iter()
                    .copied()
                    .find(|&o| g.name(o) == "Test Wake Owl")
                    .unwrap();
            assert_eq!(g.st.object(owl).owner, B);
            assert_eq!(chars(&g.st, owl).controller, A);
            assert_eq!(g.st.object(owl).counters_of(CounterKind::PlusOne), 1);
            assert!(!g.st.object(owl).tapped);
            assert_eq!(g.options().len(), 2);
            g.respond(Response::Order(vec![1, 0]));
            assert_eq!(g.st.zones.libraries[B.index()], prefix[..1]);
            assert_eq!(g.st.zones.libraries[C.index()], [untouched]);
            assert_eq!(g.st.zones.graveyards[B.index()].len(), previous + 2);
            assert!(player_view(&g.st, C).revealed.is_empty());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn a_prohibited_creature_stays_in_the_library_and_is_never_part_of_the_rest() {
    let mut sc = scene(B);
    sc.card(A, Battlefield, "Test Quiet Street");
    let before = sc.cards(B, Library, &["Forest", "Test Wake Owl", "Island"]);
    let mut s = Script::new(sc.build());
    s.pass_all().pass_all();
    assert_eq!(s.st.zones.libraries[B.index()], before[..2]);
    assert!(s.find(B, Graveyard, "Island").is_some());
    assert!(player_view(&s.st, C).revealed.is_empty());
}

#[test]
fn the_wrong_upkeep_never_triggers_and_no_match_includes_the_last_card() {
    for host in [B, C] {
        let mut sc = scene(host);
        sc.cards(B, Library, &["Mountain", "Forest"]);
        let mut s = Script::new(sc.build());
        s.pass_all();
        if host == C {
            assert!(s.st.stack.is_empty());
            assert_eq!(s.st.zones.libraries[B.index()].len(), 2);
        } else {
            s.pass_all();
            assert_eq!((s.who(), s.kind()), (B, ChoiceKind::OrderGraveyard));
            s.respond(Response::Order(vec![0, 1]));
            assert!(s.st.zones.libraries[B.index()].is_empty());
            assert_eq!(s.st.zones.graveyards[B.index()].len(), 2);
        }
    }
}

#[test]
fn a_departed_upkeep_player_is_not_replaced_by_another_player() {
    let mut sc = scene(B);
    for p in [A, B, C] {
        sc.card(p, Library, "Test Wake Owl");
    }
    let mut s = Script::new(sc.build());
    s.pass_all().pass();
    execute(
        &mut s.st,
        GameAction::LoseGame {
            player: B,
            reason: LossReason::Effect,
        },
    );
    execute(&mut s.st, GameAction::LeaveGame { player: B });
    s.pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
}

#[test]
fn reject_mismatched_player_sources_and_combined_or_optional_moves() {
    for bad in [
        AURA.replace("Phase$ Upkeep", "Phase$ End of Turn"),
        AURA.replace("ValidPlayer$ Player.EnchantedBy", "ValidPlayer$ Player"),
        AURA.replace("Valid$ Creature", "Valid$ Land"),
        AURA.replace("GainControl$ True", "GainControl$ False"),
        AURA.replace(
            "GainControl$ True",
            "GainControl$ True | OptionalFoundMove$ True",
        ),
        AURA.replace(
            "under your control. That player puts",
            "under your control and",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn only_controlled_movable_auras_are_offered_and_their_order_survives_reload() {
    use engine_core::OptionDesc;
    let mut sc = scene(B);
    let second = sc.card(A, Battlefield, NAME);
    sc.attach_to_player(second, C);
    let foreign = sc.card(C, Battlefield, NAME);
    sc.attach_to_player(foreign, B);
    let same = sc.card(A, Battlefield, NAME);
    sc.attach_to_player(same, A);
    let pact = sc.card(A, Battlefield, "Test Wake Pact");
    sc.attach_to_player(pact, B);
    sc.card(A, Hand, "Test Shift Bell");
    let mut s = Script::new(sc.build());
    s.cast("Test Shift Bell").target_player(A).pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChoosePlayerAuras { player: A });
    let [
        OptionDesc::Card { card: first },
        OptionDesc::Card { card: last },
    ] = *s.options()
    else {
        panic!("expected only the two movable Auras")
    };
    assert_eq!(last, second);
    assert_eq!(s.st.object(first).attached_player, Some(B));
    let same_timestamp = s.st.object(same).timestamp;
    let mut skip = Script::new(load_json(&save_json(&s.st)).unwrap());
    skip.respond(Response::Pick(vec![]));
    assert_eq!(skip.st.object(first).attached_player, Some(B));
    assert_eq!(skip.st.object(last).attached_player, Some(C));
    s.respond(Response::Pick(vec![0, 1]));
    assert_eq!(s.kind(), ChoiceKind::OrderAttachments);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Order(vec![1, 0]));
        assert_eq!(g.st.object(first).attached_player, Some(A));
        assert_eq!(g.st.object(second).attached_player, Some(A));
        assert!(g.st.object(second).timestamp < g.st.object(first).timestamp);
        assert_eq!(g.st.object(foreign).attached_player, Some(B));
        assert_eq!(g.st.object(same).timestamp, same_timestamp);
        assert_eq!(g.st.object(pact).attached_player, Some(B));
        assert_eq!(chars(&g.st, pact).controller, A);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
