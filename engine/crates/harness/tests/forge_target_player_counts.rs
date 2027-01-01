//! D-1020. Announced player, chosen subtype and a shared count.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const TRIBE: &str = "Name:Test Kin Tax
ManaCost:0
Types:Sorcery
A:SP$ ChooseType | Defined$ You | Type$ Creature | SubAbility$ Read | SpellDescription$ Text.
SVar:Read:DB$ Draw | ValidTgts$ Player | NumCards$ Total | SubAbility$ Pay
SVar:Pay:DB$ LoseLife | Defined$ Targeted | LifeAmount$ Total
SVar:Total:TargetedPlayer$Valid Creature.YouCtrl+ChosenType
Oracle:Choose a creature type. Target player draws a card for each creature of the chosen type they control, then loses that much life.";
const CLOCK: &str = "Name:Test Slow Toll
ManaCost:0
Types:Instant
A:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ N | SpellDescription$ Text.
SVar:N:TargetedPlayer$Valid Artifact.tapped+YouCtrl
Oracle:Text.";
const TAX: &str = "Name:Test Graveside
ManaCost:0
Types:Instant
A:SP$ LoseLife | ValidTgts$ Opponent | LifeAmount$ X | SpellDescription$ Text.
SVar:X:TargetedPlayer$ValidGraveyard Creature.YouOwn/Times.3
Oracle:Text.";
const MOTH:&str="Name:Test Tithe Moth
ManaCost:0
Types:Creature Insect
PT:2/2
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ Read | TriggerDescription$ Text.
SVar:Read:DB$ Draw | Defined$ TriggeredCardController | ValidTgts$ Player | NumCards$ X | SubAbility$ Pay
SVar:Pay:DB$ LoseLife | Defined$ TriggeredCardController | LifeAmount$ X
SVar:X:TargetedPlayer$ValidGraveyard Creature.YouOwn
Oracle:Text.";
const SCOUT:&str="Name:Test Shore Scout
ManaCost:0
Types:Creature Scout
PT:1/1
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Dig | TriggerDescription$ Text.
SVar:Dig:DB$ Mill | NumCards$ 1 | ValidTgts$ Player | SubAbility$ Form
SVar:Form:DB$ Amass | Type$ Orc | Num$ N
SVar:N:TargetedPlayer$ValidGraveyard Instant.YouOwn,Sorcery.YouOwn
Oracle:Text.";
const ELF: &str = "Name:Test Tax Clerk\nManaCost:1\nTypes:Creature Elf\nPT:1/1\nOracle:";
const MASK: &str = "Name:Test Mask\nManaCost:1\nTypes:Artifact Creature Shapeshifter\nPT:1/1\nK:Changeling\nOracle:Changeling";
const CUT: &str = "Name:Test Dusk\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(cards: &[&str]) -> Scenario {
    let mut cards = cards.to_vec();
    cards.extend([ELF, MASK, CUT]);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &cards,
            &[(
                "b_0_0_orc_army",
                "Name:Test Camp\nManaCost:no cost\nColors:black\nTypes:Creature Orc Army\nPT:0/0\nOracle:Text.",
            )],
        ),
        1020,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
