//! D-1396. See docs/rules-notes/d1396-chosen-player-pair.md.
use card_model::{ChoiceOf, Chosen, describe::rules_text};
use engine_core::{
    Agent, ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    actions::{GameAction, execute},
    events::LossReason,
    player_view,
    testing::Scenario,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Echo";
const ECHO: &str = "Name:Test Echo\nManaCost:0\nTypes:Creature Spirit\nPT:1/2\n\
K:ETBReplacement:Other:Pair\nSVar:Pair:DB$ ChoosePlayer | Defined$ You | Choices$ Player | RememberChosen$ True | SubAbility$ Next\n\
SVar:Next:DB$ ChoosePlayer | Defined$ You | Choices$ NonChosenPlayer\n\
T:Mode$ DamageDoneOnce | ActiveZones$ Battlefield | ValidTarget$ Player.Chosen | Execute$ Left | TriggerDescription$ Text.\n\
T:Mode$ DamageDoneOnce | ActiveZones$ Battlefield | ValidTarget$ Player.IsRemembered | Execute$ Right | Secondary$ True | TriggerDescription$ Text.\n\
SVar:Left:DB$ LoseLife | Defined$ Player.IsRemembered | LifeAmount$ N\n\
SVar:Right:DB$ LoseLife | Defined$ Player.Chosen | LifeAmount$ N\nSVar:N:TriggerCount$DamageAmount\n\
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Any | ValidCard$ Card.Self | Execute$ Clear | Static$ True\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const BOLT: &str = "Name:Test Shards\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const WAVE: &str = "Name:Test Wave\nManaCost:0\nTypes:Sorcery\nA:SP$ DamageAll | ValidCards$ Creature | ValidPlayers$ Player | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const HEX: &str = "Name:Test Screen\nManaCost:0\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
const RETURN: &str = "Name:Test Return\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Lens\nManaCost:0\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Copy target triggered ability.";
const PAD: &str = "Name:Test Padding\nManaCost:0\nTypes:Instant\nA:SP$ PreventDamage | ValidTgts$ Any | Amount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/2\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[ECHO, BOLT, WAVE, HEX, RETURN, COPY, FOX, PAD], &[]),
        1396,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
    }
    sc.card(A, Hand, NAME);
    sc
}
fn enter(s: &mut Script, pair: [PlayerId; 2]) -> ObjectId {
    s.cast(NAME).pay().pass_all();
    assert!(matches!(
        s.kind(),
        ChoiceKind::Choose {
            what: ChoiceOf::TwoPlayers,
            ability: Some(_),
            ..
        }
    ));
    assert_eq!(s.decision().prim, Primitive::PickN { min: 2, max: 2 });
    assert_eq!(s.who(), A);
    let answers = pair
        .into_iter()
        .map(|p| {
            s.options()
                .iter()
                .position(|o| *o == OptionDesc::Player { player: p })
                .unwrap()
        })
        .collect();
    s.respond(Response::Pick(answers));
    s.find(A, Battlefield, NAME).unwrap()
}

#[test]
fn two_distinct_seats_are_chosen_before_entry_without_targeting() {
    let mut sc = scene();
    sc.card(B, Battlefield, "Test Screen");
    sc.cards(A, Hand, &["Test Shards", "Test Shards"]);
    let mut s = Script::new(sc.build());
    let id = s.find(A, Hand, NAME).unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("choose two players") && text.contains("the other chosen player"),
        "{text}"
    );
    s.cast(NAME).pay().pass_all();
    assert!(s.find(A, Battlefield, NAME).is_none());
    assert!(player_view(&s.st, B).decision.is_none());
    assert_eq!(s.options().len(), 3);
    for bad in [vec![0], vec![0, 0], vec![0, 1, 2]] {
        assert!(s.decision().validate(&Response::Pick(bad)).is_err());
    }
    let mut ai = ai::HeuristicAgent::new(1, s.st.catalog.clone());
    let pair = ai.decide(&player_view(&s.st, A), s.decision());
    assert_eq!(pair, Response::Pick(vec![1, 2]));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![2, 1]));
        let id = g.find(A, Battlefield, NAME).unwrap();
        let view = player_view(&g.st, B);
        assert_eq!(
            view.battlefield.iter().find(|o| o.id == id).unwrap().chosen,
            [Chosen::TwoPlayers([1, 2])]
        );
        g.cast("Test Shards").target_player(A).pay().pass_all();
        assert!(g.st.stack.is_empty());
        g.cast("Test Shards");
        assert!(!g.has(|_, o| matches!(
            o,
            OptionDesc::Target {
                target: engine_core::stack::Target::Player(B)
            }
        )));
        g.target_player(C).pay().pass_all().pass_all();
        assert_eq!(g.st.player(B).life, 37);
        assert_eq!(g.st.player(B).damage_received_this_turn, 0);
        assert!(g.st.stack.is_empty());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn simultaneous_damage_to_both_players_and_the_source_creates_two_triggers() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Wave");
    let mut s = Script::new(sc.build());
    enter(&mut s, [B, A]);
    s.cast("Test Wave").pay().pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    if s.decision().prim == Primitive::Order {
        s.respond(Response::Order(vec![1, 0]));
    }
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 36);
    assert_eq!(s.st.player(B).life, 36);
    assert_eq!(s.st.player(C).life, 38);
    assert!(s.st.stack.is_empty());
}

