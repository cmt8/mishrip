//! D-1824. Untargeted stack effects inspect the group on resolution.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const MODES:&str="Name:Test Sky Routes
ManaCost:0
Types:Instant
A:SP$ Charm | Choices$ Stop,Turn,Hide
SVar:Stop:DB$ Counter | Defined$ ValidStack Spell.Other | SpellDescription$ Text.
SVar:Turn:DB$ PumpAll | ValidCards$ Creature | KW$ HIDDEN CARDNAME's power and toughness are switched | SpellDescription$ Text.
SVar:Hide:DB$ Effect | StaticAbilities$ Safe | SpellDescription$ Text.
SVar:Safe:Mode$ CantBlockBy | ValidAttacker$ Creature | Description$ Text.
Oracle:Choose one —\\n• Counter all other spells.\\n• Switch each creature's power and toughness until end of turn.\\n• Creatures can't be blocked this turn.";
const STOP: &str = "Name:Test Later Silence\nManaCost:0\nTypes:Instant\nA:SP$ Counter | Defined$ ValidStack Activated.OppCtrl,Triggered.OppCtrl\nOracle:Counter all abilities your opponents control.";
const SWEEP:&str="Name:Test Empty Sky
ManaCost:0
Types:Instant
A:SP$ ChangeZoneAll | ChangeType$ Card.Other | Origin$ Stack | Destination$ Exile | SubAbility$ Remove | SpellDescription$ Text.
SVar:Remove:DB$ Counter | Defined$ ValidStack Activated,Triggered
Oracle:Exile all other spells and counter all abilities.";
const READ: &str = "Name:Test Unread Air
ManaCost:0
Types:Instant
A:SP$ Counter | Defined$ ValidStack Spell.Other | RememberCountered$ True | SubAbility$ Study
SVar:Study:DB$ Draw | NumCards$ N | SubAbility$ End
SVar:N:Remembered$Amount
SVar:End:DB$ Cleanup | ClearRemembered$ True
Oracle:Counter all other spells. Draw a card for each spell countered this way.";
const MAKE:&str="Name:Test Gather Hail
ManaCost:0
Types:Instant
A:SP$ Counter | Defined$ ValidStack Spell.OppCtrl,Activated.OppCtrl,Triggered.OppCtrl | RememberCounteredSA$ True | SubAbility$ Hail
SVar:Hail:DB$ Token | TokenAmount$ N | TokenScript$ test_hail | SubAbility$ End
SVar:N:Count$RememberedSize
SVar:End:DB$ Cleanup | ClearRemembered$ True
Oracle:Counter all spells and abilities your opponents control. Create that many tokens.";
const TOKEN: &str = "Name:Test Hail\nManaCost:no cost\nTypes:Creature Elemental\nPT:1/1\nOracle:";
const SPELL: &str = "Name:Test Sun Rain\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2\nOracle:You gain 2 life.";
const PROTECTED: &str = "Name:Test Safe Rain\nManaCost:0\nTypes:Instant\nR:Event$ Counter | ValidCard$ Card.Self | ValidSA$ Spell | Layer$ CantHappen | Description$ Text.\nA:SP$ GainLife | LifeAmount$ 3\nOracle:This spell can't be countered.\\nYou gain 3 life.";
const BELL: &str = "Name:Test Snow Bell\nManaCost:0\nTypes:Artifact\nA:AB$ GainLife | Cost$ T | LifeAmount$ 4\nOracle:Text.";
const CREATURE: &str = "Name:Test Snow Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/3\nT:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Heal | TriggerDescription$ Text.\nSVar:Heal:DB$ GainLife | LifeAmount$ 5\nOracle:Text.";
const MIRROR: &str = "Name:Test Rain Mirror\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | TargetType$ Spell | ValidTgts$ Instant,Sorcery | SpellDescription$ Text.\nOracle:Text.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[
                MODES, STOP, SWEEP, READ, MAKE, SPELL, PROTECTED, BELL, CREATURE, MIRROR,
            ],
            &[("test_hail", TOKEN)],
        ),
        1824,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 7);
        sc.card(p, Battlefield, "Test Snow Bell");
    }
    sc
}
fn counters(s: &Script) -> usize {
    s.events
        .iter()
        .filter(|e| matches!(e, Event::Countered { .. }))
        .count()
}

