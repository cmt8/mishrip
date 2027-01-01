//! D-360. See docs/rules-notes/d360-linked-exile.md.
use engine_core::mana::ManaType::{self, Blue, Green, Red};
use engine_core::objects::SpecialExile;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Command, Exile, Hand};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, player_view, step,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const STONE: &str = "Test Crystal";
const CRYSTAL: &str = "Name:Test Crystal\nManaCost:0\nTypes:Artifact\n\
    T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | OptionalDecider$ You | Execute$ Store | TriggerDescription$ Text.\n\
    SVar:Store:DB$ ChangeZone | Origin$ Hand | Destination$ Exile | ChangeNum$ 1 | ChangeType$ Card.nonArtifact+nonLand | Imprint$ True\n\
    A:AB$ ManaReflected | Cost$ T | ColorOrType$ Color | ReflectProperty$ Is | Valid$ Defined.Imprinted | SpellDescription$ Text.\n\
    T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Any | ValidCard$ Card.Self | Execute$ Leave | Static$ True\n\
    T:Mode$ ChangesZone | Origin$ Exile | Destination$ Any | ValidCard$ Card.IsImprinted+ExiledWithSourceLKI | Execute$ Gone | Static$ True\n\
    SVar:Leave:DB$ Cleanup | ClearImprinted$ True\n\
    SVar:Gone:DB$ Pump | ForgetImprinted$ TriggeredCard\n\
    Oracle:When this artifact enters, you may exile a nonartifact, nonland card from your hand. {T}: Add one mana of any of that card's colors.";
const WOLF: &str =
    "Name:Test Glass Wolf\nManaCost:R G\nTypes:Legendary Creature Wolf\nPT:2/2\nOracle:";
const COLORLESS: &str = "Name:Test Clear Rat\nManaCost:1\nTypes:Creature Rat\nPT:1/1\nOracle:";
const SPARK: &str = "Name:Test Ruby Spark\nManaCost:R\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const WATER: &str = "Name:Test Emerald Water\nManaCost:U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Flick\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Chime\nManaCost:1\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";
const STEAL: &str = "Name:Test Crystal Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const MIRROR: &str = "Name:Test Looking Glass\nManaCost:no cost\nTypes:Land\nA:AB$ ManaReflected | Cost$ T | ColorOrType$ Color | ReflectProperty$ Produce | Valid$ Artifact.YouCtrl | SpellDescription$ Text.\nOracle:Text.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                CRYSTAL, WOLF, SPARK, WATER, COLORLESS, BOUNCE, COPY, STEAL, MIRROR,
            ],
            &[],
        ),
        360,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, STONE);
    sc
}

fn offered(s: &Script, id: ObjectId) -> Vec<ManaType> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::TapForMana { source, mana, .. } if *source == id => Some(*mana),
            _ => None,
        })
        .collect()
}

fn accept(s: &mut Script) {
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    s.pick("imprint", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
}

fn choose(s: &mut Script, name: &str) {
    accept(s);
    s.pick(
        name,
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==name),
    );
}

#[test]
fn cr_607_2a_the_private_pick_becomes_a_public_exile_and_guides_payment() {
    let mut sc = setup();
    let spare = sc.card(A, Hand, STONE);
    sc.card(A, Hand, "Forest");
    let wolf = sc.card(A, Hand, "Test Glass Wolf");
    sc.cards(A, Hand, &["Test Emerald Water", "Test Ruby Spark"]);
    let mut s = Script::new(sc.build());
    s.cast(STONE).pass_all().pass_all();
    accept(&mut s);
    assert!(player_view(&s.st, B).decision.is_none());
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    assert!(!s.options().contains(&OptionDesc::Card { card: spare }));
    assert_eq!(s.options().len(), 3);
    let pick = s
        .options()
        .iter()
        .position(|o| *o == OptionDesc::Card { card: wolf })
        .unwrap();
    let mut replay = load_json(&save_json(&s.st)).unwrap();
    step(&mut replay, Response::Pick(vec![pick])).unwrap();
    s.respond(Response::Pick(vec![pick]));
    assert_eq!(save_json(&s.st), save_json(&replay));
    let stone = s.find(A, Battlefield, STONE).unwrap();
    let view = player_view(&s.st, B);
    assert_eq!(view.exile[0].name, "Test Glass Wolf");
    assert!(
        matches!(view.exile[0].special_exile,Some(SpecialExile::Linked{source,..}) if source==stone)
    );
    assert_eq!(offered(&s, stone), [Red, Green]);
    assert!(s.can_cast("Test Ruby Spark"));
    assert!(!s.can_cast("Test Emerald Water"));
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.cast("Test Ruby Spark").tap(STONE, Red).pass_all();
    assert!(s.st.object(stone).tapped);
    assert_eq!(s.st.player(A).life, 41);
}

