//! D-171. CR 702.85 (2026-11-06). Invented scripts.
//! See docs/rules-notes/d171-cascade.md.
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const BEAST: &str =
    "Name:Test River Beast\nManaCost:4\nTypes:Creature Beast\nPT:4/4\nK:Cascade\nOracle:Cascade";
const BIRD: &str =
    "Name:Test River Bird\nManaCost:2\nTypes:Creature Bird\nPT:2/1\nK:Cascade\nOracle:Cascade";
const GIFT: &str = "Name:Test River Gift\nManaCost:R\nTypes:Sorcery\n\
    A:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const BIG: &str = "Name:Test River Giant\nManaCost:7\nTypes:Creature Giant\nPT:7/7\nOracle:";
const STOP: &str = "Name:Test River Stop\nManaCost:0\nTypes:Instant\n\
    A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
fn scenario(extra: &[&str]) -> Scenario {
    let mut cards = vec![BEAST, BIRD, GIFT, BIG, STOP];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        171,
    );
    sc.cards(P0, Zone::Battlefield, &["Forest"; 7]);
    sc.library(P1, "Forest", 8);
    sc.turn(P0, Step::PrecombatMain);
    sc
}
fn cascade(s: &mut Script) {
    s.cast("Test River Beast").pay();
    assert_eq!(s.st.stack[1].facts.amount, 4);
    s.pass_all();
}
fn offer(s: &Script) -> ObjectId {
    assert!(
        matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }),
        "{:?}",
        s.kind()
    );
    let [OptionDesc::Card { card }] = s.options() else {
        panic!("options {:?}", s.options())
    };
    *card
}
fn names(s: &Script, ids: &[ObjectId]) -> Vec<String> {
    ids.iter().map(|&id| s.name(id)).collect()
}

