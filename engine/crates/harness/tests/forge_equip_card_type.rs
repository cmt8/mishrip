//! D-327. See docs/rules-notes/d327-equip-card-type.md.
use card_model::{CardType, Chosen, describe};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, player_view, step};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const KEY: &str = "Name:Test Brass Orrery\nManaCost:0\nTypes:Artifact\n\
    K:ETBReplacement:Other:Select\n\
    SVar:Select:DB$ ChooseType | Defined$ You | Type$ Card | ValidTypes$ Artifact,Creature,Instant | SpellDescription$ As CARDNAME enters, choose artifact, creature, or instant.\n\
    S:Mode$ ReduceCost | ValidCard$ Card.ChosenType | Type$ Spell | Activator$ You | Amount$ 1 | Description$ Text.\nOracle:As this enters, choose artifact, creature, or instant. Spells you cast of the chosen type cost {1} less to cast.";
const BUCKLE: &str =
    "Name:Test Brass Buckle\nManaCost:1\nTypes:Artifact Equipment\nK:Equip:3\nOracle:Equip {3}";
const KNIGHT: &str =
    "Name:Test Iron Knight\nManaCost:1 U\nTypes:Artifact Creature Knight\nPT:1/1\nOracle:";
const GUIDE: &str = "Name:Test Iron Guide\nManaCost:1\nTypes:Creature Elf\nPT:1/2\n\
    S:Mode$ Continuous | Affected$ Equipment.YouCtrl | Condition$ Metalcraft | AddKeyword$ Equip:0 | Description$ Text.\nOracle:Text.";
const SMASH: &str = "Name:Test Bent Metal\nManaCost:0\nTypes:Instant\n\
    A:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Destroy target artifact.";

fn setup(extra: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(extra, &[]),
        327,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 12);
    }
    sc
}

#[test]
fn cr_614_12a_choose_from_the_list_before_entering_and_publish_the_result() {
    let mut sc = setup(&[KEY, BUCKLE, KNIGHT, GUIDE]);
    sc.cards(
        A,
        Hand,
        &[
            "Test Brass Orrery",
            "Test Iron Knight",
            "Test Iron Guide",
            "Test Brass Buckle",
        ],
    );
    sc.card(A, Battlefield, "Island");
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast("Test Iron Knight"));
    s.cast("Test Brass Orrery").pass_all();
    assert!(matches!(s.kind(), ChoiceKind::Choose { .. }));
    assert!(s.find(A, Battlefield, "Test Brass Orrery").is_none());
    assert!(player_view(&s.st, B).decision.is_none());
    assert_eq!(
        s.options(),
        [CardType::Artifact, CardType::Creature, CardType::Instant]
            .map(|kind| OptionDesc::CardType { kind })
    );
    assert_eq!(
        harness::text::option_line(&player_view(&s.st, A), &s.options()[0]),
        "Artifact"
    );
    let mut replay = load_json(&save_json(&s.st)).unwrap();
    step(&mut replay, Response::Pick(vec![0])).unwrap();
    s.respond(Response::Pick(vec![0]));
    assert_eq!(save_json(&replay), save_json(&s.st));
    let id = s.find(A, Battlefield, "Test Brass Orrery").unwrap();
    let view = player_view(&s.st, B);
    assert_eq!(
        view.battlefield.iter().find(|o| o.id == id).unwrap().chosen,
        [Chosen::CardType(CardType::Artifact)]
    );
    let text = describe::rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("choose artifact, creature or instant"),
        "{text}"
    );
    s.cast("Test Iron Knight").pay().pass_all();
    assert!(!s.can_cast("Test Iron Guide"));
    s.cast("Test Brass Buckle").pass_all();
    assert!(s.find(A, Battlefield, "Test Brass Buckle").is_some());
}

#[test]
fn cr_205_2b_card_type_is_independent_of_creature_types() {
    let purge = "Name:Test Iron Purge\nManaCost:0\nTypes:Sorcery\n\
        A:SP$ ChooseType | Defined$ You | Type$ Card | ValidTypes$ Artifact,Enchantment | SubAbility$ Remove | SpellDescription$ Text.\n\
        SVar:Remove:DB$ DestroyAll | ValidCards$ Creature.IsNotChosenType | Zone$ Battlefield\nOracle:Choose artifact or enchantment. Destroy all creatures that aren't of the chosen type.";
    let elf = "Name:Test Iron Guide\nManaCost:1\nTypes:Creature Elf\nPT:1/2\nK:Changeling\nOracle:Changeling";
    let mut sc = setup(&[purge, KNIGHT, elf]);
    let knight = sc.card(A, Battlefield, "Test Iron Knight");
    let guide = sc.card(B, Battlefield, "Test Iron Guide");
    sc.card(A, Hand, "Test Iron Purge");
    let mut s = Script::new(sc.build());
    s.cast("Test Iron Purge").pass_all();
    s.pick("artifact", |_, o| {
        matches!(
            o,
            OptionDesc::CardType {
                kind: CardType::Artifact
            }
        )
    });
    assert!(s.st.still_there(knight));
    assert!(!s.st.still_there(guide));
}