#[test]
fn cr_605_2_no_color_is_a_legal_activation_and_never_funds_payment() {
    for name in [None, Some("Test Clear Rat")] {
        let mut sc = setup();
        sc.cards(A, Hand, &["Test Ruby Spark", "Test Clear Rat"]);
        let mut s = Script::new(sc.build());
        s.cast(STONE).pass_all().pass_all();
        if let Some(n) = name {
            choose(&mut s, n);
        } else {
            s.pick("decline", |_, o| *o == OptionDesc::Decline);
        }
        let stone = s.find(A, Battlefield, STONE).unwrap();
        assert!(offered(&s, stone).is_empty());
        assert!(!s.can_cast("Test Ruby Spark"));
        s.activate(STONE);
        assert!(s.st.object(stone).tapped && s.st.stack.is_empty());
        assert_eq!(s.st.player(A).mana_pool.total(), 0);
    }
}

#[test]
fn cr_402_3_a_hidden_hand_without_eligible_cards_still_prompts() {
    let mut sc = setup();
    sc.cards(A, Hand, &["Island", STONE]);
    let mut s = Script::new(sc.build());
    s.cast(STONE).pass_all().pass_all();
    accept(&mut s);
    assert!(s.options().is_empty());
    assert!(player_view(&s.st, B).decision.is_none());
    s.respond(Response::Pick(vec![]));
    assert!(s.st.zones.exile.is_empty());
}

#[test]
fn cr_607_3_copied_trigger_reads_all_linked_colors_including_for_reflection() {
    let mut sc = setup();
    sc.cards(A, Hand, &["Test Glass Wolf", "Test Emerald Water"]);
    sc.card(A, Battlefield, "Test Chime");
    let land = sc.card(A, Battlefield, "Test Looking Glass");
    let mut s = Script::new(sc.build());
    s.cast(STONE).pass_all();
    let trigger = s.st.stack[0].id;
    s.activate("Test Chime")
        .target_object(trigger)
        .pay()
        .pass_all()
        .pass_all();
    choose(&mut s, "Test Emerald Water");
    s.pass_all();
    choose(&mut s, "Test Glass Wolf");
    let stone = s.find(A, Battlefield, STONE).unwrap();
    assert_eq!(offered(&s, stone), [Blue, Red, Green]);
    s.tap(STONE, Green);
    assert_eq!(offered(&s, land), [Blue, Red, Green]);
    s.tap("Test Looking Glass", Blue);
    assert_eq!(s.st.player(A).mana_pool.total(), 2);
}

#[test]
fn cr_400_7_a_returning_source_cannot_read_the_old_link() {
    let mut sc = setup();
    sc.cards(A, Hand, &["Test Glass Wolf", "Test Flick"]);
    let mut s = Script::new(sc.build());
    s.cast(STONE).pass_all().pass_all();
    choose(&mut s, "Test Glass Wolf");
    let old = s.find(A, Battlefield, STONE).unwrap();
    s.cast("Test Flick")
        .target_object(old)
        .pass_all()
        .cast(STONE)
        .pass_all()
        .pass_all();
    s.pick("decline", |_, o| *o == OptionDesc::Decline);
    let new = s.find(A, Battlefield, STONE).unwrap();
    assert_ne!(old, new);
    assert!(s.find(A, Exile, "Test Glass Wolf").is_some());
    assert!(offered(&s, new).is_empty());
}

#[test]
fn cr_607_2a_new_controller_uses_the_link_and_the_old_owner_keeps_the_card() {
    let mut sc = setup();
    sc.card(A, Hand, "Test Glass Wolf");
    sc.card(B, Hand, "Test Crystal Theft");
    let mut s = Script::new(sc.build());
    s.cast(STONE).pass_all().pass_all();
    choose(&mut s, "Test Glass Wolf");
    let stone = s.find(A, Battlefield, STONE).unwrap();
    s.pass()
        .cast("Test Crystal Theft")
        .target_object(stone)
        .pass_all()
        .pass();
    assert_eq!(s.who(), B);
    assert_eq!(offered(&s, stone), [Red, Green]);
    s.tap(STONE, Green);
    assert!(s.find(A, Exile, "Test Glass Wolf").is_some());
    assert_eq!(s.st.player(B).mana_pool.total(), 1);
}

#[test]
fn cr_903_9a_leaving_exile_ends_the_link() {
    let mut sc = setup();
    sc.commander(A, Hand, "Test Glass Wolf");
    let mut s = Script::new(sc.build());
    s.cast(STONE).pass_all().pass_all();
    choose(&mut s, "Test Glass Wolf");
    assert_eq!(s.kind(), ChoiceKind::CommanderToCommandZone);
    s.pick("commander", |_, o| *o == OptionDesc::Accept);
    assert!(s.find(A, Command, "Test Glass Wolf").is_some());
    assert!(offered(&s, s.find(A, Battlefield, STONE).unwrap()).is_empty());
}