#[test]
fn exile_until_a_cheaper_nonland_then_cast_or_decline_and_shuffle_only_the_rest() {
    for decline in [true, false] {
        let mut sc = scenario(&[]);
        sc.card(P0, Zone::Hand, "Test River Beast");
        let untouched = sc.card(P0, Zone::Library, "Forest");
        sc.cards(
            P0,
            Zone::Library,
            &[
                "Test River Gift",
                "Mountain",
                "Test River Beast",
                "Test River Giant",
                "Plains",
            ],
        );
        let mut s = Script::new(sc.build());
        cascade(&mut s);
        let card = offer(&s);
        assert_eq!(s.name(card), "Test River Gift");
        assert_eq!(s.st.zones.libraries[0], [untouched]);
        assert_eq!(
            names(&s, &s.st.zones.exile),
            [
                "Plains",
                "Test River Giant",
                "Test River Beast",
                "Mountain",
                "Test River Gift"
            ]
        );
        assert_eq!(player_view(&s.st, P1).exile.len(), 5);
        let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            let mut rest = names(g, &g.st.zones.exile);
            if !decline {
                rest.pop();
            }
            let mut rng = g.st.rng.clone();
            rest.reverse();
            rng.shuffle(&mut rest);
            rest.reverse();
            rest.push("Forest".into());
            g.respond(Response::Pick(if decline { vec![] } else { vec![0] }));
            assert_eq!(g.kind(), ChoiceKind::Priority);
            assert!(g.st.zones.exile.is_empty());
            assert_eq!(names(g, &g.st.zones.libraries[0]), rest);
            assert_eq!(g.st.zones.libraries[0].last(), Some(&untouched));
            if !decline {
                assert_eq!(g.st.stack.len(), 2);
                assert_eq!(
                    g.count(|e| matches!(e, Event::CastWhileResolving { free: true, .. })),
                    1
                );
                g.pass_all();
                assert_eq!(g.st.player(P0).life, 43);
            }
            g.pass_all();
            assert!(g.find(P0, Zone::Battlefield, "Test River Beast").is_some());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn a_match_with_no_targets_stops_and_no_match_returns_everything() {
    let kill = "Name:Test River Bite\nManaCost:1\nTypes:Instant\n\
        A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let price = "Name:Test River Bargain\nManaCost:1\nTypes:Instant\n\
        A:SP$ Draw | Cost$ 1 Sac<1/Creature> | NumCards$ 2 | SpellDescription$ Text.\nOracle:Text.";
    for top in [
        "Test River Bite",
        "Test River Bargain",
        "Test River Giant",
        "Forest",
        "",
    ] {
        let mut sc = scenario(&[kill, price]);
        sc.card(P0, Zone::Hand, "Test River Beast");
        let stop = matches!(top, "Test River Bite" | "Test River Bargain");
        if stop {
            sc.card(P0, Zone::Library, "Test River Gift");
        }
        if !top.is_empty() {
            sc.card(P0, Zone::Library, top);
        }
        let mut s = Script::new(sc.build());
        cascade(&mut s);
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.zones.exile.is_empty());
        assert_eq!(s.st.stack.len(), 1);
        if stop {
            assert_eq!(
                names(&s, &s.st.zones.libraries[0]),
                [top, "Test River Gift"]
            );
        } else {
            assert_eq!(s.st.zones.libraries[0].len(), usize::from(!top.is_empty()));
        }
        s.pass_all();
        assert_eq!(s.st.player(P0).life, 40);
    }
}

#[test]
fn x_on_the_stack_sets_the_threshold_even_after_the_spell_is_countered() {
    let source = "Name:Test River Fury\nManaCost:X X G\nTypes:Sorcery\nK:Cascade\n\
        A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
    let x = "Name:Test River Spark\nManaCost:X X X X X X R\nTypes:Instant\n\
        A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
    for hit in ["Test River Beast", "Test River Spark"] {
        let mut sc = scenario(&[source, x]);
        sc.cards(P0, Zone::Hand, &["Test River Fury", "Test River Stop"]);
        sc.card(P0, Zone::Library, hit);
        let mut s = Script::new(sc.build());
        s.cast("Test River Fury").x(2).pay();
        assert_eq!(s.st.stack[1].facts.amount, 5);
        let original = s.st.stack[0].id;
        s.cast("Test River Stop")
            .target_object(original)
            .pay()
            .pass_all();
        assert!(s.find(P0, Zone::Graveyard, "Test River Fury").is_some());
        s.pass_all();
        let id = offer(&s);
        assert_eq!(s.name(id), hit);
        s.respond(Response::Pick(vec![0]));
        assert_eq!(s.st.stack[0].x, 0);
        assert_eq!(
            s.count(|e| matches!(e, Event::CastWhileResolving { free: true, .. })),
            1
        );
    }
}

#[test]
fn nested_cast_triggers_wait_until_unused_cards_are_back() {
    let mut sc = scenario(&[]);
    sc.card(P0, Zone::Hand, "Test River Beast");
    sc.cards(
        P0,
        Zone::Library,
        &["Test River Gift", "Test River Bird", "Forest"],
    );
    let mut s = Script::new(sc.build());
    cascade(&mut s);
    let id = offer(&s);
    assert_eq!(s.name(id), "Test River Bird");
    s.respond(Response::Pick(vec![0]));
    assert_eq!(
        names(&s, &s.st.zones.libraries[0]),
        ["Forest", "Test River Gift"]
    );
    assert!(s.st.zones.exile.is_empty());
    assert_eq!(s.st.stack.len(), 3);
    assert_eq!(s.st.stack[2].facts.amount, 2);
    s.pass_all();
    let gift = offer(&s);
    assert_eq!(s.name(gift), "Test River Gift");
    s.respond(Response::Pick(vec![0]))
        .pass_all()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(P0).life, 43);
    assert!(s.find(P0, Zone::Battlefield, "Test River Beast").is_some());
    assert!(s.find(P0, Zone::Battlefield, "Test River Bird").is_some());
}

