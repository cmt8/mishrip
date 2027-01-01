//! D-2100. Control of Equipment, unreplaced draws and attachment.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, events::LossReason,
    layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Ink Spear";
const BIRD: &str = "Test Ink Swift";
const GEAR: &str = "Name:Test Ink Spear\nManaCost:2\nTypes:Artifact Equipment\nK:Equip:Discard<1/Card>\n\
R:Event$ GameLoss | ActiveZones$ Battlefield | ValidPlayer$ You | ValidLoseReason$ LifeReachedZero | Layer$ CantHappen | IsPresent$ Card.Self+AttachedTo Creature | Description$ Text.\n\
T:Mode$ Attacks | ValidCard$ Creature.EquippedBy | Execute$ Read | TriggerDescription$ Text.\n\
SVar:Read:DB$ Draw | Reveal$ True | RememberDrawn$ True | SubAbility$ Boon\n\
SVar:Boon:DB$ Pump | Defined$ TriggeredAttackerLKICopy | NumAtt$ +N | NumDef$ +N | SubAbility$ Toll\n\
SVar:Toll:DB$ LoseLife | LifeAmount$ N | Defined$ You | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\n\
SVar:N:Remembered$CardManaCost\nOracle:Whenever equipped creature attacks, draw a card, reveal it and lose life equal to its mana value.\\nEquip—Discard a card.";
const SWIFT: &str = "Name:Test Ink Swift\nManaCost:2 G\nTypes:Creature Bird\nPT:1/2\nOracle:";
const SAND: &str =
    "Name:Test Ink Flea\nManaCost:1\nTypes:Creature Insect\nPT:1/1\nK:Dredge:1\nOracle:Dredge 1";
const TWICE: &str = "Name:Test Ink Well\nManaCost:2\nTypes:Enchantment\n\
R:Event$ Draw | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ Draw | Defined$ You | NumCards$ 2\nOracle:Text.";
const REMOVE: &str = "Name:Test Ink Spill\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn scene(active: PlayerId) -> (Scenario, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GEAR, SWIFT, SAND, TWICE, REMOVE], &[]),
        2100,
    );
    sc.turn(active, Step::BeginningOfCombat);
    sc.library(B, "Forest", 7);
    sc.card(active, Hand, "Test Ink Spill");
    let gear = sc.card(A, Battlefield, NAME);
    let bird = sc.card(active, Battlefield, BIRD);
    sc.attach(gear, bird);
    (sc, gear, bird)
}
fn attack(s: &mut Script, bird: ObjectId) {
    s.pass_all().pick(
        "attack",
        |_, o| matches!(o,OptionDesc::Attack{attacker,..} if *attacker==bird),
    );
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].controller, A);
}
fn reveals(s: &Script) -> usize {
    s.count(|e| matches!(e,Event::Revealed{player:A,cards} if cards.len()==1))
}
fn power(s: &Script, id: ObjectId) -> i32 {
    chars(&s.st, id).power.unwrap()
}
#[test]
fn cr_301_5d_the_equipment_controller_draws_and_the_attacker_receives_the_bonus() {
    for active in [A, B] {
        let (mut sc, gear, bird) = scene(active);
        sc.library(A, BIRD, 4);
        sc.life(A, 1);
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(gear)).join(" ");
        assert!(
            words.contains("attached to a creature") && words.contains("mana value"),
            "{words}"
        );
        attack(&mut s, bird);
        s.pass_all();
        assert_eq!(power(&s, bird), 4);
        assert_eq!(chars(&s.st, bird).toughness, Some(5));
        assert_eq!(s.st.player(A).life, -2);
        assert_eq!(s.st.player(A).drawn_this_turn, 1);
        assert_eq!(s.st.player(B).life, 40);
        assert_eq!(reveals(&s), 1);
        assert!(s.st.in_game(A));
        s.cast("Test Ink Spill").target_object(bird).pass_all();
        assert_eq!(
            s.count(|e| matches!(
                e,
                Event::PlayerLost {
                    player: A,
                    reason: LossReason::ZeroLife
                }
            )),
            1
        );
    }
}
#[test]
fn cr_113_7a_losing_the_attacker_or_the_equipment_before_resolution_does_not_cancel_the_draw() {
    for remove_host in [false, true] {
        let (mut sc, gear, bird) = scene(A);
        sc.library(A, BIRD, 4);
        let mut s = Script::new(sc.build());
        attack(&mut s, bird);
        s.cast("Test Ink Spill")
            .target_object(if remove_host { bird } else { gear })
            .pass_all()
            .pass_all();
        assert_eq!(s.st.player(A).life, 37);
        assert_eq!(reveals(&s), 1);
        if !remove_host {
            assert_eq!(power(&s, bird), 4);
        }
    }
}
#[test]
fn cr_121_6c_doubling_the_draw_reveals_neither_card() {
    let (mut sc, _, bird) = scene(A);
    sc.library(A, BIRD, 4);
    sc.card(A, Battlefield, "Test Ink Well");
    let mut s = Script::new(sc.build());
    attack(&mut s, bird);
    s.pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 2);
    assert_eq!(s.st.player(A).life, 40);
    assert_eq!(reveals(&s), 0);
    assert_eq!(power(&s, bird), 1);
}
#[test]
fn cr_121_6c_choosing_dredge_and_declining_it_have_different_follow_ups_after_resume() {
    for dredge in [false, true] {
        let (mut sc, _, bird) = scene(A);
        sc.library(A, BIRD, 4);
        sc.card(A, Graveyard, "Test Ink Flea");
        let mut s = Script::new(sc.build());
        attack(&mut s, bird);
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pick("dredge?", |_, o| {
                if dredge {
                    matches!(o, OptionDesc::Dredge { .. })
                } else {
                    *o == OptionDesc::Decline
                }
            });
            assert_eq!(g.st.player(A).life, if dredge { 40 } else { 37 });
            assert_eq!(reveals(g), usize::from(!dredge));
            assert_eq!(power(g, bird), if dredge { 1 } else { 4 });
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn drawing_a_land_still_reveals_and_empty_library_loss_is_not_protected() {
    for filled in [false, true] {
        let (mut sc, _, bird) = scene(A);
        if filled {
            sc.library(A, "Forest", 2);
        }
        let mut s = Script::new(sc.build());
        attack(&mut s, bird);
        s.pass_all();
        assert_eq!(reveals(&s), usize::from(filled));
        assert_eq!(
            s.count(|e| matches!(
                e,
                Event::PlayerLost {
                    player: A,
                    reason: LossReason::DrewFromEmptyLibrary
                }
            )),
            usize::from(!filled)
        );
        if filled {
            assert_eq!(power(&s, bird), 1);
            assert_eq!(s.st.player(A).life, 40);
        }
    }
}
#[test]
fn reject_an_unbound_value_different_recipient_or_unsupported_restriction() {
    assert!(
        forge_test_blockers(GEAR).is_empty(),
        "{:?}",
        forge_test_blockers(GEAR)
    );
    for bad in [
        GEAR.replace("LifeAmount$ N", "LifeAmount$ 3"),
        GEAR.replace("Creature.EquippedBy", "Creature.YouCtrl"),
        GEAR.replace("AttachedTo Creature", "AttachedTo Artifact"),
        GEAR.replace("Remembered$CardManaCost", "Remembered$CardPower"),
        GEAR.replace("NumDef$ +N", "NumDef$ +2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