#[test]
fn combat_sums_the_damage_of_multiple_sources_per_chosen_recipient() {
    let mut sc = scene();
    sc.cards(A, Battlefield, &["Test Fox"; 2]);
    let mut s = Script::new(sc.build());
    enter(&mut s, [B, C]);
    s.pass_all().pass_all();
    for _ in 0..2 {
        s.pick("attack", |_, o| {
            matches!(o, OptionDesc::Attack { defender: B, .. })
        });
    }
    for _ in 0..25 {
        if !s.st.stack.is_empty() {
            break;
        }
        match s.kind() {
            ChoiceKind::DeclareBlockers | ChoiceKind::DeclareAttackers => {
                s.respond(Response::Pick(vec![]))
            }
            ChoiceKind::Priority => s.pass(),
            kind => panic!("{kind:?}"),
        };
    }
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.player(B).life, 36);
    s.pass_all();
    assert_eq!(s.st.player(C).life, 36);
}

#[test]
fn copies_retain_the_old_pair_after_a_bounce_and_a_new_choice() {
    let mut sc = scene();
    sc.cards(A, Hand, &["Test Shards", "Test Return", "Test Shards"]);
    sc.card(A, Battlefield, "Test Lens");
    let mut s = Script::new(sc.build());
    let id = enter(&mut s, [B, C]);
    s.cast("Test Shards").target_player(B).pay().pass_all();
    let trigger = s.st.stack[0].id;
    s.cast("Test Return").target_object(id).pay().pass_all();
    s.activate("Test Lens")
        .target_object(trigger)
        .pay()
        .pass_all()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(C).life, 34);
    assert_ne!(id, enter(&mut s, [A, B]));
    s.cast("Test Shards")
        .target_player(B)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(C).life, 34);
    assert_eq!(s.st.player(A).life, 37);
}

#[test]
fn a_departed_player_is_never_replaced() {
    for left in [B, C] {
        let mut sc = scene();
        sc.card(A, Hand, "Test Shards");
        let mut s = Script::new(sc.build());
        enter(&mut s, [B, C]);
        s.cast("Test Shards").target_player(B).pay().pass_all();
        execute(
            &mut s.st,
            GameAction::LoseGame {
                player: left,
                reason: LossReason::Effect,
            },
        );
        execute(&mut s.st, GameAction::LeaveGame { player: left });
        s.pass_all();
        assert_eq!(s.st.player(A).life, 40);
        assert_eq!(s.st.player(C).life, if left == B { 37 } else { 40 });
    }
}

#[test]
fn missing_or_inconsistent_links_and_choices_are_rejected() {
    assert!(forge_test_blockers(ECHO).is_empty());
    for bad in [
        ECHO.replace("K:ETBReplacement:Other:Pair\n", ""),
        ECHO.replace("NonChosenPlayer", "Player"),
        ECHO.replace("Defined$ You", "Defined$ Opponent"),
        ECHO.replace("Defined$ Player.IsRemembered", "Defined$ Player.Chosen"),
        ECHO.replace("TriggerCount$DamageAmount", "Number$3"),
        ECHO.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        ECHO.replacen("DamageDoneOnce", "DamageDone", 1),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn only_unprevented_damage_counts_even_if_the_recipient_loses_the_game() {
    let mut sc = scene();
    sc.cards(A, Hand, &["Test Padding", "Test Shards"]);
    sc.life(B, 2);
    let mut s = Script::new(sc.build());
    enter(&mut s, [B, C]);
    s.cast("Test Padding").target_player(B).pay().pass_all();
    s.cast("Test Shards").target_player(B).pay().pass_all();
    assert!(s.st.player(B).has_lost);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(C).life, 38);
}

#[test]
fn a_trigger_whose_controller_leaves_never_reaches_the_stack() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Wave");
    sc.life(A, 2);
    let mut s = Script::new(sc.build());
    enter(&mut s, [B, C]);
    s.cast("Test Wave").pay().pass_all();
    assert!(s.st.player(A).has_lost);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(B).life, 38);
    assert_eq!(s.st.player(C).life, 38);
}