#[test]
fn cr_702_6_separate_equip_activations_and_a_grant_lost_before_resolution() {
    for n in [2, 3] {
        let mut sc = setup(&[GUIDE, KNIGHT, BUCKLE, SMASH]);
        sc.cards(
            A,
            Battlefield,
            &["Test Iron Guide", "Island", "Island", "Island"],
        );
        sc.card(A, Hand, "Test Bent Metal");
        let buckle = sc.card(A, Battlefield, "Test Brass Buckle");
        let knight = sc.card(A, Battlefield, "Test Iron Knight");
        let third = (n == 3).then(|| sc.card(A, Battlefield, "Test Brass Buckle"));
        sc.card(B, Battlefield, "Test Iron Knight");
        let mut s = Script::new(sc.build());
        let activations = |s: &Script| {
            s.options()
                .iter()
                .filter_map(|o| match o {
                    OptionDesc::ActivateAbility { source, ability } if *source == buckle => {
                        Some(ability.granted)
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        if let Some(third) = third {
            assert_eq!(activations(&s), [false, true]);
            s.pick("equip for zero",|_,o|matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==buckle&&ability.granted));
            assert_eq!(s.options().len(), 2);
            s.target_object(knight);
            assert!(activations(&s).is_empty());
            s.cast("Test Bent Metal")
                .target_object(third)
                .pass_all()
                .pass_all();
            assert_eq!(s.st.object(buckle).attached_to, Some(knight));
        }
        assert_eq!(activations(&s), [false]);
    }
}

#[test]
fn cr_702_6c_a_granted_quality_limits_only_that_equip_ability() {
    let guide = GUIDE.replace(
        "Condition$ Metalcraft | AddKeyword$ Equip:0",
        "AddKeyword$ Equip:0:Creature.YouCtrl+Knight:Knight",
    );
    let mut sc = setup(&[&guide, KNIGHT, BUCKLE]);
    sc.cards(A, Battlefield, &["Test Iron Guide", "Test Brass Buckle"]);
    sc.card(B, Battlefield, "Test Iron Knight");
    let knight = sc.card(A, Battlefield, "Test Iron Knight");
    let mut s = Script::new(sc.build());
    s.activate("Test Brass Buckle");
    assert_eq!(s.options().len(), 1);
    s.target_object(knight).pass_all();
    let buckle = s.find(A, Battlefield, "Test Brass Buckle").unwrap();
    assert_eq!(s.st.object(buckle).attached_to, Some(knight));
}

#[test]
fn malformed_choices_and_granted_costs_stay_blocked() {
    for bad in [
        KEY.replace("Artifact,Creature,Instant", "Creature,Land,Nonland"),
        KEY.replace("Artifact,Creature,Instant", "Creature,Creature"),
        KEY.replace("Defined$ You", "Defined$ Opponent"),
        GUIDE.replace("Equip:0", "Equip:1:::ActivationLimit$ 1"),
        GUIDE.replace("Equip:0", "Equip:0:Planeswalker.YouCtrl:planeswalker"),
        GUIDE.replace("Equip:0", "Equip:0:Creature.OppCtrl:opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_608_2c_a_spell_uses_its_card_type_choice_for_the_revealed_cards() {
    use engine_core::zones::Zone::{Graveyard, Library};
    let look = "Name:Test Find Metal\nManaCost:0\nTypes:Sorcery\n\
        A:SP$ ChooseType | Type$ Card | ValidTypes$ Creature,Land | SubAbility$ Sort | SpellDescription$ Text.\n\
        SVar:Sort:DB$ Dig | DigNum$ 2 | Reveal$ True | ChangeNum$ All | ChangeValid$ Card.ChosenType | DestinationZone2$ Graveyard\n\
        Oracle:Choose creature or land. Reveal the top two cards of your library. Put all cards of the chosen type revealed this way into your hand and the rest into your graveyard.";
    let mut sc = setup(&[look, KNIGHT]);
    sc.card(A, Hand, "Test Find Metal");
    sc.card(A, Library, "Test Iron Knight");
    let mut s = Script::new(sc.build());
    s.cast("Test Find Metal").pass_all();
    s.pick("creature", |_, o| {
        matches!(
            o,
            OptionDesc::CardType {
                kind: CardType::Creature
            }
        )
    });
    assert!(s.find(A, Hand, "Test Iron Knight").is_some());
    assert!(s.find(A, Graveyard, "Island").is_some());
}

#[test]
fn cr_607_2d_an_entry_choice_also_binds_a_casting_prohibition() {
    let seal = KEY
        .replace(
            "ReduceCost | ValidCard$ Card.ChosenType | Type$ Spell | Activator$ You | Amount$ 1",
            "CantBeCast | ValidCard$ Card.ChosenType",
        )
        .replace(
            "Spells you cast of the chosen type cost {1} less to cast.",
            "Players can't cast spells of the chosen type.",
        );
    let mut sc = setup(&[&seal, KNIGHT, BUCKLE]);
    sc.cards(
        A,
        Hand,
        &["Test Brass Orrery", "Test Iron Knight", "Test Brass Buckle"],
    );
    sc.cards(A, Battlefield, &["Island"; 2]);
    let mut s = Script::new(sc.build());
    assert!(s.can_cast("Test Iron Knight"));
    s.cast("Test Brass Orrery").pass_all();
    s.pick("creature", |_, o| {
        matches!(
            o,
            OptionDesc::CardType {
                kind: CardType::Creature
            }
        )
    });
    assert!(!s.can_cast("Test Iron Knight"));
    assert!(s.can_cast("Test Brass Buckle"));
}

// D-1520. The granted static bonus belongs to each Treasure.
const HOARD: &str = "Name:Test Coffer Master\nManaCost:1\nTypes:Artifact Creature Pirate\nPT:2/3\n\
S:Mode$ Continuous | Affected$ Treasure.YouCtrl | AddType$ Equipment | AddStaticAbility$ Host | AddKeyword$ Equip:3 & Equip:1:Creature.Pirate+YouCtrl:Pirate | Description$ Text.\n\
SVar:Host:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | AddPower$ 2\nOracle:Text.";
const COIN: &str = "Name:Test Alloy Coin\nManaCost:1\nTypes:Artifact Treasure\nOracle:";

#[test]
fn granting_equipment_makes_each_treasure_modify_its_own_host() {
    use engine_core::layers::chars;
    let mut sc = setup(&[HOARD, COIN, KNIGHT, SMASH, BUCKLE]);
    let master = sc.card(A, Battlefield, "Test Coffer Master");
    let knight = sc.card(A, Battlefield, "Test Iron Knight");
    let a = sc.card(A, Battlefield, "Test Alloy Coin");
    let b = sc.card(A, Battlefield, "Test Alloy Coin");
    let other = sc.card(B, Battlefield, "Test Alloy Coin");
    sc.attach(a, knight);
    sc.card(A, Battlefield, "Island");
    sc.card(A, Hand, "Test Bent Metal");
    let mut s = Script::new(sc.build());
    let text = describe::rules_text(s.st.card_def(master))
        .join(" ")
        .to_lowercase();
    assert!(
        text.contains("equipped creature") && text.contains("+2/+0"),
        "{text}"
    );
    assert!(
        !chars(&s.st, other)
            .subtypes
            .iter()
            .any(|t| t == "Equipment")
    );
    assert_eq!(chars(&s.st, knight).power, Some(3));
    assert_eq!(chars(&s.st, master).power, Some(2));
    for kind in ["Treasure", "Equipment"] {
        assert!(chars(&s.st, b).subtypes.iter().any(|t| t == kind));
    }
    s.pick(
        "pirate equip",
        |_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==b),
    );
    assert_eq!(s.options().len(), 1);
    s.target_object(master).pay().pass_all();
    assert_eq!(s.st.object(b).attached_to, Some(master));
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        assert_eq!(chars(&g.st, knight).power, Some(3));
        assert_eq!(chars(&g.st, master).power, Some(4));
        g.cast("Test Bent Metal").target_object(master).pass_all();
        assert_eq!(chars(&g.st, knight).power, Some(1));
        for id in [a, b] {
            assert_eq!(g.st.object(id).attached_to, None);
            assert!(!chars(&g.st, id).subtypes.iter().any(|t| t == "Equipment"));
        }
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}

#[test]
fn an_equipped_bonus_cannot_be_granted_without_the_type_change() {
    let known = HOARD.replace(
        "Types:Artifact Creature Pirate",
        "Types:Artifact Creature Pirate Equipment Treasure Vehicle",
    );
    assert!(
        forge_test_blockers(&known).is_empty(),
        "{:?}",
        forge_test_blockers(&known)
    );
    for bad in [
        known.replace("AddType$ Equipment | ", ""),
        known.replace("AddType$ Equipment", "AddType$ Vehicle"),
        known.replace("Treasure.YouCtrl", "Creature.YouCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
