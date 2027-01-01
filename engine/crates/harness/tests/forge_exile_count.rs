//! D-2294. See docs/rules-notes/d2294-exile-count.md.
use card_model::{CardDefId, FaceDown, describe::rules_text};
use engine_core::{
    GameConfig, OptionDesc, PlayerId, client::Seat, seat_view, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCHER: &str = "Name:Test Lost Archivist
ManaCost:1
Types:Creature Fox
PT:3/3
S:Mode$ CantAttack,CantBlock | ValidCard$ Card.Self | IsPresent$ Card | PresentZone$ Exile | PresentCompare$ LT7
T:Mode$ ChangesZoneAll | ValidCards$ Card.!token | Origin$ Battlefield,Graveyard | Destination$ Exile | TriggerZones$ Battlefield | PlayerTurn$ True | Execute$ Draw | TriggerDescription$ Text.
SVar:Draw:DB$ Draw | Defined$ You | NumCards$ 1 | SubAbility$ Pay
SVar:Pay:DB$ LoseLife | Defined$ You | LifeAmount$ 1
Oracle:Whenever one or more cards leave for exile on your turn, draw and lose life.";
const FOX: &str = "Name:Test Dune Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/2\nOracle:";
const PULL: &str = "Name:Test Unfold\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Card.faceUp | Origin$ Exile | ChangeNum$ 1 | Destination$ Graveyard\nOracle:Text.";
const OUT: &str = "Name:Test Fold\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Creature\nOracle:Text.";
const SWEEP: &str = "Name:Test Dust Cloud
ManaCost:0
Types:Sorcery
A:SP$ ChooseCard | ValidTgts$ Opponent | Mandatory$ True | Choices$ Creature.TargetedPlayerCtrl | SubAbility$ Out | SpellDescription$ Text.
SVar:Out:DB$ ChangeZoneAll | Origin$ Battlefield,Graveyard | Destination$ Exile | DefinedPlayer$ Targeted | ChangeType$ Card.ChosenCard,Card.TargetedPlayerOwn+inZoneGraveyard
Oracle:Target opponent exiles a creature they control and their graveyard.";
const NAME: &str = "Test Lost Archivist";

fn scene(step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[WATCHER, FOX, PULL, OUT, SWEEP], &[]),
        2294,
    );
    sc.turn(A, step);
    for player in [A, B] {
        sc.library(player, "Island", 6);
    }
    sc
}

#[test]
fn hidden_card_of_an_opponent_counts_without_revealing_its_identity() {
    let mut sc = scene(Step::BeginningOfCombat);
    let attacker = sc.card(A, Battlefield, NAME);
    let seen = sc.card(A, Exile, "Swamp");
    sc.cards(B, Exile, &["Forest"; 5]);
    let hidden = sc.card(B, Exile, "Mountain");
    sc.st.objects.get_mut(&hidden).unwrap().face_down = Some(FaceDown::Exiled);
    sc.card(A, Hand, "Test Unfold");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(attacker)).join(" ");
    assert!(text.contains("seven or more cards in exile"), "{text}");
    s.pass_all();
    for seat in [Seat::Player(A), Seat::Player(B), Seat::Spectator] {
        let view = seat_view(&s.st, seat);
        assert_eq!(view.exile.len(), 7);
        let back = view.exile.iter().find(|c| c.face_down.is_some()).unwrap();
        assert_eq!(back.card, CardDefId::FORETOLD);
        assert!(back.underneath.is_none());
        assert!(view.revealed.is_empty());
    }
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        });
        g.cast("Test Unfold").target_object(seen).pass_all();
        assert_eq!(g.st.zones.exile.len(), 6);
        assert_eq!(g.st.combat.as_ref().unwrap().attackers.len(), 1);
        assert!(g.st.stack.is_empty());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn only_an_unfiltered_count_is_accepted() {
    assert!(
        forge_test_blockers(WATCHER).is_empty(),
        "{:?}",
        forge_test_blockers(WATCHER)
    );
    for filter in ["Card.YouOwn", "Creature", "Card.faceUp"] {
        assert!(
            !forge_test_blockers(
                &WATCHER.replace("IsPresent$ Card", &format!("IsPresent$ {filter}"))
            )
            .is_empty()
        );
    }
}

