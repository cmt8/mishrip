//! D-2400. Invented scripts. See docs/rules-notes/d2400-combat-source-counts.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, GameState, ObjectId, OptionDesc, PlayerId, Response,
    actions::{GameAction, execute},
    events::DamageTarget,
    layers::chars,
    stack::Target,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH: &str = "Name:Test Kite Captain\nManaCost:0\nTypes:Creature Bird\nPT:1/1\n\
 T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Take | TriggerDescription$ Text.\n\
 SVar:Take:DB$ GainControl | ValidTgts$ Permanent.nonLand+ControlledBy Player.wasDealtCombatDamageThisTurnBy Creature.Bird GE3\nOracle:Text.";
const HAWK: &str = "Name:Test Kite Hawk\nManaCost:0\nTypes:Creature Bird\nPT:1/2\nK:Double Strike\nOracle:Double strike";
const CROW: &str = "Name:Test Kite Crow\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nOracle:";
const MIMIC: &str = "Name:Test Kite Mimic\nManaCost:0\nTypes:Creature Shapeshifter\nPT:1/1\nK:Changeling\nOracle:Changeling";
const OX: &str = "Name:Test Kite Ox\nManaCost:1\nTypes:Creature Ox\nPT:1/2\nOracle:";
const WINGS: &str = "Name:Test Kite Wings\nManaCost:1\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature.YouCtrl | AddType$ Bird | Description$ Text.\nOracle:Text.";
const LENS: &str = "Name:Test Kite Lens\nManaCost:1\nTypes:Artifact\nOracle:";
const BACK: &str = "Name:Test Kite Mist\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const STEAL: &str = "Name:Test Kite Raid\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";

fn hit(st: &mut GameState, source: ObjectId, player: PlayerId, combat: bool, amount: u32) {
    execute(
        st,
        GameAction::Damage {
            source,
            target: DamageTarget::Player(player),
            amount,
            combat,
            deathtouch: false,
            infect: false,
            wither: false,
        },
    );
}
fn setup(watch: Option<&str>) -> Scenario {
    let mut cards = vec![HAWK, CROW, MIMIC, OX, WINGS, LENS, BACK, STEAL];
    cards.extend(watch);
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&cards, &[]),
        2400,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 7);
    }
    sc.turn(A, Step::PostcombatMain);
    sc
}
fn target(id: ObjectId) -> OptionDesc {
    OptionDesc::Target {
        target: Target::Object(id),
    }
}

#[test]
fn catalogs_without_the_selector_keep_the_previous_hit_representation() {
    let mut sc = setup(None);
    // Preserve the archived hash under its original decision protocol.
    sc.st.config.decision_version = engine_core::DecisionVersion::V1;
    let hawk = sc.card(A, Battlefield, "Test Kite Hawk");
    let mut st = sc.build();
    hit(&mut st, hawk, B, true, 1);
    let saved = save_json(&st);
    assert!(!saved.contains("combat_sources"));
    assert_eq!(st.state_hash(), load_json(&saved).unwrap().state_hash());
    // Baseline from the same fixture before collecting distinct combat sources.
    assert_eq!(st.state_hash(), 13_884_357_582_943_913_029);
}

fn reach(s: &mut Script, player: PlayerId, step: Step) {
    for _ in 0..150 {
        if s.st.turn.active == player && s.st.turn.step == step && s.kind() == ChoiceKind::Priority
        {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareBlockers | ChoiceKind::DeclareAttackers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("unexpected {other:?}"),
        };
    }
    panic!("did not reach {step:?}");
}

#[test]
fn double_strike_counts_once_and_departure_does_not_erase_a_combat_hit() {
    for third in [false, true] {
        let mut sc = setup(Some(WATCH));
        sc.turn(A, Step::BeginningOfCombat);
        let mut ids = sc.cards(A, Battlefield, &["Test Kite Hawk", "Test Kite Mimic"]);
        if third {
            ids.push(sc.card(A, Battlefield, "Test Kite Crow"));
        }
        sc.cards(
            A,
            Hand,
            &["Test Kite Captain", "Test Kite Mist", "Test Kite Mist"],
        );
        let lens = sc.card(B, Battlefield, "Test Kite Lens");
        sc.card(B, Battlefield, "Forest");
        sc.card(C, Battlefield, "Test Kite Lens");
        let mut s = Script::new(sc.build());
        s.pass_all();
        for &attacker in &ids {
            s.pick("attack B", |_, o| {
                *o == OptionDesc::Attack {
                    attacker,
                    defender: B,
                }
            });
        }
        reach(&mut s, A, Step::PostcombatMain);
        assert_eq!(s.st.player(B).life, if third { 36 } else { 37 });
        s.cast("Test Kite Mist").target_object(ids[0]).pass_all();
        assert!(!s.st.still_there(ids[0]));
        let mut resumed = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut resumed] {
            g.cast("Test Kite Captain").pay().pass_all();
            let captain = g.find(A, Battlefield, "Test Kite Captain").unwrap();
            let text = rules_text(g.st.card_def(captain)).join(" ");
            assert!(
                text.contains("nonland permanent") && text.contains("three or more Birds"),
                "{text}"
            );
            g.pass_all();
            if third {
                assert_eq!(g.options(), [target(lens)]);
                g.target_object(lens).pass_all();
                assert_eq!(chars(&g.st, lens).controller, A);
                g.cast("Test Kite Mist").target_object(captain).pass_all();
            } else {
                assert_eq!(g.kind(), ChoiceKind::Priority);
                assert!(g.st.stack.is_empty());
            }
            reach(g, B, Step::Upkeep);
            assert!(g.st.combat_damage_types_this_turn.is_empty());
            assert_eq!(chars(&g.st, lens).controller, if third { A } else { B });
        }
        assert_eq!(s.st.state_hash(), resumed.st.state_hash());
    }
}