#[test]
fn repeated_instances_and_a_copied_trigger_each_cascade_separately() {
    let card = BEAST
        .replace("River Beast", "River Twins")
        .replace("K:Cascade", "K:Cascade\nK:Cascade");
    let prism = "Name:Test River Prism\nManaCost:0\nTypes:Artifact\n\
        A:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered.YouCtrl | ValidTgts$ Card,Emblem | MayChooseTarget$ True | SpellDescription$ Text.\n\
        Oracle:Copy target triggered ability you control. You may choose new targets for the copy.";
    let mut sc = scenario(&[&card, prism]);
    sc.card(P0, Zone::Battlefield, "Test River Prism");
    sc.card(P0, Zone::Hand, "Test River Twins");
    sc.library(P0, "Test River Gift", 3);
    let mut s = Script::new(sc.build());
    s.cast("Test River Twins").pay();
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order(vec![0, 1]));
    }
    assert_eq!(s.st.stack.len(), 3);
    let trigger = s.st.stack[1].id;
    s.activate("Test River Prism")
        .target_object(trigger)
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 4);
    for _ in 0..3 {
        s.pass_all();
        offer(&s);
        s.respond(Response::Pick(vec![0])).pass_all();
    }
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.player(P0).life, 49);
    s.pass_all();
    assert!(s.find(P0, Zone::Battlefield, "Test River Twins").is_some());
}

// CR 709.3–4. Test both halves together to stop, but cast one half.
#[test]
fn split_cards_cost_the_combined_amount_to_find() {
    let split = "Name:Test River East\nManaCost:1\nTypes:Instant\n\
        A:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\n\
        AlternateMode:Split\nOracle:Text.\n\nALTERNATE\n\n\
        Name:Test River West\nManaCost:2\nTypes:Sorcery\n\
        A:SP$ GainLife | LifeAmount$ 5 | SpellDescription$ Text.\nOracle:Text.";
    // CR 702.102a. Exile never offers the combined spell, even if it
    // has fuse and the combined cost is below the cascade threshold.
    for (cheap, fused) in [(true, false), (true, true), (false, false), (false, true)] {
        let split = if fused {
            split.replace("AlternateMode:Split", "K:Fuse\nAlternateMode:Split")
        } else {
            split.to_string()
        };
        let card = if cheap {
            split.to_string()
        } else {
            split.replace("ManaCost:2", "ManaCost:3")
        };
        let mut sc = scenario(&[&card]);
        sc.card(P0, Zone::Hand, "Test River Beast");
        sc.cards(
            P0,
            Zone::Library,
            &["Test River Gift", "Test River East // Test River West"],
        );
        let mut s = Script::new(sc.build());
        cascade(&mut s);
        if cheap {
            assert_eq!(s.options().len(), 2);
            s.cast_face("Test River West").pass_all();
            assert_eq!(s.st.player(P0).life, 45);
        } else {
            let card = offer(&s);
            assert_eq!(s.name(card), "Test River Gift");
        }
    }
}

// CR 712.8, 716.3, 721.3. The front meets the threshold, but each
// face must also be a legal spell of low enough mana value.
#[test]
fn modal_adventure_and_omen_cards_check_the_second_spell_too() {
    for mode in ["Modal", "Adventure", "Omen"] {
        for cost in [1, 4] {
            let subtype = if mode == "Modal" { "" } else { mode };
            let card = format!(
                "Name:Test River Knight\nManaCost:3\nTypes:Creature Human Knight\nPT:3/3\n\
                AlternateMode:{mode}\nOracle:\n\nALTERNATE\n\n\
                Name:Test River Way\nManaCost:{cost}\nTypes:Sorcery {subtype}\n\
                A:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text."
            );
            let mut sc = scenario(&[&card]);
            sc.card(P0, Zone::Hand, "Test River Beast");
            sc.card(P0, Zone::Library, "Test River Knight");
            let mut s = Script::new(sc.build());
            cascade(&mut s);
            if cost < 4 {
                assert_eq!(s.options().len(), 2);
                s.cast_face("Test River Way").pass_all();
                assert_eq!(s.st.player(P0).life, 42);
            } else {
                let id = offer(&s);
                assert_eq!(s.name(id), "Test River Knight");
                s.respond(Response::Pick(vec![0])).pass_all();
                assert!(s.find(P0, Zone::Battlefield, "Test River Knight").is_some());
            }
        }
    }
}

