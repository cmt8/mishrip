//! D-2386. CR 118.10, 601.2, 701.23b, 701.59 and 707.10.
use card_model::{OptionalCostKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    mana::ManaType::Green, player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Forest Clue";
const SPELL: &str = "Name:Test Forest Clue\nManaCost:G\nTypes:Sorcery\n\
 S:Mode$ OptionalCost | EffectZone$ All | ValidCard$ Card.Self | ValidSA$ Spell | Cost$ CollectEvidence<5> | Description$ Text.\n\
 A:SP$ ChangeZone | Origin$ Library | Destination$ Hand | ConditionDefined$ Collected | ConditionPresent$ Card | ConditionCompare$ EQ0 | ChangeType$ Land.Basic | SubAbility$ Upgrade | SpellDescription$ Text.\n\
 SVar:Upgrade:DB$ ChangeZone | Origin$ Library | Destination$ Hand | ChangeType$ Land,Creature | ChangeNum$ 1 | ConditionDefined$ Collected | ConditionPresent$ Card\nOracle:Search your library. Reveal that card. Then shuffle.";
const FOX: &str = "Name:Test Forest Fox\nManaCost:3\nTypes:Creature Fox\nPT:2/2\nOracle:";
const BELL: &str = "Name:Test Forest Bell\nManaCost:2\nTypes:Artifact\nOracle:";
const ELF: &str = "Name:Test Forest Elder\nManaCost:6\nTypes:Creature Elf\nPT:2/3\nOracle:";
const TOMB: &str = "Name:Test Forest Tomb\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T ExileFromGrave<1/Card> | Produced$ Any | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Forest Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
fn setup(spell: &str, mana: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[spell, FOX, BELL, ELF, TOMB, COPY], &[]),
        2386,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    sc.card(A, Battlefield, mana);
    sc.cards(
        A,
        Library,
        &[
            "Forest",
            "Test Forest Fox",
            "Test Forest Bell",
            "Test Forest Elder",
        ],
    );
    sc.library(B, "Forest", 5);
    sc.card(B, Graveyard, "Test Forest Elder");
    sc
}
fn pay(s: &mut Script, accept: bool) {
    assert_eq!(
        s.kind(),
        ChoiceKind::PayOptionalCost(OptionalCostKind::CollectEvidence)
    );
    s.pick("evidence", |_, o| {
        if accept {
            matches!(o,OptionDesc::PayCost{cost} if cost.evidence()==Some(5))
        } else {
            *o == OptionDesc::Decline
        }
    });
}
fn choose(s: &mut Script, id: ObjectId) {
    s.pick("card", |_, o| *o == OptionDesc::Card { card: id });
}
fn search(s: &Script, count: usize) {
    assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
    assert_eq!(s.options().len(), count);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    assert!(player_view(&s.st, B).decision.is_none());
}
#[test]
fn insufficient_value_or_declining_uses_one_basic_land_search() {
    for enough in [false, true] {
        let mut sc = setup(SPELL, "Forest");
        sc.cards(
            A,
            Graveyard,
            &["Test Forest Bell", "Test Forest Bell", "Island"],
        );
        if enough {
            sc.card(A, Graveyard, "Test Forest Elder");
        }
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
        assert!(
            text.contains("collect evidence 5") && text.contains("evidence was collected"),
            "{text}"
        );
        s.cast(NAME);
        if enough {
            pay(&mut s, false);
        } else {
            assert_eq!(s.kind(), ChoiceKind::PayMana);
        }
        s.pay().pass_all();
        search(&s, 1);
        s.respond(Response::Pick(vec![]));
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
        assert!(s.st.zones.exile.is_empty());
    }
}
#[test]
fn collect_multiple_cards_allow_extra_and_keep_the_search_private() {
    let mut sc = setup(SPELL, "Forest");
    let ids = sc.cards(
        A,
        Graveyard,
        &[
            "Test Forest Bell",
            "Test Forest Fox",
            "Test Forest Elder",
            "Island",
        ],
    );
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    pay(&mut s, true);
    s.pay();
    assert_eq!(s.kind(), ChoiceKind::CollectEvidence { remaining: 5 });
    assert!(s.decision().validate(&Response::Pick(vec![])).is_err());
    choose(&mut s, ids[0]);
    assert_eq!(s.kind(), ChoiceKind::CollectEvidence { remaining: 3 });
    assert!(s.st.zones.exile.is_empty());
    assert!(!s.options().contains(&OptionDesc::Card { card: ids[0] }));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        choose(g, ids[1]);
        assert_eq!(g.kind(), ChoiceKind::CollectEvidence { remaining: 0 });
        assert_eq!(g.decision().prim, Primitive::PickN { min: 0, max: 2 });
        g.respond(Response::Pick(vec![0, 1])).pass_all();
        assert_eq!(g.st.zones.exile.len(), 4);
        search(g, 3);
        g.pick(
            "creature",
            |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Test Forest Fox"),
        );
        assert!(g.find(A, Hand, "Test Forest Fox").is_some());
        assert_eq!(g.count(|e| matches!(e, Event::Revealed { .. })), 1);
        assert_eq!(g.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn copied_spell_keeps_the_choice_without_another_exile() {
    let mut sc = setup(SPELL, "Forest");
    sc.card(A, Hand, "Test Forest Echo");
    let elder = sc.card(A, Graveyard, "Test Forest Elder");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    pay(&mut s, true);
    s.pay();
    choose(&mut s, elder);
    s.cast("Test Forest Echo").target(NAME).pay().pass_all();
    for _ in 0..2 {
        s.pass_all();
        search(&s, 3);
        s.respond(Response::Pick(vec![]));
    }
    assert_eq!(s.st.zones.exile.len(), 1);
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 2);
}
#[test]
fn mana_activation_cannot_exile_the_only_paying_evidence() {
    for extra in [false, true] {
        let mut sc = setup(SPELL, "Test Forest Tomb");
        sc.cards(A, Graveyard, &["Test Forest Bell", "Test Forest Fox"]);
        let spare = extra.then(|| sc.card(A, Graveyard, "Island"));
        let mut s = Script::new(sc.build());
        s.cast(NAME);
        if let Some(spare) = spare {
            pay(&mut s, true);
            s.tap("Test Forest Tomb", Green);
            assert_eq!(s.kind(), ChoiceKind::ExileFromGraveyard);
            assert_eq!(s.options(), [OptionDesc::Card { card: spare }]);
            let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut saved] {
                choose(g, spare);
                g.pay();
                assert_eq!(g.kind(), ChoiceKind::CollectEvidence { remaining: 5 });
                g.respond(Response::Pick(vec![0]))
                    .respond(Response::Pick(vec![0]))
                    .pass_all();
                search(g, 3);
            }
            assert_eq!(s.st.state_hash(), saved.st.state_hash());
        } else {
            assert_eq!(s.kind(), ChoiceKind::PayMana);
        }
    }
}
#[test]
fn reject_unlinked_or_incomplete_payments_and_searches() {
    assert!(forge_test_blockers(SPELL).is_empty());
    for bad in [
        SPELL.replace("Evidence<5>", "Evidence<0>"),
        SPELL.replace("Evidence<5>", "Evidence<X>"),
        SPELL.replace("EQ0", "GE1"),
        SPELL.replace("ChangeNum$ 1", "ChangeNum$ 2"),
        SPELL.replace("ChangeType$ Land,Creature", "ChangeType$ Card"),
        SPELL.replace("Card.Self", "Card"),
        SPELL
            .lines()
            .filter(|line| !line.starts_with("S:"))
            .collect::<Vec<_>>()
            .join("\n"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn zero_before_threshold_and_rejecting_extra_cards() {
    let mut sc = setup(SPELL, "Forest");
    let ids = sc.cards(
        A,
        Graveyard,
        &["Island", "Test Forest Elder", "Test Forest Bell"],
    );
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    pay(&mut s, true);
    s.pay();
    choose(&mut s, ids[0]);
    assert_eq!(s.kind(), ChoiceKind::CollectEvidence { remaining: 5 });
    choose(&mut s, ids[1]);
    assert_eq!(s.kind(), ChoiceKind::CollectEvidence { remaining: 0 });
    s.respond(Response::Pick(vec![])).pass_all();
    assert_eq!(s.st.zones.exile.len(), 2);
    search(&s, 3);
}

#[test]
fn delve_leaves_a_disjoint_subset_through_the_last_pick() {
    let spell = SPELL.replace("ManaCost:G", "ManaCost:2 G\nK:Delve");
    let mut sc = setup(&spell, "Forest");
    let ids = sc.cards(A, Graveyard, &["Test Forest Elder", "Island", "Island"]);
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    pay(&mut s, true);
    s.pay();
    for i in [1, 2] {
        assert_eq!(s.kind(), ChoiceKind::Delve);
        assert!(!s.options().contains(&OptionDesc::Card { card: ids[0] }));
        choose(&mut s, ids[i]);
    }
    assert_eq!(s.kind(), ChoiceKind::CollectEvidence { remaining: 5 });
    choose(&mut s, ids[0]);
    s.pass_all();
    assert_eq!(s.st.zones.exile.len(), 3);
    search(&s, 3);
}

#[test]
fn escape_and_evidence_require_separate_cards() {
    let spell = SPELL.replace(
        "Types:Sorcery",
        "Types:Sorcery\nK:Escape:G ExileFromGrave<2/Card.Other/other>",
    );
    for can_pay in [false, true] {
        let mut sc = setup(&spell, "Forest");
        sc.card(A, Graveyard, NAME);
        let ids = sc.cards(A, Graveyard, &["Test Forest Elder", "Island"]);
        if can_pay {
            sc.card(A, Graveyard, "Island");
        }
        let mut s = Script::new(sc.build());
        s.cast_with(NAME);
        if can_pay {
            pay(&mut s, true);
            s.pay();
            assert_eq!(s.kind(), ChoiceKind::CollectEvidence { remaining: 5 });
            assert_eq!(s.options(), [OptionDesc::Card { card: ids[0] }]);
            choose(&mut s, ids[0]);
        } else {
            assert_eq!(s.kind(), ChoiceKind::PayMana);
            s.pay();
        }
        assert_eq!(s.kind(), ChoiceKind::ExileFromGraveyard);
        assert_eq!(s.options().len(), 2);
        s.respond(Response::Pick(vec![0, 1])).pass_all();
        search(&s, if can_pay { 3 } else { 1 });
    }
}