#[test]
fn attack_and_block_declarations_check_the_threshold_only_once() {
    for enough in [false, true] {
        for blocking in [false, true] {
            let mut sc = scene(Step::BeginningOfCombat);
            let attacker = sc.card(
                A,
                Battlefield,
                if blocking { "Test Dune Fox" } else { NAME },
            );
            let blocker = sc.card(
                B,
                Battlefield,
                if blocking { NAME } else { "Test Dune Fox" },
            );
            let seen = sc.card(A, Exile, "Swamp");
            sc.cards(B, Exile, &["Forest"; 5]);
            if enough {
                sc.card(A, Exile, "Mountain");
            }
            sc.card(A, Hand, "Test Unfold");
            let mut s = Script::new(sc.build());
            s.pass_all();
            let declaration = OptionDesc::Attack {
                attacker,
                defender: B,
            };
            assert_eq!(s.options().contains(&declaration), enough || blocking);
            if !blocking {
                continue;
            }
            s.pick("attack", |_, o| *o == declaration).pass_all();
            let block = OptionDesc::Block { attacker, blocker };
            assert_eq!(s.options().contains(&block), enough);
            if enough {
                s.pick("block", |_, o| *o == block);
                s.cast("Test Unfold").target_object(seen).pass_all();
                assert_eq!(s.st.zones.exile.len(), 6);
                assert_eq!(
                    s.st.combat.as_ref().unwrap().attackers[0].blockers,
                    [blocker]
                );
            }
        }
    }
}

#[test]
fn the_source_sees_its_own_exile_and_uses_its_previous_controller() {
    for controller in [A, B] {
        let mut sc = scene(Step::PrecombatMain);
        let observer = sc.card(B, Battlefield, NAME);
        sc.st.objects.get_mut(&observer).unwrap().controller = controller;
        sc.card(A, Hand, "Test Fold");
        let mut s = Script::new(sc.build());
        s.cast("Test Fold").target_object(observer).pass_all();
        assert_eq!(s.st.zones.exile.len(), 1);
        assert_eq!(s.st.stack.len(), usize::from(controller == A));
        assert_eq!(s.st.player(A).life, 20);
        if controller == B {
            continue;
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(g.st.zones.hands[A.index()].len(), 1);
            assert_eq!(g.st.player(A).life, 19);
            assert_eq!(g.st.player(B).life, 20);
        }
        assert_eq!(saved.st.state_hash(), s.st.state_hash());
    }
}

#[test]
fn mixed_departures_share_one_trigger_and_a_token_alone_does_nothing() {
    for (creature, token, graveyard) in [
        (true, false, true),
        (true, false, false),
        (true, true, false),
        (true, true, true),
        (false, false, true),
    ] {
        let mut sc = scene(Step::PrecombatMain);
        sc.card(A, Battlefield, NAME);
        let fox = creature.then(|| sc.card(B, Battlefield, "Test Dune Fox"));
        if let Some(id) = fox {
            sc.st.objects.get_mut(&id).unwrap().is_token = token;
        }
        if graveyard {
            sc.cards(B, Graveyard, &["Mountain", "Plains"]);
        }
        sc.card(A, Hand, "Test Dust Cloud");
        let mut s = Script::new(sc.build());
        s.cast("Test Dust Cloud").target_player(B).pass_all();
        if let Some(card) = fox {
            s.pick("creature", |_, o| *o == OptionDesc::Card { card });
        }
        let ticks = usize::from(graveyard || creature && !token);
        assert_eq!(
            s.st.zones.exile.len(),
            2 * usize::from(graveyard) + usize::from(creature && !token)
        );
        assert_eq!(s.st.stack.len(), ticks);
        if ticks > 0 {
            s.pass_all();
        }
        assert_eq!(s.st.zones.hands[A.index()].len(), ticks);
        assert_eq!(s.st.player(A).life, if ticks == 1 { 19 } else { 20 });
    }
}
