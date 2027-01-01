//! D-1446. See docs/rules-notes/d1446-targeted-graveyard-choice.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Tomb Beacon";
const BEACON:&str="Name:Test Tomb Beacon
ManaCost:2
Types:Artifact
A:AB$ ChangeZone | Cost$ T | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Player | DefinedPlayer$ Targeted | Mandatory$ True | ChangeType$ Card | ChangeNum$ 1 | Hidden$ True | Chooser$ Targeted | SpellDescription$ Text.
A:AB$ ChangeZoneAll | Cost$ 2 Exile<1/CARDNAME> | Origin$ Graveyard | Destination$ Exile | ChangeType$ Card | SubAbility$ More | SpellDescription$ Text.
SVar:More:DB$ Draw
Oracle:Text.\\nText.";
const RESP: &str = "Name:Test Glow\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const VEIL: &str = "Name:Test Tomb Veil\nManaCost:0\nTypes:Enchantment\nK:Flash\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[BEACON, RESP, VEIL], &[]),
        1446,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Battlefield, &[NAME, "Forest", "Forest"]);
    sc
}
#[test]
fn target_chooses_one_of_its_own_cards_including_a_response() {
    let mut sc = scene();
    sc.card(A, Graveyard, "Island");
    sc.card(C, Graveyard, "Swamp");
    let old = sc.card(B, Graveyard, "Plains");
    sc.card(B, Hand, "Test Glow");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
    assert!(
        text.to_lowercase().contains("target player") && text.contains("from their graveyard"),
        "{text}"
    );
    s.activate(NAME)
        .target_player(B)
        .pay()
        .pass()
        .cast("Test Glow")
        .pass_all()
        .pass_all();
    let new = s.find(B, Graveyard, "Test Glow").unwrap();
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::ChooseCards));
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    assert_eq!(s.options().len(), 2);
    for card in [old, new] {
        assert!(s.options().contains(&OptionDesc::Card { card }));
    }
    for picks in [vec![], vec![0, 1]] {
        assert!(s.decision().validate(&Response::Pick(picks)).is_err());
    }
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("new card", |_, o| *o == OptionDesc::Card { card: new });
        assert!(g.find(B, Exile, "Test Glow").is_some());
        assert_eq!(g.st.zones.graveyards[B.index()], [old]);
        assert_eq!(g.st.zones.exile.len(), 1);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn target_may_be_self_and_its_graveyard_may_be_empty() {
    for has_card in [false, true] {
        let mut sc = scene();
        if has_card {
            sc.card(A, Graveyard, "Mountain");
        }
        let mut s = Script::new(sc.build());
        s.activate(NAME).target_player(A).pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.zones.exile.len(), usize::from(has_card));
        assert!(s.st.zones.graveyards[0].is_empty());
    }
}
#[test]
fn the_target_gaining_hexproof_fizzles_the_ability() {
    let mut sc = scene();
    let keep = sc.card(B, Graveyard, "Mountain");
    sc.card(B, Hand, "Test Tomb Veil");
    let mut s = Script::new(sc.build());
    s.activate(NAME)
        .target_player(B)
        .pay()
        .pass()
        .cast("Test Tomb Veil")
        .pass_all()
        .pass_all();
    assert_eq!(s.st.zones.graveyards[1], [keep]);
    assert!(s.st.zones.exile.is_empty());
}
#[test]
fn exile_all_in_response_still_draws_even_with_empty_graveyards() {
    for populated in [false, true] {
        let mut sc = scene();
        if populated {
            for p in [A, B, C] {
                sc.card(p, Graveyard, "Plains");
            }
        }
        let mut s = Script::new(sc.build());
        s.activate(NAME).target_player(B).pay();
        s.pick(
            "exile all",
            |_, o| matches!(o,OptionDesc::ActivateAbility{ability,..} if ability.index==1),
        )
        .pay();
        assert!(s.find(A, Exile, NAME).is_some());
        assert!(s.find(A, Hand, "Forest").is_none());
        s.pass_all().pass_all();
        assert!(s.st.stack.is_empty());
        assert!(s.st.zones.graveyards.iter().all(Vec::is_empty));
        assert_eq!(s.st.zones.exile.len(), if populated { 4 } else { 1 });
        assert!(s.find(A, Hand, "Forest").is_some());
    }
}
#[test]
fn conflicting_or_missing_choosers_stay_blocked() {
    for (from, to) in [
        ("DefinedPlayer$ Targeted", "DefinedPlayer$ You"),
        (" | DefinedPlayer$ Targeted", ""),
        ("Chooser$ Targeted", "Chooser$ You"),
        ("Hidden$ True", "Hidden$ False"),
        ("Mandatory$ True", "Mandatory$ False"),
    ] {
        assert!(
            !forge_test_blockers(&BEACON.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}

#[test]
fn the_activator_sees_the_actual_chosen_card_for_a_follow_up_test() {
    let lantern="Name:Test Spirit Lantern
ManaCost:4
Types:Artifact
A:AB$ ChangeZone | Cost$ T | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Player | DefinedPlayer$ Targeted | Mandatory$ True | ChangeType$ Card | ChangeNum$ 1 | Hidden$ True | Chooser$ Targeted | RememberChanged$ True | SubAbility$ Restore | SpellDescription$ Text.
SVar:Restore:DB$ GainLife | Defined$ You | LifeAmount$ 5 | ConditionDefined$ Remembered | ConditionPresent$ Creature | SubAbility$ Forget
SVar:Forget:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
    let elk = "Name:Test Elk\nManaCost:3\nTypes:Creature Elk\nPT:3/2\nOracle:";
    for creature in [false, true] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[lantern, elk], &[]),
            1446,
        );
        sc.turn(A, Step::PrecombatMain);
        for p in [A, B] {
            sc.library(p, "Island", 8);
        }
        sc.card(A, Battlefield, "Test Spirit Lantern");
        let land = sc.card(B, Graveyard, "Plains");
        let animal = sc.card(B, Graveyard, "Test Elk");
        let chosen = if creature { animal } else { land };
        let mut s = Script::new(sc.build());
        s.activate("Test Spirit Lantern")
            .target_player(B)
            .pay()
            .pass_all();
        assert_eq!(s.who(), B);
        s.pick("exile", |_, o| *o == OptionDesc::Card { card: chosen });
        assert_eq!(s.st.player(A).life, if creature { 45 } else { 40 });
        assert_eq!(s.st.player(B).life, 40);
    }
}
#[test]
fn a_spell_continues_after_an_empty_graveyard_but_needs_a_legal_player() {
    let find = "Name:Test Night Watch\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Opponent | Origin$ Graveyard | Destination$ Exile | DefinedPlayer$ Targeted | Mandatory$ True | ChangeType$ Card | ChangeNum$ 1 | Hidden$ True | Chooser$ Targeted | SubAbility$ Find | SpellDescription$ Text.\nSVar:Find:DB$ Draw\nOracle:Text.";
    for protected in [false, true] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[find, VEIL], &[]),
            1446,
        );
        sc.turn(A, Step::PrecombatMain);
        for p in [A, B] {
            sc.library(p, "Island", 8);
        }
        sc.card(A, Hand, "Test Night Watch");
        sc.card(B, Hand, "Test Tomb Veil");
        let mut s = Script::new(sc.build());
        s.cast("Test Night Watch");
        assert_eq!(s.options().len(), 1);
        s.target_player(B);
        if protected {
            s.pass().cast("Test Tomb Veil").pass_all();
        }
        s.pass_all();
        assert_eq!(s.find(A, Hand, "Island").is_some(), !protected);
    }
}