#[test]
fn the_hit_uses_layered_types_and_the_target_uses_its_current_controller() {
    let mut sc = setup(Some(WATCH));
    let wings = sc.card(A, Battlefield, "Test Kite Wings");
    let ox = sc.card(A, Battlefield, "Test Kite Ox");
    let crow = sc.card(C, Battlefield, "Test Kite Crow");
    let mimic = sc.card(A, Battlefield, "Test Kite Mimic");
    sc.card(A, Battlefield, "Test Kite Captain");
    sc.card(A, Hand, "Test Kite Mist");
    sc.card(C, Hand, "Test Kite Raid");
    let lens = sc.card(B, Battlefield, "Test Kite Lens");
    sc.card(C, Battlefield, "Test Kite Lens");
    let mut st = sc.build();
    assert!(chars(&st, ox).has_subtype("Bird"));
    for source in [ox, crow, mimic] {
        hit(&mut st, source, B, true, 1);
    }
    hit(&mut st, ox, C, true, 1);
    hit(&mut st, mimic, C, true, 2);
    hit(&mut st, crow, C, false, 1);
    hit(&mut st, crow, C, true, 0);
    let mut s = Script::new(st);
    s.cast("Test Kite Mist").target_object(wings).pass_all();
    assert!(!chars(&s.st, ox).has_subtype("Bird"));
    s.pass_all();
    assert_eq!(s.options(), [target(lens)]);
    s.target_object(lens)
        .pass()
        .pass()
        .cast("Test Kite Raid")
        .target_object(lens)
        .pass_all();
    assert_eq!(chars(&s.st, lens).controller, C);
    s.pass_all();
    assert_eq!(chars(&s.st, lens).controller, C);
}

#[test]
fn count_independently_per_player_and_type() {
    let watch = WATCH.replace("Creature.Bird GE3", "Creature.Ox GE2");
    let mut sc = setup(Some(&watch));
    let first = sc.card(A, Battlefield, "Test Kite Ox");
    let second = sc.card(A, Battlefield, "Test Kite Ox");
    let any = sc.card(B, Battlefield, "Test Kite Mimic");
    let bird = sc.card(A, Battlefield, "Test Kite Crow");
    sc.card(A, Battlefield, "Test Kite Captain");
    let left = sc.card(B, Battlefield, "Test Kite Lens");
    let right = sc.card(C, Battlefield, "Test Kite Lens");
    let mut st = sc.build();
    for (id, p) in [
        (first, B),
        (second, B),
        (first, C),
        (any, C),
        (first, A),
        (bird, A),
    ] {
        hit(&mut st, id, p, true, 1);
    }
    let mut s = Script::new(st);
    s.pass_all();
    assert_eq!(s.options(), [target(any), target(left), target(right)]);
    s.target_object(right).pass_all();
    assert_eq!(chars(&s.st, left).controller, B);
    assert_eq!(chars(&s.st, right).controller, A);
}

#[test]
fn changing_the_observed_type_after_combat_uses_all_types_at_the_hit() {
    let mut sc = setup(Some(WATCH));
    let bird = card_model::CreatureType::named("Bird").unwrap();
    let ox = card_model::CreatureType::named("Ox").unwrap();
    std::sync::Arc::make_mut(&mut sc.st.catalog)
        .prepare_type_words(&[ox].into())
        .unwrap();
    let sources = sc.cards(A, Battlefield, &["Test Kite Ox"; 3]);
    let watcher = sc.card(A, Battlefield, "Test Kite Captain");
    let lens = sc.card(B, Battlefield, "Test Kite Lens");
    // Reload before combat. Observation follows from the public
    // catalog even though no player has yet been dealt damage.
    let mut st = load_json(&save_json(&sc.build())).unwrap();
    for id in sources {
        hit(&mut st, id, B, true, 1);
    }
    execute(
        &mut st,
        GameAction::ChangeTypeWord {
            player: A,
            object: watcher,
            word: card_model::TypeWord { from: bird, to: ox },
        },
    );
    let mut s = Script::new(st);
    s.pass_all();
    assert_eq!(s.options(), [target(lens)]);
    s.target_object(lens).pass_all();
    assert_eq!(chars(&s.st, lens).controller, A);
}

#[test]
fn only_an_explicit_positive_combat_source_threshold_is_supported() {
    for bad in [
        WATCH.replace("GE3", "GT3"),
        WATCH.replace("GE3", "GE0"),
        WATCH.replace("GE3", "GEX"),
        WATCH.replace("Creature.Bird", "Creature.Unknown"),
        WATCH.replace("Creature.Bird", "Creature.Bird+YouCtrl"),
        WATCH.replace("wasDealtCombatDamageThisTurnBy", "wasDealtDamageThisTurnBy"),
        WATCH.replace("Permanent.nonLand+", "Permanent."),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