#[test]
fn malformed_or_unpaired_links_fail_closed() {
    for bad in [
        CRYSTAL.replace("Imprint$ True", "Imprint$ False"),
        CRYSTAL.replace("Imprint$ True", "Imprint$ True | Extra$ True"),
        CRYSTAL.replace("ClearImprinted$ True", "ClearImprinted$ False"),
        CRYSTAL.replace(
            "ForgetImprinted$ TriggeredCard",
            "ForgetImprinted$ TriggeredCard | NumAtt$ 1",
        ),
        CRYSTAL.replace("Origin$ Hand", "Origin$ Graveyard"),
        CRYSTAL.replace("ChangeNum$ 1", "ChangeNum$ 2"),
        CRYSTAL.replace("Defined.Imprinted", "Defined.Remembered"),
        CRYSTAL.replace("ColorOrType$ Color", "ColorOrType$ Type"),
        CRYSTAL.replace("Cost$ T", "Cost$ 1 T"),
        CRYSTAL.replace("ReflectProperty$ Is", "ReflectProperty$ Produce"),
        CRYSTAL.replace("OptionalDecider$ You | ", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-479. Casting copies of cards in exile is distinct from putting
// copies of spells directly on the stack.
fn copy_crystal() -> String {
    CRYSTAL.replace("Card.nonArtifact+nonLand","Instant.cmcLE2")
    .replace("ManaReflected | Cost$ T | ColorOrType$ Color | ReflectProperty$ Is | Valid$ Defined.Imprinted","Play | Cost$ T | Valid$ Card.IsImprinted+ExiledWithSource | ValidZone$ Exile | CopyCard$ True | Amount$ All | WithoutManaCost$ True | ValidSA$ Spell | Optional$ True")
    .replace("ExiledWithSourceLKI","ExiledWithSource")
    .split("Oracle:").next().unwrap().to_owned()+"Oracle:Text."
}

fn crystal_game() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[&copy_crystal(), WOLF, SPARK, WATER, BOUNCE, COPY, STEAL],
            &[],
        ),
        479,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &[STONE, "Test Ruby Spark", "Test Glass Wolf"]);
    sc
}

fn accept_copy(s: &mut Script) {
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    s.pick("copy", |_, o| *o == OptionDesc::Accept);
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    let hash = s.st.state_hash();
    s.st = load_json(&save_json(&s.st)).unwrap();
    assert_eq!(s.st.state_hash(), hash);
    s.st.check_invariants().unwrap();
}

#[test]
fn cr_707_12_copy_and_cast_are_distinct_choices_and_the_link_survives() {
    for (copy, cast) in [(false, false), (true, false), (true, true)] {
        let mut s = Script::new(crystal_game().build());
        s.cast(STONE).pass_all().pass_all();
        accept(&mut s);
        assert_eq!(s.options().len(), 1);
        s.respond(Response::Pick(vec![0]));
        let linked = s.st.zones.exile[0];
        assert_eq!(s.name(linked), "Test Ruby Spark");
        s.activate(STONE).pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::MayAbility);
        if copy {
            accept_copy(&mut s);
            let [OptionDesc::Card { card }] = s.options() else {
                panic!("expected one copy")
            };
            assert_ne!(*card, linked);
            assert!(s.st.object(*card).spell_copy);
            assert_eq!(s.st.zones.exile.len(), 2);
            s.respond(Response::Pick(if cast { vec![0] } else { vec![] }));
            if cast {
                assert_eq!(s.st.stack.len(), 1);
                let id = s.st.stack[0].id;
                assert!(s.st.object(id).spell_copy);
                assert_eq!(s.count(|e|matches!(e,engine_core::Event::SpellCast{player:A,spell,..} if *spell==id)),1);
                s.pass_all();
            }
        } else {
            s.pick("skip", |_, o| *o == OptionDesc::Decline);
        }
        assert_eq!(s.st.player(A).life, if cast { 41 } else { 40 });
        assert_eq!(s.st.zones.exile, [linked]);
        assert!(s.st.stack.is_empty());
        assert!(s.st.objects.values().all(|o| !o.spell_copy));
        assert_eq!(
            s.count(
                |e| matches!(e,engine_core::Event::CopiedInExile{original,..} if *original==linked)
            ),
            usize::from(copy)
        );
        assert_eq!(
            s.count(|e| matches!(e, engine_core::Event::CopiedOnStack { .. })),
            0
        );
    }
}

