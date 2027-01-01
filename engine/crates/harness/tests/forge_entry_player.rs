//! D-858. CR 614.12a, 607.2d and 608.2h.
use card_model::{ChoiceOf, Chosen, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId,
    actions::{GameAction, execute},
    events::LossReason,
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Porcelain Fox";
const FOX: &str = "Name:Test Porcelain Fox\nManaCost:0\nTypes:Artifact Creature Fox\nPT:1/2\nK:Indestructible\nK:Haste\n\
 K:ETBReplacement:Other:Pick\nSVar:Pick:DB$ ChoosePlayer | Defined$ You | Choices$ Player | SpellDescription$ Text.\n\
 A:AB$ DealDamage | NumDmg$ 1 | Cost$ T | SpellDescription$ Text.\n\
 T:Mode$ DamageDoneOnce | ValidTarget$ Card.Self | TriggerZones$ Battlefield | Execute$ Echo | TriggerDescription$ Text.\n\
 SVar:Echo:DB$ DealDamage | Defined$ ChosenPlayer | NumDmg$ N\nSVar:N:TriggerCount$DamageAmount\nOracle:Text.";
const BOLT: &str = "Name:Test Porcelain Shards\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Porcelain Return\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const HEX: &str = "Name:Test Porcelain Screen\nManaCost:0\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Porcelain Loan\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | LoseControl$ EOT | Untap$ True | AddKWs$ Haste | SpellDescription$ Text.\nOracle:Text.";
fn setup(fox: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[fox, BOLT, BOUNCE, HEX, TAKE], &[]),
        858,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(
        A,
        Hand,
        &[NAME, "Test Porcelain Shards", "Test Porcelain Return"],
    );
    sc.card(B, Battlefield, "Test Porcelain Screen");
    sc.card(C, Hand, "Test Porcelain Loan");
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn choose(s: &mut Script, player: PlayerId) -> ObjectId {
    assert!(matches!(
        s.kind(),
        ChoiceKind::Choose {
            what: ChoiceOf::Player,
            ability: Some(_),
            ..
        }
    ));
    s.pick("entry player", |_, o| *o == OptionDesc::Player { player });
    let id = s.find(A, Battlefield, NAME).unwrap();
    let view = player_view(&s.st, C);
    assert_eq!(
        view.battlefield.iter().find(|o| o.id == id).unwrap().chosen,
        [Chosen::Player(player.0)]
    );
    id
}
#[test]
fn the_chooser_can_pick_a_player_with_hexproof_and_repeat_the_choice_after_reentry() {
    let mut s = Script::new(setup(FOX).build());
    let id = s.find(A, Hand, NAME).unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("choose a player") && text.contains("the chosen player"),
        "{text}"
    );
    s.cast(NAME).pass_all();
    assert_eq!(s.who(), A);
    assert!(player_view(&s.st, B).decision.is_none());
    assert!(s.find(A, Battlefield, NAME).is_none());
    assert_eq!(s.options().len(), 3);
    let mark = s.events.len();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        let fox = choose(g, B);
        g.activate(NAME).pass_all();
        assert_eq!(g.st.object(fox).damage_marked, 1);
        assert_eq!(g.st.stack.len(), 1);
        g.cast("Test Porcelain Return")
            .target_object(fox)
            .pass_all()
            .pass_all();
        assert_eq!(g.st.player(B).life, 39);
        g.cast(NAME).pass_all();
        let other = choose(g, A);
        assert_ne!(fox, other);
        g.cast("Test Porcelain Shards")
            .target_object(other)
            .pass_all()
            .pass_all();
        assert_eq!(g.st.object(other).damage_marked, 3);
        assert_eq!(g.st.player(A).life, 37);
        assert_eq!(g.st.player(B).life, 39);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(&s.events[mark..], saved.events);
}
#[test]
fn lethal_damage_uses_the_choice_even_if_the_source_died_before_the_trigger_reached_the_stack() {
    let mut s = Script::new(setup(&FOX.replace("K:Indestructible\n", "")).build());
    s.cast(NAME).pass_all();
    let id = choose(&mut s, C);
    s.cast("Test Porcelain Shards").target_object(id).pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert_eq!(s.st.stack.len(), 1);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.st.player(C).life, 37);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn a_departed_player_is_not_replaced_by_another_choice() {
    let mut s = Script::new(setup(FOX).build());
    s.cast(NAME).pass_all();
    choose(&mut s, C);
    s.activate(NAME).pass_all();
    execute(
        &mut s.st,
        GameAction::LoseGame {
            player: C,
            reason: LossReason::Effect,
        },
    );
    execute(&mut s.st, GameAction::LeaveGame { player: C });
    s.pass_all();
    assert!(s.st.stack.is_empty());
    for p in [A, B, C] {
        assert_eq!(s.st.player(p).life, 40);
    }
}
#[test]
fn a_direct_activation_remembers_the_chosen_player_after_bouncing_the_source() {
    let spec = FOX.replace(
        "NumDmg$ 1 | Cost$ T",
        "NumDmg$ 1 | Defined$ ChosenPlayer | Cost$ T",
    );
    let mut s = Script::new(setup(&spec).build());
    s.cast(NAME).pass_all();
    let id = choose(&mut s, B);
    s.activate(NAME)
        .cast("Test Porcelain Return")
        .target_object(id)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(B).life, 39);
}
#[test]
fn a_new_controller_keeps_the_entry_choice() {
    let mut s = Script::new(setup(FOX).build());
    s.cast(NAME).pass_all();
    let id = choose(&mut s, B);
    s.pass()
        .pass()
        .cast("Test Porcelain Loan")
        .target_object(id)
        .pass_all();
    s.pass().pass().activate(NAME).pass_all();
    assert_eq!(s.st.stack.last().unwrap().controller, C);
    s.pass_all();
    assert_eq!(s.st.player(B).life, 39);
}
#[test]
fn reject_missing_links_false_choosers_and_unsupported_restrictions() {
    for bad in [
        FOX.replace("K:ETBReplacement:Other:Pick\n", ""),
        FOX.replace(
            "K:ETBReplacement:Other:Pick",
            "K:ETBReplacement:Other:Pick\nK:ETBReplacement:Other:Pick",
        ),
        FOX.replace("Defined$ You", "Defined$ Opponent"),
        FOX.replace("Choices$ Player", "Choices$ Opponent"),
        FOX.replace("Choices$ Player", "Choices$ Player | Optional$ True"),
        FOX.replace("ChosenPlayer", "ChosenCard"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2221. The same entry choice feeds a characteristic-defining
// ability and the event filter. A caster and a controller can differ.
const ARCHIVE:&str="Name:Test Porcelain Fox
ManaCost:0
Types:Creature Fox
PT:*/*
K:ETBReplacement:Other:Seat
SVar:Seat:DB$ ChoosePlayer | Defined$ You | Choices$ Player | SpellDescription$ Text.
S:Mode$ Continuous | CharacteristicDefining$ True | SetPower$ Books | SetToughness$ Books | Description$ Text.
SVar:Books:Count$ValidGraveyard Card.ChosenCtrl
T:Mode$ SpellCast | ValidCard$ Card | ValidActivatingPlayer$ Player.Chosen | Execute$ Add | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Add:DB$ Mill | Defined$ TriggeredActivator | NumCards$ 1
Oracle:Text.";

#[test]
fn linked_cast_mills_the_caster_before_the_spell_resolves_and_updates_both_stats() {
    let mut sc = setup(ARCHIVE);
    sc.cards(B, Graveyard, &["Forest"; 2]);
    sc.card(B, Hand, "Test Porcelain Shards");
    let mut s = Script::new(sc.build());
    let first = s.find(A, Hand, NAME).unwrap();
    let words = rules_text(s.st.card_def(first)).join(" ");
    assert!(
        words.contains("the number of cards in the chosen player's graveyard"),
        "{words}"
    );
    assert!(
        words.contains("Whenever the chosen player casts a spell, that player mills"),
        "{words}"
    );
    let size = |s: &Script, id| {
        let c = engine_core::layers::chars(&s.st, id);
        (c.power, c.toughness)
    };
    assert_eq!(size(&s, first), (Some(0), Some(0)));
    s.cast(NAME).pass_all();
    let fox = choose(&mut s, B);
    assert_eq!(size(&s, fox), (Some(2), Some(2)));
    s.cast("Test Porcelain Shards").target_player(C).pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(size(&s, fox), (Some(2), Some(2)));
    s.pass().cast("Test Porcelain Shards").target_player(C);
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(s.st.stack[1].controller, A);
    assert_eq!(s.st.stack[1].facts.player, Some(B));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(size(g, fox), (Some(3), Some(3)));
        assert_eq!(g.st.player(C).life, 37);
        g.pass_all();
        assert_eq!(size(g, fox), (Some(4), Some(4)));
        assert_eq!(g.st.player(C).life, 34);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn no_graveyard_to_count_means_zero_on_entry_or_after_the_chosen_player_leaves() {
    for departed in [false, true] {
        let mut sc = setup(ARCHIVE);
        if departed {
            sc.card(C, Graveyard, "Forest");
        }
        let mut s = Script::new(sc.build());
        s.cast(NAME)
            .pass_all()
            .pick("choose", |_, o| *o == OptionDesc::Player { player: C });
        if departed {
            assert!(s.find(A, Battlefield, NAME).is_some());
            execute(
                &mut s.st,
                GameAction::LoseGame {
                    player: C,
                    reason: LossReason::Effect,
                },
            );
            execute(&mut s.st, GameAction::LeaveGame { player: C });
            s.pass_all();
        }
        assert!(s.find(A, Battlefield, NAME).is_none());
        let grave = s.find(A, Graveyard, NAME).unwrap();
        assert_eq!(engine_core::layers::chars(&s.st, grave).toughness, Some(0));
    }
}

#[test]
fn linked_references_require_their_own_entry_choice() {
    for changed in [
        ARCHIVE.replace("K:ETBReplacement:Other:Seat\n", ""),
        ARCHIVE.replace("Choices$ Player", "Choices$ Player.Opponent"),
        ARCHIVE.replace("ValidCard$ Card |", "ValidCard$ Instant |"),
        ARCHIVE.replace("SpellCast |", "SpellCastOrCopy |"),
        ARCHIVE.replace("SetPower$ Books", "SetPower$ 1"),
    ] {
        assert!(!forge_test_blockers(&changed).is_empty(), "{changed}");
    }
}