#[test]
fn cascade_only_spells_rebound_and_trigger_on_each_cast() {
    let card = "Name:Test River Loop\nManaCost:3\nTypes:Sorcery\n\
        A:SP$ Pump | StackDescription$ None\nK:Cascade\nK:Rebound\nOracle:Cascade\\nRebound";
    let mut sc = scenario(&[card]);
    let id = sc.card(P0, Zone::Hand, "Test River Loop");
    sc.library(P0, "Test River Gift", 2);
    sc.library(P1, "Forest", 2);
    let mut s = Script::new(sc.build());
    let lines = card_model::describe::rules_text(s.st.card_def(id));
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines.iter().any(|line| line.starts_with("Cascade (")));
    s.cast("Test River Loop").pay().pass_all();
    offer(&s);
    s.respond(Response::Pick(vec![0])).pass_all().pass_all();
    assert_eq!(s.st.player(P0).life, 43);
    assert_eq!(s.st.delayed.len(), 1);
    for _ in 0..120 {
        match s.kind() {
            ChoiceKind::PlayNow { .. } => break,
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            k => panic!("unexpected {k:?}"),
        };
    }
    let id = offer(&s);
    assert_eq!(s.name(id), "Test River Loop");
    s.respond(Response::Pick(vec![0])).pass_all();
    offer(&s);
    s.respond(Response::Pick(vec![0])).pass_all().pass_all();
    assert_eq!(s.st.player(P0).life, 46);
    assert!(s.st.delayed.is_empty());
}

#[test]
fn unsupported_grants_and_inexact_placeholders_stay_blocked() {
    let a = "Name:Test River Fence\nManaCost:1\nTypes:Sorcery\nA:SP$ Pump | StackDescription$ None\nK:Cascade\nOracle:Cascade";
    assert!(forge_test_blockers(a).is_empty());
    for script in [
        BEAST.replace("Cascade","Cascade:2"),
        BEAST.replace("Types:Creature Beast\nPT:4/4","Types:Land").replace("ManaCost:4","ManaCost:no cost"),
        a.replace("K:Cascade",""),
        a.replace("StackDescription$ None","StackDescription$ None | Defined$ Self"),
        a.replace("StackDescription$ None","StackDescription$ Other"),
        "Name:Test River Grant\nManaCost:1\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Card.YouCtrl | AffectedZone$ Stack | AddKeyword$ Cascade | Description$ Text.\nOracle:Text.".into(),
    ]{assert!(!forge_test_blockers(&script).is_empty(),"accepted {script}");}
}

#[test]
fn no_trigger_on_a_spell_copy_and_zero_has_no_match() {
    let source = "Name:Test River Glint\nManaCost:0\nTypes:Instant\nK:Cascade\n\
        A:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let copy = "Name:Test River Mirror\nManaCost:0\nTypes:Instant\n\
        A:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[source, copy]);
    sc.cards(P0, Zone::Hand, &["Test River Glint", "Test River Mirror"]);
    sc.cards(
        P0,
        Zone::Library,
        &["Test River Glint", "Plains", "Test River Gift"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test River Glint").pay();
    let original = s.st.stack[0].id;
    s.cast("Test River Mirror")
        .target_object(original)
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 3);
    s.pass_all().pass_all();
    assert_eq!(s.st.zones.libraries[0].len(), 3);
    assert!(s.st.zones.exile.is_empty());
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.count(|e| matches!(e, Event::Triggered { .. })), 1);
    assert_eq!(
        s.count(|e| matches!(e, Event::LibraryArranged { bottom: 3, .. })),
        1
    );
    s.pass_all();
    assert_eq!(s.st.player(P0).life, 42);
}

#[test]
fn alternative_spell_face_with_no_legal_target_is_not_offered() {
    let card = "Name:Test River Scout\nManaCost:1\nTypes:Creature Elf\nPT:2/2\n\
        AlternateMode:Adventure\nOracle:\n\nALTERNATE\n\n\
        Name:Test River Spite\nManaCost:2\nTypes:Instant Adventure\n\
        A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[card]);
    sc.card(P0, Zone::Hand, "Test River Beast");
    sc.card(P0, Zone::Library, "Test River Scout");
    let mut s = Script::new(sc.build());
    cascade(&mut s);
    let id = offer(&s);
    assert_eq!(s.name(id), "Test River Scout");
}