#[test]
fn cr_607_3_all_linked_cards_are_copied_and_each_cast_is_optional() {
    let mut sc = crystal_game();
    sc.card(A, Hand, "Test Emerald Water");
    sc.card(A, Battlefield, "Test Chime");
    let mut s = Script::new(sc.build());
    s.cast(STONE).pass_all();
    let t = s.st.stack[0].id;
    s.activate("Test Chime")
        .target_object(t)
        .pay()
        .pass_all()
        .pass_all();
    choose(&mut s, "Test Ruby Spark");
    s.pass_all();
    choose(&mut s, "Test Emerald Water");
    let links = s.st.zones.exile.clone();
    s.activate(STONE).pay().pass_all();
    accept_copy(&mut s);
    assert_eq!(s.options().len(), 2);
    assert_eq!(s.st.zones.exile.len(), 4);
    s.pick(
        "second",
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Test Emerald Water"),
    );
    assert_eq!(s.options().len(), 1);
    s.respond(Response::Pick(vec![]));
    s.pass_all();
    assert_eq!(s.st.player(A).life, 42);
    assert_eq!(s.st.zones.exile, links);
}

#[test]
fn cr_400_7_returning_the_source_does_not_cancel_a_pending_activation_or_reuse_the_link() {
    let mut sc = crystal_game();
    sc.card(A, Hand, "Test Flick");
    let mut s = Script::new(sc.build());
    s.cast(STONE).pass_all().pass_all();
    choose(&mut s, "Test Ruby Spark");
    let stone = s.find(A, Battlefield, STONE).unwrap();
    s.activate(STONE)
        .pay()
        .cast("Test Flick")
        .target_object(stone)
        .pay()
        .pass_all()
        .pass_all();
    accept_copy(&mut s);
    s.respond(Response::Pick(vec![0])).pass_all();
    assert_eq!(s.st.player(A).life, 41);
    s.cast(STONE)
        .pass_all()
        .pass_all()
        .pick("no imprint", |_, o| *o == OptionDesc::Decline);
    s.activate(STONE).pay().pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.zones.exile.len(), 1);
}

#[test]
fn cr_607_2a_another_controller_can_cast_the_copy_but_never_owns_the_original() {
    let mut sc = crystal_game();
    sc.card(B, Hand, "Test Crystal Theft");
    let mut s = Script::new(sc.build());
    s.cast(STONE).pass_all().pass_all();
    choose(&mut s, "Test Ruby Spark");
    let stone = s.find(A, Battlefield, STONE).unwrap();
    let old = s.st.zones.exile[0];
    s.pass()
        .cast("Test Crystal Theft")
        .target_object(stone)
        .pay()
        .pass_all()
        .pass()
        .activate(STONE)
        .pay()
        .pass_all();
    assert_eq!(s.who(), B);
    accept_copy(&mut s);
    assert_eq!(s.who(), B);
    s.respond(Response::Pick(vec![0]));
    let spell = s.st.stack[0].id;
    assert_eq!(s.st.object(spell).owner, B);
    s.pass_all();
    assert_eq!(s.st.player(B).life, 41);
    assert_eq!(s.st.object(old).owner, A);
    assert_eq!(s.st.zones.exile, [old]);
}

#[test]
fn a_copy_requires_the_complete_link_and_free_cast_permission() {
    let text = copy_crystal();
    assert!(forge_test_blockers(&text).is_empty());
    for bad in [
        "Optional$ True",
        "ValidSA$ Spell",
        "CopyCard$ True",
        "WithoutManaCost$ True",
        "Amount$ All",
        "Imprint$ True",
        "ForgetImprinted$ TriggeredCard",
        "ClearImprinted$ True",
    ] {
        assert!(
            !forge_test_blockers(&text.replace(&format!(" | {bad}"), "")).is_empty(),
            "{bad}"
        );
    }
}

#[test]
fn cr_118_9d_casting_for_free_still_requires_the_additional_cost() {
    const PRICE: &str = "Name:Test Fallen Star\nManaCost:1 B\nTypes:Instant\nA:SP$ Draw | Cost$ 1 B PayLife<2> | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
    const HEAVY: &str = "Name:Test Distant Star\nManaCost:2 B\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&copy_crystal(), PRICE, HEAVY], &[]),
        479,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &[STONE, "Test Fallen Star", "Test Distant Star"]);
    let mut s = Script::new(sc.build());
    s.cast(STONE).pass_all().pass_all();
    accept(&mut s);
    assert_eq!(s.options().len(), 1);
    s.respond(Response::Pick(vec![0]));
    let linked = s.st.zones.exile[0];
    assert_eq!(s.name(linked), "Test Fallen Star");
    s.activate(STONE).pay().pass_all();
    accept_copy(&mut s);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.st.player(A).life, 38);
    s.pass_all();
    assert!(s.find(A, Hand, "Forest").is_some());
    assert_eq!(s.st.zones.exile, [linked]);
}
