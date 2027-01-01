//! D-235. Invented Forge scripts. See docs/rules-notes/d235-plot.md.

use card_model::{AbilityDef, AltKind, Color};
use engine_core::objects::SpecialExile;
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
const BOOST: &str = "Name:Test Spring Plans\nManaCost:6 R\nTypes:Instant\nK:Plot:1 G\n\
    A:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:You gain 3 life.\\nPlot {1}{G}";
const CHEAP: &str = "Name:Test Simple Rest\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const CAPTAIN: &str = "Name:Test Staged Entrance\nManaCost:5 U\nTypes:Creature Soldier\nPT:2/2\nK:Plot:G\n\
    T:Mode$ BecomesPlotted | ValidCard$ Card.Self | TriggerZones$ Exile | Execute$ Hit | TriggerDescription$ Text.\n\
    SVar:Hit:DB$ DealDamage | ValidTgts$ Any | NumDmg$ 2\nOracle:When this card becomes plotted, it deals 2 damage to any target.\\nPlot {G}";

fn scenario(extra: &[&str]) -> Scenario {
    let mut cards = vec![BOOST, CHEAP, CAPTAIN];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        235,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc
}
fn can_plot(s: &Script, object: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::Plot{card,..} if *card==object))
}
fn choose(s: &mut Script, object: ObjectId) {
    s.pick(
        "plot",
        |_, o| matches!(o,OptionDesc::Plot{card,..} if *card==object),
    );
}
fn to_step(s: &mut Script, p: PlayerId, step: Step) {
    for _ in 0..120 {
        if s.st.turn.active == p && s.st.turn.step == step && s.kind() == ChoiceKind::Priority {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            kind => panic!("unexpected {kind:?}"),
        };
    }
    panic!("never reached {step:?}");
}

