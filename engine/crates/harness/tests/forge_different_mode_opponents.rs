//! D-1608. See docs/rules-notes/d1608-different-mode-opponents.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const SOURCE: &str = "Test Cobalt Falcon";
const FALCON:&str="Name:Test Cobalt Falcon
ManaCost:4
Types:Creature Bird
PT:3/4
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Choose | TriggerDescription$ Text.
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ Choose | Secondary$ True | TriggerDescription$ Text.
SVar:Choose:DB$ Charm | MinCharmNum$ 1 | CharmNum$ Seats | Choices$ Rummage,Crack,Shock | AdditionalDescription$ Text.
SVar:Rummage:DB$ Draw | ValidTgts$ Opponent | TargetUnique$ True | NumCards$ 2 | SubAbility$ Pay | SpellDescription$ Text.
SVar:Pay:DB$ Discard | Defined$ ParentTarget | Mode$ Random | NumCards$ 2
SVar:Crack:DB$ Sacrifice | ValidTgts$ Opponent | TargetUnique$ True | SacValid$ Artifact.!token | SpellDescription$ Text. | SacMessage$ nontoken artifact
SVar:Shock:DB$ DealDamage | ValidTgts$ Opponent | TargetUnique$ True | NumDmg$ Cards | SpellDescription$ Text.
SVar:Cards:TargetedPlayer$CardsInHand
SVar:Seats:PlayerCountOpponents$Amount
Oracle:Whenever this creature attacks or dies, choose one or more. Each mode must target a different player. Target opponent draws two cards, then discards two cards at random.";
const KILL: &str = "Name:Test Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BOX: &str = "Name:Test Box\nManaCost:2\nTypes:Artifact\nOracle:";
const MIRROR: &str = "Name:Test Mirror\nManaCost:1\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered.YouCtrl | ValidTgts$ Card,Emblem | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target triggered ability you control. You may choose new targets for the copy.";
const SHIELD: &str = "Name:Test Veil\nManaCost:0\nTypes:Enchantment\nK:Flash\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&[FALCON, KILL, BOX, MIRROR, SHIELD], &[]),
        1608,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C, D] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, SOURCE);
    sc.card(A, Hand, "Test Fall");
    sc
}
fn dies(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.cast("Test Fall").target(SOURCE).pay().pass_all();
    s
}
fn offered(s: &Script, p: PlayerId) -> bool {
    s.options().contains(&OptionDesc::Target {
        target: Target::Player(p),
    })
}
#[test]
fn choose_different_opponents_and_resolve_in_printed_order() {
    let mut sc = scene();
    sc.card(C, Battlefield, "Test Box");
    sc.cards(D, Hand, &["Island"; 3]);
    let mut s = dies(sc);
    let text = rules_text(s.st.card_def(s.find(A, Graveyard, SOURCE).unwrap())).join(" ");
    assert!(
        text.contains("one or more") && text.contains("different player"),
        "{text}"
    );
    assert_eq!(s.kind(), ChoiceKind::ChooseModes);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 3 });
    s.respond(Response::Pick(vec![2, 0, 1]));
    assert!(!offered(&s, A));
    s.target_player(B);
    assert!(!offered(&s, B) && offered(&s, C) && offered(&s, D));
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.target_player(C);
        assert_eq!(g.options().len(), 1);
        g.target_player(D);
        assert_eq!(g.st.stack[0].modes, [0, 1, 2]);
        g.pass_all().keep_graveyard_order();
        if g.kind() == ChoiceKind::Sacrifice {
            g.pick("sacrifice", |_, _| true);
        }
        assert!(g.st.zones.hands[B.index()].is_empty());
        assert_eq!(g.st.zones.graveyards[B.index()].len(), 2);
        assert!(g.find(C, Graveyard, "Test Box").is_some());
        assert_eq!(g.st.player(D).life, 37);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn count_only_targetable_opponents_even_for_modes_without_a_sacrifice() {
    for count in 0..=3 {
        let mut sc = scene();
        for p in [B, C, D].into_iter().take(count) {
            sc.card(p, Battlefield, "Test Veil");
        }
        let mut s = dies(sc);
        if count == 3 {
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert!(s.st.stack.is_empty());
        } else {
            assert_eq!(
                s.decision().prim,
                Primitive::PickN {
                    min: 1,
                    max: 3 - count
                }
            );
            s.mode(1).target_player(D).pass_all();
            assert!(s.st.stack.is_empty());
        }
    }
}
#[test]
fn a_copy_can_rotate_three_players_and_must_not_duplicate_any() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Mirror");
    sc.cards(B, Hand, &["Island"; 2]);
    let mut s = dies(sc);
    s.respond(Response::Pick(vec![0, 1, 2]));
    s.target_player(B).target_player(C).target_player(D);
    let id = s.st.stack[0].id;
    s.activate("Test Mirror").target_object(id).pay().pass_all();
    s.target_player(C);
    assert!(!offered(&s, C) && offered(&s, D) && offered(&s, B));
    s.target_player(D);
    assert_eq!(s.st.stack[1].modes, [0, 1, 2]);
    assert_eq!(
        s.st.stack[1].all_targets().copied().collect::<Vec<_>>(),
        vec![Target::Player(C), Target::Player(D), Target::Player(B)]
    );
    s.pass_all().keep_graveyard_order();
    assert_eq!(s.st.player(B).life, 38);
    assert_eq!(s.st.zones.graveyards[C.index()].len(), 2);
}
#[test]
fn reject_inconsistent_filters_or_mode_bounds() {
    for bad in [
        FALCON.replacen("ValidTgts$ Opponent", "ValidTgts$ Player", 1),
        FALCON.replacen("TargetUnique$ True", "TargetUnique$ False", 1),
        FALCON.replace("MinCharmNum$ 1", "MinCharmNum$ 0"),
        FALCON.replace("PlayerCountOpponents$Amount", "PlayerCountPlayers$Amount"),
        FALCON.replace("Choices$ Rummage", "Optional$ True | Choices$ Rummage"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn a_lost_attack_target_does_not_suppress_the_other_chosen_mode() {
    let mut sc = scene();
    sc.turn(A, Step::BeginningOfCombat);
    sc.card(B, Hand, "Test Veil");
    sc.cards(C, Hand, &["Swamp"; 3]);
    let mut s = Script::new(sc.build());
    let attacker = s.find(A, Battlefield, SOURCE).unwrap();
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: D,
        }
    });
    s.respond(Response::Pick(vec![0, 2]));
    s.target_player(B).target_player(C);
    s.pass().cast("Test Veil").pay().pass_all().pass_all();
    assert_eq!(s.st.player(B).drawn_this_turn, 0);
    assert_eq!(s.st.player(C).life, 37);
}
