//! D-2299. See docs/rules-notes/d2299-defender-hand-draw.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Field Clerk";
const GUIDE:&str="Name:Test Field Clerk
ManaCost:3
Types:Creature Scout
PT:2/2
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ TopUp | TriggerDescription$ Text.
SVar:TopUp:DB$ Draw | Defined$ You | NumCards$ Count | RememberDrawn$ AllReplaced | SubAbility$ Offer
SVar:Count:TriggeredDefendingPlayer$CardsInHand/Minus.Ours
SVar:Ours:Count$ValidHand Card.YouOwn
SVar:Offer:DB$ ChangeZone | Origin$ Hand | Destination$ Battlefield | ChangeType$ Creature | ChangeNum$ 1 | ConditionDefined$ Remembered | ConditionPresent$ Card | ConditionCompare$ EQ0 | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
Oracle:Draw the difference. If you didn't draw cards this way, you may put a creature card from your hand into play.";
const FOX: &str =
    "Name:Test Field Fox\nManaCost:2\nTypes:Creature Fox\nPT:1/2\nK:Dredge:1\nOracle:Text.";
const TAKE: &str = "Name:Test Lost Ledger\nManaCost:1\nTypes:Enchantment\nR:Event$ Draw | ActiveZones$ Battlefield | ValidPlayer$ Opponent | NotFirstCardInDrawStep$ True | ReplaceWith$ Steal | Description$ Text.\nSVar:Steal:DB$ Draw | NumCards$ 1 | Defined$ You\nOracle:Text.";
const KILL: &str = "Name:Test Early Frost\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature\nOracle:Text.";
const LOSS: &str = "Name:Test Last Penny\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 1\nOracle:Text.";
const SIGN: &str = "Name:Test Compass\nManaCost:0\nTypes:Artifact\nK:Flash\nT:Mode$ ChangesZone | Phase$ Declare Attackers | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Turn | OptionalDecider$ You | TriggerDescription$ Text.\nSVar:Turn:DB$ ChangeCombatants | ValidTgts$ Creature.attacking | Attacking$ True\nOracle:Flash";

fn scene(count: usize) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[GUIDE, FOX, TAKE, KILL, LOSS, SIGN], &[]),
        2299,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Island", 8);
    }
    for _ in 0..count {
        sc.card(B, Hand, "Plains");
    }
    sc.cards(C, Hand, &["Mountain"; 4]);
    let attacker = sc.card(A, Battlefield, NAME);
    (sc, attacker)
}
fn attack(sc: Scenario, attacker: ObjectId) -> Script {
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(attacker)).join(" ");
    assert!(
        text.contains("defending player's hand") && text.contains("creature card from your hand"),
        "{text}"
    );
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: B,
        }
    });
    assert_eq!(s.st.stack.len(), 1);
    s
}

#[test]
fn draw_the_positive_difference_or_offer_a_private_choice() {
    for count in [0, 1, 2, 4] {
        let (mut sc, attacker) = scene(count);
        let fox = sc.card(A, Hand, "Test Field Fox");
        let mut s = attack(sc, attacker);
        s.pass_all();
        assert_eq!(s.st.zones.hands[A.index()].len(), count.max(1));
        if count > 1 {
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert_eq!(s.st.player(A).drawn_this_turn as usize, count - 1);
            continue;
        }
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
        assert_eq!(s.options(), [OptionDesc::Card { card: fox }]);
        for p in [B, C] {
            assert!(player_view(&s.st, p).decision.is_none());
        }
        s.respond(Response::Pick(if count == 0 { vec![] } else { vec![0] }));
        assert_eq!(
            s.find(A, Battlefield, "Test Field Fox").is_some(),
            count == 1
        );
        assert_eq!(s.st.combat.as_ref().unwrap().attackers.len(), 1);
    }
}

#[test]
fn dredge_all_or_only_the_first_draw_and_reload_before_the_replacement() {
    for count in [2, 3] {
        let (mut sc, attacker) = scene(count);
        sc.card(A, Hand, "Swamp");
        sc.card(A, Graveyard, "Test Field Fox");
        sc.st.players[A.index()].drawn_this_turn = 1;
        let mut s = attack(sc, attacker);
        s.pass_all();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pick("dredge", |_, o| matches!(o, OptionDesc::Dredge { .. }));
            assert_eq!(g.st.player(A).drawn_this_turn as usize, count - 1);
            let fox = g.find(A, Hand, "Test Field Fox").unwrap();
            if count == 2 {
                assert_eq!(g.options(), [OptionDesc::Card { card: fox }]);
                g.respond(Response::Pick(vec![0]));
                let creature = g.find(A, Battlefield, "Test Field Fox").unwrap();
                assert!(!g.st.object(creature).tapped);
            }
            assert_eq!(g.kind(), ChoiceKind::Priority);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn a_draw_redirected_to_the_defender_never_counts_as_yours_or_resizes_the_batch() {
    let (mut sc, attacker) = scene(3);
    let fox = sc.card(A, Hand, "Test Field Fox");
    sc.card(B, Battlefield, "Test Lost Ledger");
    let mut s = attack(sc, attacker);
    s.pass_all();
    assert_eq!(s.st.zones.hands[B.index()].len(), 5);
    assert_eq!(s.st.player(A).drawn_this_turn, 0);
    assert_eq!(s.options(), [OptionDesc::Card { card: fox }]);
}

#[test]
fn use_the_defenders_last_hand_when_that_player_leaves() {
    let (mut sc, attacker) = scene(3);
    sc.life(B, 1);
    sc.cards(A, Hand, &["Test Last Penny", "Test Field Fox"]);
    let mut s = attack(sc, attacker);
    s.cast("Test Last Penny").target_player(B).pass_all();
    assert!(!s.st.in_game(B));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.st.player(A).drawn_this_turn, 2);
        assert_eq!(g.kind(), ChoiceKind::Priority);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn take_the_last_attack_after_a_redirect_and_removal_and_count_hands_at_resolution() {
    let (mut sc, attacker) = scene(1);
    sc.cards(
        A,
        Hand,
        &["Test Field Fox", "Test Compass", "Test Early Frost"],
    );
    let mut s = attack(sc, attacker);
    s.cast("Test Compass")
        .pass_all()
        .target_object(attacker)
        .pass_all()
        .pick("redirect", |_, o| *o == OptionDesc::Accept)
        .pick("defender", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: C,
            }
        })
        .cast("Test Early Frost")
        .target_object(attacker)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.zones.hands[A.index()].len(), 4);
    assert_eq!(s.st.player(A).drawn_this_turn, 3);
}

#[test]
fn reject_wrong_draw_sources_and_mismatched_fallbacks() {
    assert!(
        forge_test_blockers(GUIDE).is_empty(),
        "{:?}",
        forge_test_blockers(GUIDE)
    );
    for bad in [
        GUIDE.replace("TriggeredDefendingPlayer", "TriggeredPlayer"),
        GUIDE.replace("Card.YouOwn", "Card.OppOwn"),
        GUIDE.replace("RememberDrawn$ AllReplaced", "RememberDrawn$ True"),
        GUIDE.replace("ConditionCompare$ EQ0", "ConditionCompare$ GE1"),
        GUIDE.replace("ChangeNum$ 1", "ChangeNum$ 2"),
        GUIDE.replace(
            "Destination$ Battlefield",
            "Destination$ Battlefield | Attacking$ True",
        ),
        GUIDE.replace("ValidCard$ Card.Self", "ValidCard$ Creature.YouCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