#[test]
fn the_special_action_is_public_and_the_later_cast_is_free_even_for_an_instant() {
    let mut sc = scenario(&[]);
    let lands = sc.cards(P0, Zone::Battlefield, &["Forest"; 3]);
    let id = sc.card(P0, Zone::Hand, "Test Spring Plans");
    sc.card(P0, Zone::Hand, "Test Simple Rest");
    let mut s = Script::new(sc.build());
    let turn = s.st.turn.turn_number;
    let identity = card_model::color_identity(s.st.card_def(id));
    assert!(identity.contains(&Color::Green) && identity.contains(&Color::Red));
    assert!(!s.can_cast_with("Test Spring Plans"));
    choose(&mut s, id);
    let exiled = s.find(P0, Zone::Exile, "Test Spring Plans").unwrap();
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    assert!(s.st.object(exiled).special_exile.is_none());
    let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pay();
        assert_eq!(
            g.st.object(exiled).special_exile,
            Some(SpecialExile::Plotted { turn })
        );
        assert_eq!(
            player_view(&g.st, P1).exile[0].special_exile,
            Some(SpecialExile::Plotted { turn })
        );
        assert_eq!(
            g.count(|e| matches!(e, Event::ManaPaid { amount: 2, .. })),
            1
        );
        assert_eq!(
            g.count(|e| matches!(e,Event::Plotted{object} if *object==exiled)),
            1
        );
        assert!(g.st.stack.is_empty());
        assert_eq!((g.who(), g.kind()), (P0, ChoiceKind::Priority));
        assert!(!g.can_cast_with("Test Spring Plans"));
        to_step(g, P0, Step::PostcombatMain);
        assert!(!g.can_cast_with("Test Spring Plans"));
        to_step(g, P1, Step::PrecombatMain);
        g.pass();
        assert!(!g.can_cast_with("Test Spring Plans"));
        to_step(g, P0, Step::Upkeep);
        assert!(!g.can_cast_with("Test Spring Plans"));
        to_step(g, P0, Step::PrecombatMain);
        g.cast("Test Simple Rest").pay();
        assert!(!g.can_cast_with("Test Spring Plans"));
        g.pass_all();
        assert!(!g.can_cast("Test Spring Plans"));
        g.cast_with("Test Spring Plans").pay();
        let spell = g.st.stack[0].id;
        assert_eq!(g.st.object(spell).arrived.cast.unwrap().from, Zone::Exile);
        assert!(g.st.object(spell).special_exile.is_none());
        assert!(lands.iter().all(|l| !g.st.object(*l).tapped));
        g.pass_all();
        assert_eq!(g.st.player(P0).life, 44);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn plotting_requires_mana_and_sorcery_timing_and_never_targets() {
    for n in [1, 2] {
        let mut sc = scenario(&[]);
        sc.cards(P0, Zone::Battlefield, &["Forest"; 2][..n]);
        let id = sc.card(P0, Zone::Hand, "Test Spring Plans");
        sc.card(P0, Zone::Hand, "Test Simple Rest");
        let mut s = Script::new(sc.build());
        assert_eq!(can_plot(&s, id), n == 2);
        s.cast("Test Simple Rest").pay();
        assert!(!can_plot(&s, id));
        s.pass_all();
        to_step(&mut s, P0, Step::BeginningOfCombat);
        assert!(!can_plot(&s, id));
        to_step(&mut s, P1, Step::PrecombatMain);
        s.pass();
        assert!(!can_plot(&s, id));
    }
}

#[test]
fn plotting_is_independent_of_spell_legality_but_the_cast_obeys_it() {
    let lock = "Name:Test Timing Lock\nManaCost:0\nTypes:Artifact\nS:Mode$ CantBeCast | ValidCard$ Card.nonCreature | Caster$ Player | Description$ Text.\nOracle:Text.";
    let removal = "Name:Test Delayed Fall\nManaCost:4 B\nTypes:Sorcery\nK:Plot:G\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.\\nPlot {G}";
    for (locked, target) in [(true, true), (false, false), (false, true)] {
        let mut sc = scenario(&[lock, removal]);
        sc.card(P0, Zone::Battlefield, "Forest");
        if locked {
            sc.card(P1, Zone::Battlefield, "Test Timing Lock");
        }
        if target {
            sc.card(P1, Zone::Battlefield, "Test Staged Entrance");
        }
        let id = sc.card(P0, Zone::Hand, "Test Delayed Fall");
        let mut s = Script::new(sc.build());
        choose(&mut s, id);
        s.pay();
        to_step(&mut s, P0, Step::Upkeep);
        to_step(&mut s, P0, Step::PrecombatMain);
        assert_eq!(s.can_cast_with("Test Delayed Fall"), target && !locked);
        if target && !locked {
            s.cast_with("Test Delayed Fall")
                .target("Test Staged Entrance")
                .pay()
                .pass_all();
            assert!(
                s.find(P1, Zone::Graveyard, "Test Staged Entrance")
                    .is_some()
            );
        }
    }
}

#[test]
fn the_exile_trigger_targets_after_payment_and_does_not_fire_on_cast() {
    let mut sc = scenario(&[]);
    sc.card(P0, Zone::Battlefield, "Forest");
    let id = sc.card(P0, Zone::Hand, "Test Staged Entrance");
    let mut s = Script::new(sc.build());
    choose(&mut s, id);
    s.pay();
    assert!(matches!(s.kind(), ChoiceKind::ChooseTargets { .. }));
    let exiled = s.find(P0, Zone::Exile, "Test Staged Entrance").unwrap();
    assert!(s.st.object(exiled).special_exile.is_some());
    s.target_player(P1).pass_all();
    assert_eq!(s.st.player(P1).life, 38);
    to_step(&mut s, P0, Step::Upkeep);
    to_step(&mut s, P0, Step::PrecombatMain);
    s.cast_with("Test Staged Entrance").pay().pass_all();
    assert!(s.st.stack.is_empty());
    assert!(
        s.find(P0, Zone::Battlefield, "Test Staged Entrance")
            .is_some()
    );
}

#[test]
fn casting_still_pays_additional_costs_and_only_for_the_plotted_object() {
    let toll = "Name:Test Slow Recovery\nManaCost:3 G\nTypes:Sorcery\nK:Plot:G\n\
        A:SP$ GainLife | Cost$ 3 G PayLife<2> | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.\\nPlot {G}";
    let mut sc = scenario(&[toll]);
    sc.card(P0, Zone::Battlefield, "Forest");
    let id = sc.card(P0, Zone::Hand, "Test Slow Recovery");
    let other = sc.card(P0, Zone::Exile, "Test Slow Recovery");
    let mut s = Script::new(sc.build());
    choose(&mut s, id);
    s.pay();
    to_step(&mut s, P0, Step::Upkeep);
    to_step(&mut s, P0, Step::PrecombatMain);
    assert!(!s.has(|_, o| matches!(o,OptionDesc::CastWith{card,..} if *card==other)));
    s.cast_with("Test Slow Recovery").pay();
    assert!(
        matches!(s.st.catalog.ability(s.st.stack[0].alt.unwrap()),AbilityDef::AlternativeCost(a) if matches!(a.kind,AltKind::Plot{..}))
    );
    assert_eq!(s.st.player(P0).life, 38);
    s.pass_all();
    assert_eq!(s.st.player(P0).life, 42);
}

#[test]
fn malformed_or_mismatched_plot_keywords_and_triggers_are_rejected() {
    for bad in [
        BOOST.replace("K:Plot:1 G", "K:Plot:1 R"),
        BOOST.replace("K:Plot:1 G", "K:Plot:X"),
        BOOST.replace("K:Plot:1 G", "K:Plot:1 G\nK:Plot:1 G"),
        BOOST.replace("K:Plot:1 G", "K:Plot:1 G PayLife<2>"),
        CAPTAIN.replace("Card.Self", "Creature.YouCtrl"),
        CAPTAIN.replace("Exile", "Battlefield"),
        CAPTAIN.replace("TriggerZones$ Exile | ", ""),
        CAPTAIN.replace(" | Execute$", " | FirstTime$ True | Execute$"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn plotted_cast_forces_x_to_zero_and_does_not_use_the_cards_other_cost() {
    let x = "Name:Test Planned Rest\nManaCost:X G\nTypes:Sorcery\nK:Plot:G\nK:Flashback:1 G\n\
        A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:You gain X life.\\nPlot {G}\\nFlashback {1}{G}";
    let mut sc = scenario(&[x]);
    sc.cards(P0, Zone::Battlefield, &["Forest"; 3]);
    let id = sc.card(P0, Zone::Hand, "Test Planned Rest");
    let mut s = Script::new(sc.build());
    choose(&mut s, id);
    s.pay();
    to_step(&mut s, P0, Step::Upkeep);
    to_step(&mut s, P0, Step::PrecombatMain);
    assert_eq!(
        s.options()
            .iter()
            .filter(|o| matches!(o, OptionDesc::CastWith { .. }))
            .count(),
        1
    );
    s.cast_with("Test Planned Rest").pay();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.stack[0].x, 0);
    s.pass_all();
    assert_eq!(s.st.player(P0).life, 40);
    assert!(s.find(P0, Zone::Graveyard, "Test Planned Rest").is_some());
    assert!(s.can_cast_with("Test Planned Rest"));
}
