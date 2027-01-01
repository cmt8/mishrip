//! D-1055. CR 608.2d, 704.5k, 707.4. Multiple existing permanents change together.
use card_model::{CardType, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const MAKER: &str = "Name:Test Crafter\nManaCost:2\nTypes:Creature Human\nPT:2/3\n\
S:Mode$ Continuous | Affected$ Creature.token+YouCtrl | AddKeyword$ Haste | Description$ Text.\n\
T:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Make | TriggerDescription$ Text.\n\
SVar:Make:DB$ Token | TokenScript$ test_hawk | SubAbility$ CloneAll\n\
SVar:CloneAll:DB$ Clone | Choices$ Card.token+YouCtrl | ChoiceTitle$ Pick a token | ChoiceOptional$ True | ExcludeChosen$ True | CloneTarget$ Valid Card.token+YouCtrl\nOracle:Text.";
const SEED: &str = "Name:Test Foundry\nManaCost:0\nTypes:Instant\n\
A:SP$ Token | TokenAmount$ 2 | TokenScript$ test_badge | TokenOwner$ You | TokenTapped$ True | SpellDescription$ Text.\nOracle:Text.";
const TOOL: &str = "Name:Test Press\nManaCost:2\nTypes:Creature Artificer\nPT:1/2\n\
A:AB$ Clone | Cost$ 0 | Defined$ Targeted | ValidTgts$ Equipment.YouCtrl | Duration$ UntilEndOfTurn | CloneTarget$ Valid Equipment.token+YouCtrl | SpellDescription$ Text.\nOracle:{0}: Each Equipment token you control becomes a copy of target Equipment you control until end of turn.";
const CROWN: &str =
    "Name:Test Copper Crown\nManaCost:2\nTypes:Artifact Equipment\nK:Equip:1\nOracle:Equip {1}";
const BREAK: &str = "Name:Test Melt\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const WAVE: &str = "Name:Test World Tide\nManaCost:0\nTypes:Sorcery\n\
A:SP$ Clone | Choices$ Creature.YouCtrl | ExcludeChosen$ True | CloneTarget$ Valid Creature.YouCtrl | Duration$ UntilEndOfTurn | SpellDescription$ Text.\nOracle:Text.";
const WORLD: &str =
    "Name:Test World Fox\nManaCost:2\nTypes:World Creature Fox\nPT:2/1\nOracle:Text.";
const TOKENS: [(&str, &str); 2] = [
    (
        "test_hawk",
        "Name:Test Hawk\nManaCost:no cost\nTypes:Creature Bird\nPT:3/1\nK:Shroud\nOracle:Shroud",
    ),
    (
        "test_badge",
        "Name:Test Badge\nManaCost:no cost\nTypes:Artifact Equipment\nK:Equip:2\nOracle:Equip {2}",
    ),
];
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[MAKER, SEED, TOOL, CROWN, BREAK, WAVE, WORLD], &TOKENS),
        1055,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 15);
        sc.card(p, Hand, "Test Foundry");
    }
    sc
}
fn tokens(s: &Script, p: PlayerId) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).owner == p && s.st.object(id).is_token)
        .collect()
}
#[test]
fn choose_the_new_token_even_with_shroud_or_decline_after_creation() {
    for choose in [false, true] {
        let mut sc = scene();
        let maker = sc.card(A, Battlefield, "Test Crafter");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(maker)).join(" ");
        assert!(
            text.to_lowercase().contains("you may choose") && text.contains("becomes a copy"),
            "{text}"
        );
        s.cast("Test Foundry").pass_all();
        s.pass().cast("Test Foundry").pass_all();
        let prior = tokens(&s, A);
        assert_eq!(prior.len(), 2);
        s.pass_all().pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCopyModel);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
        assert_eq!(s.options().len(), 3);
        let model = tokens(&s, A)
            .into_iter()
            .find(|id| !prior.contains(id))
            .unwrap();
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        if choose {
            s.pick("model", |_, o| *o == OptionDesc::Card { card: model });
        } else {
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(tokens(&s, A).len(), 3);
        assert_eq!(
            s.count(|e| matches!(e, Event::BecameCopy { .. })),
            if choose { 2 } else { 0 }
        );
        assert!(s.st.object(model).copy.is_none());
        for id in prior {
            assert!(s.st.object(id).tapped);
            let c = chars(&s.st, id);
            assert_eq!(c.is(CardType::Creature), choose);
            assert_eq!(c.has(Keyword::Haste), choose);
            assert_eq!(c.has(Keyword::Shroud), choose);
        }
        assert!(
            tokens(&s, B)
                .iter()
                .all(|&id| !chars(&s.st, id).is(CardType::Creature))
        );
        assert_eq!(chars(&s.st, maker).name, "Test Crafter");
    }
}
#[test]
fn a_targeted_model_must_remain_legal_and_the_temporary_copies_expire() {
    for remove in [false, true] {
        let mut sc = scene();
        sc.turn(A, Step::End);
        sc.card(A, Battlefield, "Test Press");
        let crown = sc.card(A, Battlefield, "Test Copper Crown");
        sc.card(B, Battlefield, "Test Copper Crown");
        sc.card(A, Hand, "Test Melt");
        let mut s = Script::new(sc.build());
        s.cast("Test Foundry").pass_all();
        let ids = tokens(&s, A);
        s.activate("Test Press");
        assert_eq!(s.options().len(), 3);
        s.target_object(crown);
        if remove {
            s.cast("Test Melt").target_object(crown).pass_all();
        }
        s.pass_all();
        for &id in &ids {
            assert_eq!(
                chars(&s.st, id).name,
                if remove {
                    "Test Badge"
                } else {
                    "Test Copper Crown"
                }
            );
        }
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        for _ in 0..8 {
            if s.st.turn.active == B {
                break;
            }
            s.pass_all();
        }
        assert_eq!(s.st.turn.active, B);
        assert!(ids.iter().all(|&id| chars(&s.st, id).name == "Test Badge"));
    }
}
#[test]
fn newly_gained_world_supertypes_share_one_timestamp() {
    let mut sc = scene();
    let model = sc.card(A, Battlefield, "Test World Fox");
    sc.cards(A, Battlefield, &["Test Press", "Test Press"]);
    sc.card(A, Hand, "Test World Tide");
    let mut s = Script::new(sc.build());
    s.cast("Test World Tide").pass_all();
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    s.pick("world", |_, o| *o == OptionDesc::Card { card: model });
    if s.kind() == ChoiceKind::OrderGraveyard {
        s.respond(Response::Order((0..s.options().len()).collect()));
    }
    assert_eq!(s.st.zones.graveyards[A.index()].len(), 4);
    assert!(s.st.zones.battlefield.is_empty());
}
#[test]
fn reject_unrelated_models_malformed_choices_and_unknown_durations() {
    for bad in [
        MAKER.replace("ExcludeChosen$ True", "ExcludeChosen$ False"),
        MAKER.replace("ChoiceOptional$ True", "ChoiceOptional$ False"),
        MAKER.replace(
            "CloneTarget$ Valid Card.token+YouCtrl",
            "CloneTarget$ Valid Creature.YouCtrl",
        ),
        TOOL.replace("Equipment.token+YouCtrl", "Equipment.YouCtrl"),
        TOOL.replace("Defined$ Targeted", "Defined$ Self"),
        WAVE.replace("UntilEndOfTurn", "UntilYourNextTurn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
// D-1267. Use a target of this instruction or a prior instruction as the model.
const DANCE: &str = "Name:Test Brass Dance\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ Clone | Defined$ Targeted | ValidTgts$ Creature.YouCtrl | CloneTarget$ Valid Creature.NotDefinedTargeted | Duration$ UntilEndOfTurn | NonLegendary$ True | SpellDescription$ Text.\nOracle:Each other creature becomes a copy of target creature you control until end of turn, except it isn't legendary.";
const REUSE: &str = "Name:Test Brass Memory\nManaCost:1\nTypes:Creature Golem\nPT:1/1\n\
 A:AB$ PutCounter | ActivationZone$ Graveyard | SorcerySpeed$ True | Cost$ 1 ExileFromGrave<1/CARDNAME/this card> | ValidTgts$ Creature.nonLegendary+YouCtrl | CounterType$ P1P1 | CounterNum$ 1 | SubAbility$ Copy | SpellDescription$ Text.\n\
 SVar:Copy:DB$ Clone | Defined$ Targeted | CloneTarget$ Valid Creature.YouCtrl+NotDefinedTargeted | Duration$ UntilEndOfTurn\nOracle:Put a +1/+1 counter on target nonlegendary creature you control. Your other creatures copy it until end of turn.";
const STAR: &str = "Name:Test Brass Star\nManaCost:3\nTypes:Legendary Creature Bird\nPT:3/4\nK:Flying\nOracle:Flying";
const VEIL: &str =
    "Name:Test Brass Shade\nManaCost:2\nTypes:Creature Shade\nPT:2/2\nK:Shroud\nOracle:Shroud";
const FOX: &str = "Name:Test Brass Fox\nManaCost:2\nTypes:Creature Fox\nPT:2/3\nOracle:";
const REMOVE: &str = "Name:Test Brass Fall\nManaCost:0\nTypes:Instant\n\
 A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.";
fn brass() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[STAR, VEIL, FOX, DANCE, REUSE, REMOVE], &[]),
        1267,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
#[test]
fn exclude_the_original_and_remove_legendary_only_from_the_copies() {
    for remove in [false, true] {
        let mut sc = brass();
        let star = sc.card(A, Battlefield, "Test Brass Star");
        let mine = sc.card(A, Battlefield, "Test Brass Shade");
        let opposing = sc.card(B, Battlefield, "Test Brass Fox");
        let spell = sc.card(A, Hand, "Test Brass Dance");
        sc.card(A, Hand, "Test Brass Fall");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(spell)).join(" ").to_lowercase();
        assert!(
            text.contains("other creature")
                && text.contains("target creature you control")
                && text.contains("isn't legendary"),
            "{text}"
        );
        s.cast("Test Brass Dance").target_object(star).pay();
        if remove {
            s.cast("Test Brass Fall")
                .target_object(star)
                .pay()
                .pass_all();
        }
        s.pass_all();
        assert_eq!(
            s.count(|e| matches!(e, Event::BecameCopy { .. })),
            if remove { 0 } else { 2 }
        );
        if !remove {
            assert!(s.st.object(star).copy.is_none());
            assert!(
                chars(&s.st, star)
                    .supertypes
                    .contains(&card_model::Supertype::Legendary)
            );
        }
        for id in [mine, opposing] {
            let c = chars(&s.st, id);
            assert_eq!(c.has(Keyword::Flying), !remove);
            assert!(!c.supertypes.contains(&card_model::Supertype::Legendary));
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for game in [&mut s, &mut saved] {
            for _ in 0..32 {
                if game.st.turn.active == B {
                    break;
                }
                if game.kind() == ChoiceKind::DeclareAttackers {
                    game.respond(Response::Pick(vec![]));
                } else {
                    game.pass_all();
                }
            }
            assert_eq!(game.st.turn.active, B);
            assert!(chars(&game.st, mine).has(Keyword::Shroud));
            assert!(chars(&game.st, opposing).has_subtype("Fox"));
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn a_parent_target_keeps_its_counter_and_only_your_other_creatures_copy() {
    let mut sc = brass();
    let original = sc.card(A, Battlefield, "Test Brass Fox");
    let mine = sc.card(A, Battlefield, "Test Brass Shade");
    let opposing = sc.card(B, Battlefield, "Test Brass Shade");
    sc.card(A, Battlefield, "Test Brass Star");
    sc.card(A, Battlefield, "Forest");
    sc.card(A, Graveyard, "Test Brass Memory");
    let mut s = Script::new(sc.build());
    s.activate("Test Brass Memory");
    assert_eq!(s.options().len(), 1);
    s.target_object(original).pay().pass_all();
    assert!(s.find(A, Exile, "Test Brass Memory").is_some());
    assert_eq!(
        s.st.object(original)
            .counters_of(card_model::CounterKind::PlusOne),
        1
    );
    assert_eq!(chars(&s.st, original).power, Some(3));
    assert!(s.st.object(original).copy.is_none());
    assert_eq!(chars(&s.st, mine).power, Some(2));
    assert!(chars(&s.st, mine).has_subtype("Fox"));
    assert!(chars(&s.st, opposing).has_subtype("Shade"));
    assert_eq!(s.count(|e| matches!(e, Event::BecameCopy { .. })), 2);
}
#[test]
fn reject_wrong_recipients_modifiers_and_missing_models() {
    for bad in [
        DANCE.replace("NotDefinedTargeted", "DefinedTargeted"),
        DANCE.replace("NonLegendary$ True", "NonLegendary$ False"),
        DANCE.replace("Defined$ Targeted", "Defined$ Self"),
        DANCE.replace("Duration$ UntilEndOfTurn", "Duration$ Permanent"),
        REUSE.replace("ValidTgts$ Creature.nonLegendary+YouCtrl", "Defined$ Self"),
        REUSE.replace("Defined$ Targeted", "Defined$ TriggeredCard"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}")
    }
}
#[test]
fn a_nonlegendary_model_can_belong_to_an_opponent() {
    let spell = DANCE
        .replace("Creature.YouCtrl", "Creature.nonLegendary")
        .replace("NonLegendary$ True | ", "")
        .replace(
            "target creature you control",
            "target nonlegendary creature",
        )
        .replace(", except it isn't legendary", "");
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[STAR, FOX, &spell], &[]),
        1267,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let star = sc.card(A, Battlefield, "Test Brass Star");
    let model = sc.card(B, Battlefield, "Test Brass Fox");
    sc.card(A, Hand, "Test Brass Dance");
    let mut s = Script::new(sc.build());
    s.cast("Test Brass Dance");
    assert_eq!(s.options().len(), 1);
    s.target_object(model).pay().pass_all();
    assert!(chars(&s.st, star).has_subtype("Fox"));
    assert!(
        !chars(&s.st, star)
            .supertypes
            .contains(&card_model::Supertype::Legendary)
    );
    assert!(s.st.object(model).copy.is_none());
}

// D-1532. Only the model is targeted. Gather the recipients once,
// including any Auras and creatures with shroud.
const TIDE: &str = "Name:Test Silver Tide\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ Clone | Defined$ Targeted | CloneTarget$ Valid Permanent.nonLand+YouCtrl | ValidTgts$ Permanent.nonAura | SpellDescription$ Text.\nOracle:Each nonland permanent you control becomes a copy of target non-Aura permanent.";
const COAT: &str = "Name:Test Silver Coat\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
 S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature | SetColor$ Green | Description$ Text.\nOracle:Enchant creature";
fn silver() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[TIDE, COAT, FOX, VEIL, REMOVE, CROWN], &[]),
        1532,
    );
    sc.turn(A, Step::PostcombatMain);
    sc.card(A, Hand, "Test Silver Tide");
    sc.card(A, Hand, "Test Brass Fall");
    sc.library(B, "Forest", 4);
    sc
}
#[test]
fn cr_707_4_copy_an_opposing_land_without_targeting_the_recipients() {
    let mut sc = silver();
    let model = sc.card(B, Battlefield, "Forest");
    let land = sc.card(A, Battlefield, "Swamp");
    let other = sc.card(B, Battlefield, "Test Brass Fox");
    let shade = sc.card(A, Battlefield, "Test Brass Shade");
    let equipment = sc.card(A, Battlefield, "Test Copper Crown");
    let aura = sc.card(A, Battlefield, "Test Silver Coat");
    sc.attach(aura, other);
    sc.counters(shade, card_model::CounterKind::PlusOne, 2);
    sc.tapped(shade);
    let mut s = Script::new(sc.build());
    let spell = s.find(A, Hand, "Test Silver Tide").unwrap();
    let desc = rules_text(s.st.card_def(spell)).join(" ").to_lowercase();
    assert!(
        desc.contains(
            "each nonland permanent you control becomes a copy of target non-aura permanent"
        ),
        "{desc}"
    );
    s.cast("Test Silver Tide");
    for id in [model, land, other, equipment, shade, aura] {
        assert_eq!(
            s.options().contains(&OptionDesc::Target {
                target: engine_core::stack::Target::Object(id)
            }),
            id != shade && id != aura
        );
    }
    s.target_object(model);
    let mut again = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut again] {
        g.pass_all();
        for _ in 0..8 {
            if g.st.turn.active == B {
                break;
            }
            g.pass_all();
        }
        assert_eq!(g.st.turn.active, B);
        assert_eq!(g.count(|e| matches!(e, Event::BecameCopy { .. })), 3);
        for id in [shade, aura, equipment] {
            let c = chars(&g.st, id);
            assert_eq!(c.name, "Forest");
            assert_eq!(c.controller, A);
            assert!(c.is(CardType::Land));
        }
        assert!(g.st.object(shade).tapped);
        assert_eq!(
            g.st.object(shade)
                .counters_of(card_model::CounterKind::PlusOne),
            2
        );
        for id in [land, other, model] {
            assert!(g.st.object(id).copy.is_none());
        }
    }
    assert_eq!(s.st.state_hash(), again.st.state_hash());
}
#[test]
fn copy_an_eligible_model_onto_itself_or_fizzle_when_the_model_is_gone() {
    for remove in [true, false] {
        let mut sc = silver();
        let model = sc.card(A, Battlefield, "Test Brass Fox");
        let shade = sc.card(A, Battlefield, "Test Brass Shade");
        let mut s = Script::new(sc.build());
        s.cast("Test Silver Tide").target_object(model);
        if remove {
            s.cast("Test Brass Fall").target_object(model).pass_all();
        }
        s.pass_all();
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(remove)
        );
        assert_eq!(
            s.count(|e| matches!(e, Event::BecameCopy { .. })),
            if remove { 0 } else { 2 }
        );
        assert_eq!(chars(&s.st, shade).has_subtype("Fox"), !remove);
        if !remove {
            assert!(s.st.object(model).copy.is_some());
        }
    }
}
#[test]
fn nonland_copy_requires_its_whole_target_and_recipient_pair() {
    assert!(
        forge_test_blockers(TIDE).is_empty(),
        "{:?}",
        forge_test_blockers(TIDE)
    );
    for (from, to) in [
        ("Permanent.nonAura", "Permanent"),
        ("Permanent.nonLand+YouCtrl", "Permanent.nonLand"),
        ("Defined$ Targeted", "Defined$ Self"),
        (
            "Defined$ Targeted",
            "Defined$ Targeted | NonLegendary$ True",
        ),
        (
            "Defined$ Targeted",
            "Defined$ Targeted | Duration$ UntilEndOfTurn",
        ),
    ] {
        assert!(
            !forge_test_blockers(&TIDE.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}