#[test]
fn the_controller_chooses_a_type_after_announcing_a_player_and_uses_that_players_count() {
    for (kind, n) in [("Elf", 3), ("Bird", 1)] {
        let mut sc = scene(&[TRIBE]);
        sc.cards(
            B,
            Battlefield,
            &["Test Tax Clerk", "Test Tax Clerk", "Test Mask"],
        );
        sc.card(A, Battlefield, "Test Tax Clerk");
        let spell = sc.card(A, Hand, "Test Kin Tax");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(spell)).join(" ");
        assert!(
            text.contains("target player draws X cards and loses X life")
                && text.contains("chosen type"),
            "{text}"
        );
        s.cast("Test Kin Tax").target_player(B).pass_all();
        assert_eq!(s.who(), A);
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.pick(
                "subtype",
                |_, o| matches!(o,OptionDesc::CreatureType{name} if name.name()==kind),
            );
            assert_eq!(g.st.zones.hands[B.index()].len(), n);
            assert_eq!(g.st.player(B).life, 40 - n as i32);
            assert_eq!(g.st.player(A).life, 40);
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn a_response_can_leave_no_matching_creatures() {
    let mut sc = scene(&[TRIBE]);
    sc.card(B, Battlefield, "Test Tax Clerk");
    sc.cards(A, Hand, &["Test Kin Tax", "Test Dusk"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Kin Tax")
        .target_player(B)
        .cast("Test Dusk")
        .target("Test Tax Clerk")
        .pass_all()
        .pass_all();
    s.pick(
        "Elf",
        |_, o| matches!(o,OptionDesc::CreatureType{name} if name.name()=="Elf"),
    );
    assert_eq!(s.st.player(B).life, 40);
    assert!(s.st.zones.hands[B.index()].is_empty());
}
#[test]
fn tapped_status_and_ownership_are_read_for_the_target_only() {
    let mut sc = scene(&[CLOCK, TAX]);
    let mine = sc.card(A, Battlefield, "Test Mask");
    let theirs = sc.card(B, Battlefield, "Test Mask");
    sc.card(B, Battlefield, "Test Mask");
    sc.tapped(mine);
    sc.tapped(theirs);
    sc.card(A, Graveyard, "Test Tax Clerk");
    sc.cards(B, Graveyard, &["Test Tax Clerk", "Test Mask", "Island"]);
    sc.cards(A, Hand, &["Test Slow Toll", "Test Graveside"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Slow Toll").target_player(B).pass_all();
    assert_eq!(s.st.player(B).life, 39);
    s.cast("Test Graveside").target_player(B).pass_all();
    assert_eq!(s.st.player(B).life, 33);
}
#[test]
fn the_graveyard_count_can_belong_to_a_player_other_than_the_drawer() {
    let mut sc = scene(&[MOTH]);
    sc.card(A, Battlefield, "Test Tithe Moth");
    sc.card(A, Hand, "Test Dusk");
    sc.cards(B, Graveyard, &["Test Tax Clerk", "Test Mask", "Island"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Dusk")
        .target("Test Tithe Moth")
        .pass_all()
        .target_player(B)
        .pass_all();
    assert_eq!(s.st.player(A).life, 38);
    assert_eq!(s.st.player(B).life, 40);
    assert_eq!(s.st.zones.hands[A.index()].len(), 2);
}
#[test]
fn count_both_card_types_including_the_card_milled_by_an_earlier_instruction() {
    let mut sc = scene(&[SCOUT, TRIBE]);
    sc.card(A, Hand, "Test Shore Scout");
    sc.card(A, Graveyard, "Test Dusk");
    sc.cards(B, Graveyard, &["Test Kin Tax", "Test Tax Clerk"]);
    sc.card(B, Library, "Test Dusk");
    let mut s = Script::new(sc.build());
    s.cast("Test Shore Scout")
        .pass_all()
        .target_player(B)
        .pass_all();
    assert!(s.find(B, Graveyard, "Test Dusk").is_some());
    let camp = s.find(A, Battlefield, "Test Camp").unwrap();
    assert_eq!(s.st.object(camp).counters_of(CounterKind::PlusOne), 2);
}
#[test]
fn ambiguous_targets_and_unscoped_counts_are_blocked() {
    for bad in [
        CLOCK.replace("Player |", "Creature |"),
        CLOCK.replace("ValidTgts$ Player", "Defined$ You"),
        CLOCK.replace("Player |", "Player | TargetMax$ 2 |"),
        CLOCK.replace("+YouCtrl", ""),
        TAX.replace("YouOwn", "OppOwn"),
        TAX.replace("ValidGraveyard", "ValidHand"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