#[test]
fn cr_701_6_all_other_spells_from_both_sides_excluding_abilities_and_protected_spells() {
    let mut sc = setup();
    sc.cards(A, Hand, &["Test Sun Rain", "Test Sky Routes"]);
    sc.card(B, Hand, "Test Sun Rain");
    sc.card(C, Hand, "Test Safe Rain");
    let mut s = Script::new(sc.build());
    let id = s.find(A, Hand, "Test Sky Routes").unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ").to_lowercase();
    assert!(
        text.contains("all other spells") && text.contains("switch") && text.contains("block"),
        "{text}"
    );
    s.cast("Test Sun Rain")
        .activate("Test Snow Bell")
        .pass()
        .cast("Test Sun Rain")
        .pass()
        .cast("Test Safe Rain")
        .pass()
        .cast("Test Sky Routes")
        .mode(0);
    assert_eq!(s.st.stack.len(), 5);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pass_all();
        assert_eq!(g.st.stack.len(), 2);
        assert_eq!(counters(g), 2);
        for p in [A, B] {
            assert!(g.find(p, Graveyard, "Test Sun Rain").is_some());
        }
        assert!(g.find(A, Graveyard, "Test Sky Routes").is_some());
        g.pass_all().pass_all();
        assert_eq!(g.st.player(C).life, 43);
        assert_eq!(g.st.player(A).life, 44);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn cr_701_13_exile_ignores_counter_protection_and_counters_only_abilities() {
    let mut sc = setup();
    sc.cards(A, Hand, &["Test Snow Fox", "Test Empty Sky"]);
    sc.card(B, Hand, "Test Safe Rain");
    let mut s = Script::new(sc.build());
    s.cast("Test Snow Fox")
        .pass_all()
        .pass()
        .activate("Test Snow Bell")
        .cast("Test Safe Rain")
        .pass()
        .pass()
        .cast("Test Empty Sky")
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(counters(&s), 2);
    assert!(s.find(B, Exile, "Test Safe Rain").is_some());
    assert!(s.find(A, Graveyard, "Test Empty Sky").is_some());
    assert_eq!(s.st.player(A).life, 40);
}

#[test]
fn counter_only_opposing_abilities_preserves_spells_and_own_activations() {
    let mut sc = setup();
    sc.card(A, Hand, "Test Snow Fox");
    sc.cards(B, Hand, &["Test Sun Rain", "Test Later Silence"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Snow Fox")
        .pass_all()
        .activate("Test Snow Bell")
        .pass()
        .activate("Test Snow Bell")
        .cast("Test Sun Rain")
        .cast("Test Later Silence")
        .pass_all();
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(counters(&s), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 40);
    assert_eq!(s.st.player(B).life, 46);
}

#[test]
fn cr_707_10_spell_copies_count_and_uncounterable_spells_do_not() {
    let mut sc = setup();
    sc.cards(
        A,
        Hand,
        &[
            "Test Sun Rain",
            "Test Rain Mirror",
            "Test Safe Rain",
            "Test Unread Air",
        ],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Sun Rain");
    let id = s.st.stack[0].id;
    s.cast("Test Rain Mirror").target_object(id).pass_all();
    assert_eq!(s.st.stack.len(), 2);
    s.cast("Test Safe Rain").cast("Test Unread Air").pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(counters(&s), 2);
    assert_eq!(s.st.player(A).drawn_this_turn, 2);
}

#[test]
fn count_successes_across_kinds_and_multiple_opponents() {
    let mut sc = setup();
    sc.cards(A, Hand, &["Test Sun Rain", "Test Gather Hail"]);
    sc.card(B, Hand, "Test Sun Rain");
    sc.card(C, Hand, "Test Safe Rain");
    let mut s = Script::new(sc.build());
    s.cast("Test Sun Rain")
        .pass()
        .cast("Test Sun Rain")
        .pass()
        .activate("Test Snow Bell")
        .cast("Test Safe Rain")
        .pass()
        .cast("Test Gather Hail")
        .pass_all();
    assert_eq!(counters(&s), 2);
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.st.object(id).is_token)
            .count(),
        2
    );
}

#[test]
fn cr_700_2_other_modes_switch_stats_or_prevent_blocks_without_countering() {
    for mode in [1, 2] {
        let mut sc = setup();
        let id = sc.card(A, Battlefield, "Test Snow Fox");
        sc.card(B, Battlefield, "Test Snow Fox");
        sc.card(A, Hand, "Test Sky Routes");
        let mut s = Script::new(sc.build());
        s.cast("Test Sky Routes").mode(mode).pass_all();
        assert_eq!(chars(&s.st, id).power, Some(if mode == 1 { 3 } else { 1 }));
        s.pass_all().pass_all();
        assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
        s.pick("attack", |_, o| {
            matches!(o, OptionDesc::Attack { defender: B, .. })
        })
        .pass_all();
        assert_eq!(s.kind() == ChoiceKind::DeclareBlockers, mode == 1);
        assert_eq!(counters(&s), 0);
    }
}
#[test]
fn empty_or_fully_protected_group_is_legal_and_draws_nothing() {
    let mut sc = setup();
    sc.cards(
        A,
        Hand,
        &["Test Unread Air", "Test Unread Air", "Test Safe Rain"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Unread Air").pass_all();
    assert!(s.st.stack.is_empty());
    s.cast("Test Safe Rain").cast("Test Unread Air").pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.player(A).drawn_this_turn, 0);
    assert_eq!(counters(&s), 0);
}

#[test]
fn reject_incomplete_groups_and_unrelated_counts() {
    for bad in [
        MODES.replace("Spell.Other", "Spell"),
        MODES.replace("Spell.Other", "Spell.Other | ValidTgts$ Card"),
        MODES.replace("Spell.Other", "Spell.Other | Destination$ Exile"),
        STOP.replace("Activated.OppCtrl,Triggered.OppCtrl", "Activated.OppCtrl"),
        READ.replace("Remembered$Amount", "Count$YourLifeTotal"),
        READ.replace("RememberCountered$ True", "RememberCounteredSA$ True"),
        READ.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        SWEEP.replace("Card.Other", "Card"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2210. Overload removes targets but keeps the control restriction.
const FLOOD: &str = "Name:Test Northern Tide
ManaCost:0
Types:Instant
A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card.YouDontCtrl
K:Overload:1
Oracle:Text.";

#[test]
fn cr_702_96b_overload_counters_only_spells_controlled_by_other_players() {
    for overload in [false, true] {
        let mut sc = Scenario::new(
            GameConfig::commander(3),
            forge_test_catalog(&[FLOOD, SPELL, PROTECTED, BELL], &[]),
            2210,
        );
        for p in [A, B, C] {
            sc.library(p, "Plains", 10);
            sc.card(p, Hand, "Test Sun Rain");
        }
        sc.turn(A, Step::PrecombatMain);
        sc.card(A, Battlefield, "Plains");
        sc.card(B, Battlefield, "Test Snow Bell");
        sc.card(C, Hand, "Test Safe Rain");
        let tide = sc.card(A, Hand, "Test Northern Tide");
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(tide)).join(" ").to_lowercase();
        assert!(
            words.contains("target spell an opponent controls") && words.contains("overload"),
            "{words}"
        );
        assert!(s.can_cast_with("Test Northern Tide"));
        assert!(!s.can_cast("Test Northern Tide"));
        s.cast("Test Sun Rain");
        assert!(!s.can_cast("Test Northern Tide"));
        s.pass()
            .activate("Test Snow Bell")
            .cast("Test Sun Rain")
            .pass()
            .cast("Test Sun Rain")
            .cast("Test Safe Rain")
            .pass();
        let foe = s.st.stack[2].id;
        if overload {
            s.cast_with("Test Northern Tide").pay();
            assert!(s.st.stack.last().unwrap().all_targets().next().is_none());
        } else {
            s.cast("Test Northern Tide");
            assert_eq!(s.options().len(), 3);
            s.target_object(foe).pay();
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(g.st.stack.len(), if overload { 3 } else { 4 });
            assert!(g.find(B, Graveyard, "Test Sun Rain").is_some());
            assert_eq!(g.find(C, Graveyard, "Test Sun Rain").is_some(), overload);
            while !g.st.stack.is_empty() {
                g.pass_all();
            }
            assert_eq!(g.st.player(A).life, 42);
            assert_eq!(g.st.player(B).life, 44);
            assert_eq!(g.st.player(C).life, if overload { 43 } else { 45 });
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
    for bad in [
        FLOOD.replace("Card.YouDontCtrl", "Card.YouCtrl"),
        FLOOD.replace("Card.YouDontCtrl", "Card.YouDontCtrl | UnlessCost$ 1"),
        FLOOD.replace("TargetType$ Spell", "TargetType$ Ability"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
