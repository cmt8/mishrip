//! D-1259. CR 702.167. Invented double-faced cards and costs.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    layers::controller_of, step, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Weather Dial";
const BACK: &str = "Test Open Sky";
const MATERIAL: &str = "Test Dawn Fox";
const DIAL: &str = "Name:Test Weather Dial\nManaCost:2\nTypes:Artifact\nK:Craft:1 ExileCtrlOrGrave<2/Creature.Other>\nAlternateMode:DoubleFaced\nOracle:Craft with two creatures {1}\n\nALTERNATE\n\n\
 Name:Test Open Sky\nManaCost:no cost\nColors:blue\nTypes:Creature Bird\nPT:3/2\nK:Flying\nOracle:Flying";
const FOX: &str = "Name:Test Dawn Fox\nManaCost:G\nTypes:Creature Fox\nPT:1/2\nOracle:Text.";
const FUEL: &str = "Name:Test Dawn Furnace\nManaCost:1\nTypes:Artifact Creature Construct\nPT:1/2\nA:AB$ Mana | Cost$ Sac<1/CARDNAME> | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Borrow Tool\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Smother Echo\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Activated | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Answer Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | TargetType$ Activated | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";
fn setup(dial: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[dial, FOX, FUEL, TAKE, STOP, COPY, IMAGE, CACHE], &[]),
        1259,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc
}
fn available(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id))
}
#[test]
fn cr_702_167b_materials_mix_zones_and_never_target() {
    for n in 0..=2 {
        let mut sc = setup(DIAL);
        let source = sc.card(A, Battlefield, NAME);
        sc.card(A, Battlefield, "Island");
        let mut ids = Vec::new();
        for i in 0..2 {
            ids.push(sc.card(A, if i < n { Battlefield } else { Graveyard }, MATERIAL));
        }
        sc.card(B, Battlefield, MATERIAL);
        sc.card(B, Graveyard, MATERIAL);
        sc.card(A, Graveyard, "Island");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            text.contains("Craft with two creatures {1}")
                && text.contains("creature cards in your graveyard")
                && text.contains("under its owner's control"),
            "{text}"
        );
        s.activate(NAME).pay();
        assert_eq!(s.kind(), ChoiceKind::CraftMaterials);
        assert_eq!(s.options().len(), 2);
        assert!(
            ids.iter()
                .all(|&card| s.options().contains(&OptionDesc::Card { card }))
        );
        assert_eq!(s.decision().prim, Primitive::PickN { min: 2, max: 2 });
        let view = engine_core::player_view(&s.st, A);
        let choices = s
            .options()
            .iter()
            .map(|o| harness::text::option_line(&view, o))
            .collect::<Vec<_>>();
        assert_eq!(
            choices.iter().filter(|c| c.contains("battlefield")).count(),
            n
        );
        assert_eq!(
            choices.iter().filter(|c| c.contains("graveyard")).count(),
            2 - n
        );
        let hash = s.st.state_hash();
        assert!(step(&mut s.st, Response::Pick(vec![0, 0])).is_err());
        assert_eq!(s.st.state_hash(), hash);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.respond(Response::Pick(vec![1, 0]));
            assert_eq!(g.st.zones.exile.len(), 3);
            let exiled = g.find(A, Exile, NAME).unwrap();
            assert_eq!(g.st.stack[0].remembered, [exiled]);
            assert!(g.st.stack[0].targets.iter().all(Vec::is_empty));
            g.pass_all();
            let new = g.find(A, Battlefield, BACK).unwrap();
            assert_eq!(g.st.object(new).face, 1);
            assert_ne!(new, source);
            assert_eq!(g.st.zones.exile.len(), 2);
            assert!(g.find(B, Battlefield, MATERIAL).is_some());
            assert!(g.find(B, Graveyard, MATERIAL).is_some());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn cr_400_7j_countering_or_copying_does_not_change_the_price() {
    for copy in [false, true] {
        let mut sc = setup(DIAL);
        let spell = if copy {
            "Test Answer Echo"
        } else {
            "Test Smother Echo"
        };
        sc.card(A, Hand, spell);
        sc.cards(A, Battlefield, &[NAME, "Island", MATERIAL, MATERIAL]);
        let mut s = Script::new(sc.build());
        s.activate(NAME).pay().respond(Response::Pick(vec![0, 1]));
        let id = s.st.stack[0].id;
        s.cast(spell).target_object(id).pass_all();
        if copy {
            s.pass_all().pass_all();
        }
        assert_eq!(s.find(A, Battlefield, BACK).is_some(), copy);
        assert_eq!(s.st.zones.exile.len(), if copy { 2 } else { 3 });
    }
}
fn one(kind: &str, label: &str) -> String {
    DIAL.replace("2/Creature.Other", &format!("1/{kind}.Other"))
        .replace("two creatures", label)
}
#[test]
fn cr_601_2g_a_mana_sacrifice_can_become_a_material_only_in_our_graveyard() {
    let dial = one("Creature", "creature");
    for owner in [A, B] {
        let mut sc = setup(&dial);
        let source = sc.card(A, Battlefield, NAME);
        let fuel = sc.card(owner, Battlefield, "Test Dawn Furnace");
        sc.card(A, Hand, "Test Borrow Tool");
        sc.card(A, Graveyard, "Island");
        let mut s = Script::new(sc.build());
        if owner == B {
            s.cast("Test Borrow Tool").target_object(fuel).pass_all();
        }
        assert_eq!(controller_of(&s.st, fuel), A);
        assert_eq!(available(&s, source), owner == A);
        if owner == A {
            s.activate(NAME).pay();
            assert_eq!(s.kind(), ChoiceKind::CraftMaterials);
            let card = s.find(A, Graveyard, "Test Dawn Furnace").unwrap();
            assert_ne!(card, fuel);
            assert_eq!(s.options(), [OptionDesc::Card { card }]);
            s.respond(Response::Pick(vec![0])).pass_all();
            assert!(s.find(A, Battlefield, BACK).is_some());
        }
    }
}
#[test]
fn cr_702_167a_sorcery_speed_and_the_source_is_never_its_own_material() {
    let dial = one("Artifact", "artifact");
    for spare in [false, true] {
        let mut sc = setup(&dial);
        let source = sc.card(A, Battlefield, NAME);
        sc.card(A, Battlefield, "Island");
        sc.card(B, Battlefield, "Test Dawn Furnace");
        sc.card(A, Hand, "Test Borrow Tool");
        let other = spare.then(|| sc.card(A, Graveyard, NAME));
        let mut s = Script::new(sc.build());
        assert_eq!(available(&s, source), spare);
        s.cast("Test Borrow Tool").target_object(source);
        assert!(!available(&s, source));
        s.pass_all();
        if let Some(card) = other {
            s.activate(NAME).pay();
            assert_eq!(s.options(), [OptionDesc::Card { card }]);
            s.respond(Response::Pick(vec![0])).pass_all();
            assert!(s.find(A, Battlefield, BACK).is_some());
            assert!(s.find(A, Exile, NAME).is_some());
        }
    }
}
#[test]
fn cr_712_11a_a_stolen_dial_returns_transformed_to_its_owner() {
    let dial = one("Island", "Island");
    let mut sc = setup(&dial);
    let source = sc.card(B, Battlefield, NAME);
    let island = sc.card(A, Battlefield, "Island");
    sc.card(A, Hand, "Test Borrow Tool");
    let mut s = Script::new(sc.build());
    s.cast("Test Borrow Tool").target_object(source).pass_all();
    assert_eq!(controller_of(&s.st, source), A);
    s.activate(NAME).pay();
    assert!(s.st.object(island).tapped);
    assert_eq!(s.options(), [OptionDesc::Card { card: island }]);
    s.respond(Response::Pick(vec![0])).pass_all();
    let returned = s.find(B, Battlefield, BACK).unwrap();
    assert_eq!(controller_of(&s.st, returned), B);
}
#[test]
fn block_incomplete_material_descriptions_and_mismatched_prices() {
    for bad in [
        DIAL.replace("2/Creature.Other", "0/Creature.Other"),
        DIAL.replace("2/Creature.Other", "X/Creature.Other"),
        DIAL.replace("2/Creature.Other", "2/Creature"),
        DIAL.replace("2/Creature.Other", "2/Creature.Other+Flying"),
        DIAL.replace("2/Creature.Other", "2/Artifact.Other"),
        DIAL.replace(
            "2/Creature.Other",
            "2/Creature.Other> ExileCtrlOrGrave<1/Artifact.Other",
        ),
        DIAL.replace("two creatures", "three creatures"),
        DIAL.replace("Craft:1", "Craft:2"),
        DIAL.replace("Craft:1", "Craft:X"),
        DIAL.replace("AlternateMode:DoubleFaced\n", "")
            .split("\n\nALTERNATE")
            .next()
            .unwrap()
            .to_string(),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
const IMAGE: &str = "Name:Test Frozen Image\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
#[test]
fn cr_111_8_a_token_can_pay_but_cannot_supply_a_graveyard_card() {
    let dial = one("Creature", "creature");
    for land in [false, true] {
        let mut sc = setup(&dial);
        let source = sc.card(A, Battlefield, NAME);
        let fuel = sc.card(B, Battlefield, "Test Dawn Furnace");
        if land {
            sc.card(A, Battlefield, "Island");
        }
        sc.card(A, Hand, "Test Frozen Image");
        let mut s = Script::new(sc.build());
        s.cast("Test Frozen Image").target_object(fuel).pass_all();
        let token = s.find(A, Battlefield, "Test Dawn Furnace").unwrap();
        assert!(s.st.object(token).is_token);
        assert_eq!(available(&s, source), land);
        if land {
            s.activate(NAME).pay();
            assert_eq!(s.options(), [OptionDesc::Card { card: token }]);
            s.respond(Response::Pick(vec![0])).pass_all();
            assert!(s.find(A, Battlefield, BACK).is_some());
            assert!(s.st.zones.exile.is_empty());
        }
    }
}
#[test]
fn cr_903_9a_moving_the_commander_to_the_command_zone_prevents_its_return() {
    let dial = one("Artifact", "artifact").replace(
        "Types:Artifact",
        "Types:Legendary Artifact Creature Golem\nPT:1/2",
    );
    let mut sc = setup(&dial);
    sc.commander(A, Battlefield, NAME);
    sc.card(A, Graveyard, "Test Dawn Furnace");
    sc.card(A, Battlefield, "Island");
    let mut s = Script::new(sc.build());
    s.activate(NAME).pay().respond(Response::Pick(vec![0]));
    assert_eq!(s.kind(), ChoiceKind::CommanderToCommandZone);
    s.pick("command", |_, o| *o == OptionDesc::Accept)
        .pass_all();
    assert!(s.find(A, Command, NAME).is_some());
    assert!(s.find(A, Battlefield, BACK).is_none());
}
// D-1261. Forage for mana before choosing the craft materials.
const CACHE: &str = "Name:Test Dawn Cache\nManaCost:2\nTypes:Artifact\nA:AB$ Mana | Cost$ T Forage | Produced$ Combo Any | Amount$ 2 | SpellDescription$ Text.\nOracle:Text.";
fn forage_scene(materials: usize, other: usize) -> (Scenario, ObjectId) {
    let dial = one("Creature", "creature")
        .replace("Craft:1", "Craft:U U")
        .replace("{1}", "{U}{U}");
    let mut sc = setup(&dial);
    let source = sc.card(A, Battlefield, NAME);
    sc.card(A, Battlefield, "Test Dawn Cache");
    sc.cards(A, Graveyard, &vec![MATERIAL; materials]);
    sc.cards(A, Graveyard, &vec!["Island"; other]);
    sc.cards(B, Graveyard, &[MATERIAL; 4]);
    (sc, source)
}
#[test]
fn cr_601_2g_mana_forage_reserves_the_only_matching_card_at_every_pick() {
    use engine_core::mana::ManaType::Blue;
    for (materials, other) in [(1, 3), (2, 2)] {
        let (sc, source) = forage_scene(materials, other);
        let mut s = Script::new(sc.build());
        assert!(available(&s, source));
        s.activate(NAME).tap("Test Dawn Cache", Blue);
        for i in 0..3 {
            assert_eq!(s.kind(), ChoiceKind::ExileFromGraveyard);
            assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
            let can_use = i == 0 && materials == 2;
            assert_eq!(s.options().len(), 3 - i + usize::from(can_use));
            assert_eq!(
                s.has(|s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==MATERIAL)),
                can_use
            );
            s.pick(
                "forage",
                |s, o| matches!(o,OptionDesc::Card{card} if (s.name(*card)==MATERIAL)==can_use),
            );
            if i == 0 {
                s.st = load_json(&save_json(&s.st)).unwrap();
            }
        }
        s.pay();
        assert_eq!(s.kind(), ChoiceKind::CraftMaterials);
        let card = s.find(A, Graveyard, MATERIAL).unwrap();
        assert_eq!(s.options(), [OptionDesc::Card { card }]);
        s.respond(Response::Pick(vec![0])).pass_all();
        assert!(s.find(A, Battlefield, BACK).is_some());
        assert_eq!(s.st.zones.exile.len(), 4);
    }
}
#[test]
fn cr_118_3_require_enough_distinct_cards_or_a_battlefield_material() {
    use engine_core::mana::ManaType::Blue;
    for (materials, other) in [(0, 4), (1, 2), (2, 1), (3, 0)] {
        let (sc, source) = forage_scene(materials, other);
        assert!(!available(&Script::new(sc.build()), source));
    }
    let (mut sc, source) = forage_scene(1, 2);
    let card = sc.card(A, Battlefield, MATERIAL);
    let mut s = Script::new(sc.build());
    assert!(available(&s, source));
    s.activate(NAME).tap("Test Dawn Cache", Blue);
    assert_eq!(s.kind(), ChoiceKind::ExileFromGraveyard);
    s.respond(Response::Pick(vec![0, 1, 2])).pay();
    assert_eq!(s.kind(), ChoiceKind::CraftMaterials);
    assert_eq!(s.options(), [OptionDesc::Card { card }]);
    s.respond(Response::Pick(vec![0])).pass_all();
    assert!(s.find(A, Battlefield, BACK).is_some());
}
