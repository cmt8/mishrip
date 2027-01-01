//! D-422. See docs/rules-notes/d422-gain-activated.md.
use card_model::{
    AbilityDef, CardDefId, CounterKind, ManaType, color_identity, describe::rules_text,
};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Hollow Dancer";
const COPY: &str = "Name:Test Hollow Dancer\nManaCost:2\nTypes:Artifact Creature Toy\nPT:2/2\nS:Mode$ Continuous | AffectedDefined$ Self | EffectZone$ Battlefield | GainsAbilitiesOf$ Creature.YouCtrl+!sharesNameWith Self | Description$ Text.\nOracle:Text.";
const NAME_FILTER: &str = "Creature.YouCtrl+!sharesNameWith Self";
const DANCER: &str = "Test Reed Dancer";
const ELF: &str = "Name:Test Reed Dancer\nManaCost:0\nTypes:Creature Elf\nPT:1/2\nK:Flying\nA:AB$ PutCounter | Cost$ 0 | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1 | ActivationLimit$ 1 | SpellDescription$ Text.\nT:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Gain | TriggerDescription$ Text.\nSVar:Gain:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
const GIFT: &str = "Name:Test Reed School\nManaCost:0\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Elf.YouCtrl | AddAbility$ Win | Description$ Text.\nSVar:Win:AB$ GainLife | Cost$ T | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const ERASE: &str = "Name:Test Chordless Dusk\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Creature | RemoveAllAbilities$ True | SpellDescription$ Text.\nOracle:Text.";
const DROP: &str = "Name:Test Scratch\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const SPRING: &str = "Name:Test Spring Elemental\nManaCost:no cost\nTypes:Land Creature Island Elemental\nPT:1/3\nOracle:";
const SPRITE: &str = "Name:Test Reed Sprite\nManaCost:0\nTypes:Creature Faerie\nPT:1/1\nA:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
fn scene(source: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[source, ELF, GIFT, ERASE, DROP, SPRING, SPRITE], &[]),
        422,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn offered(s: &Script, recipient: ObjectId, from: ObjectId) -> bool {
    s.has(|_,o| matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==recipient && ability.gained_from==Some(from.0)))
}
fn received(s: &Script, recipient: ObjectId, from: ObjectId) -> usize {
    chars(&s.st, recipient)
        .abilities
        .iter()
        .filter(|a| a.gained_from == Some(from.0))
        .count()
}
#[test]
fn cr_201_5b_rebinds_self_and_keeps_activated_abilities_only() {
    let mut sc = scene(COPY);
    let id = sc.card(A, Battlefield, NAME);
    let one = sc.card(A, Battlefield, DANCER);
    let two = sc.card(B, Battlefield, DANCER);
    let mut s = Script::new(sc.build());
    assert!(offered(&s, id, one));
    assert!(!offered(&s, id, two));
    assert_eq!(received(&s, id, one), 1);
    assert!(chars(&s.st, id).keywords.is_empty());
    let words = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        words.contains("activated abilities of creatures you control")
            && words.contains("same name"),
        "{words}"
    );
    s.activate(NAME).pay().pass_all();
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 1);
    assert_eq!(s.st.object(one).counters_of(CounterKind::PlusOne), 0);
    assert!(!offered(&s, id, one));
    assert!(s.has(|_, o| matches!(o, OptionDesc::ActivateAbility{source,..} if *source==one)));
}
#[test]
fn cr_602_5c_two_donors_have_independent_limits_even_when_the_used_one_leaves() {
    let mut sc = scene(COPY);
    let id = sc.card(A, Battlefield, NAME);
    let one = sc.card(A, Battlefield, DANCER);
    let two = sc.card(A, Battlefield, DANCER);
    sc.card(A, Hand, "Test Scratch");
    let mut s = Script::new(sc.build());
    assert!(offered(&s, id, one) && offered(&s, id, two));
    s.pick("activate from the first",|_,o|matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==id && ability.gained_from==Some(one.0))).pay();
    s.cast("Test Scratch").target_object(one).pay();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all().pass_all();
        assert!(!offered(g, id, one) && offered(g, id, two));
        g.activate(NAME).pay().pass_all();
        assert!(!offered(g, id, two));
        assert_eq!(g.st.object(id).counters_of(CounterKind::PlusOne), 2);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_613_8a_later_ability_grants_and_removals_change_the_result() {
    let mut sc = scene(COPY);
    let id = sc.card(A, Battlefield, NAME);
    let elf = sc.card(A, Battlefield, DANCER);
    sc.cards(A, Hand, &["Test Reed School", "Test Chordless Dusk"]);
    let mut s = Script::new(sc.build());
    assert_eq!(received(&s, id, elf), 1);
    s.cast("Test Reed School").pay().pass_all();
    assert_eq!(received(&s, id, elf), 2);
    s.pick("use the new grant",|_,o|matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==id && ability.granted)).pay().pass_all();
    assert!(s.st.object(id).tapped && !s.st.object(elf).tapped);
    assert_eq!(s.st.player(A).life, 43);
    s.cast("Test Chordless Dusk")
        .target_object(elf)
        .pay()
        .pass_all();
    assert_eq!(received(&s, id, elf), 0);
}
#[test]
fn cr_201_2a_exclude_a_permanent_with_the_same_name() {
    let source = COPY.replace(
        "Oracle:",
        "A:AB$ GainLife | Cost$ T | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:",
    );
    let mut sc = scene(&source);
    let id = sc.card(A, Battlefield, NAME);
    let peer = sc.card(A, Battlefield, NAME);
    let s = Script::new(sc.build());
    assert_eq!(received(&s, id, peer), 0);
    assert_eq!(chars(&s.st, id).abilities.len(), 2);
}
#[test]
fn cr_305_6_intrinsic_and_printed_mana_abilities_rebind_and_survive_loading() {
    let mut sc = scene(COPY);
    let id = sc.card(A, Battlefield, NAME);
    let spring = sc.card(A, Battlefield, "Test Spring Elemental");
    let sprite = sc.card(A, Battlefield, "Test Reed Sprite");
    let s = Script::new(sc.build());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(s.st.catalog, saved.st.catalog);
    assert!(color_identity(saved.st.card_def(id)).is_empty());
    assert!(
        !saved
            .st
            .catalog
            .defs
            .iter()
            .any(|d| d == saved.st.catalog.get(CardDefId::LAND_MANA))
    );
    assert!(chars(&saved.st, id).land_types.is_empty());
    let view = player_view(&saved.st, B);
    let abilities = &view
        .battlefield
        .iter()
        .find(|o| o.id == id)
        .unwrap()
        .granted;
    assert_eq!(abilities.len(), 2);
    for a in abilities {
        assert!(matches!(
            saved.st.catalog.ability(*a),
            AbilityDef::Mana { .. }
        ));
    }
    assert_eq!(received(&saved, id, spring), 1);
    assert_eq!(received(&saved, id, sprite), 1);
    saved.tap(NAME, ManaType::Blue);
    assert!(saved.st.object(id).tapped && !saved.st.object(spring).tapped);
}
#[test]
fn cr_113_6_use_graveyards_and_current_control_as_specified() {
    for (source, mine, theirs) in [("Creature", true, true), ("Creature.YouOwn", true, false)] {
        let mut sc = scene(&COPY.replace(
            NAME_FILTER,
            &format!("{source} | GainsAbilitiesOfZones$ Graveyard"),
        ));
        let id = sc.card(A, Battlefield, NAME);
        let one = sc.card(A, Graveyard, DANCER);
        let two = sc.card(B, Graveyard, DANCER);
        let board = sc.card(A, Battlefield, DANCER);
        let s = Script::new(sc.build());
        assert_eq!(offered(&s, id, one), mine);
        assert_eq!(offered(&s, id, two), theirs);
        assert!(!offered(&s, id, board));
    }
}
#[test]
fn cr_613_1f_recipient_reads_donors_counters_and_excludes_itself() {
    let mut sc = scene(&COPY.replace(NAME_FILTER, "Creature.Other+counters_GE1_P1P1"));
    let id = sc.card(A, Battlefield, NAME);
    let one = sc.card(A, Battlefield, DANCER);
    let two = sc.card(B, Battlefield, DANCER);
    sc.counters(id, CounterKind::PlusOne, 1);
    sc.counters(two, CounterKind::PlusOne, 1);
    let s = Script::new(sc.build());
    assert!(!offered(&s, id, one));
    assert!(offered(&s, id, two));
}
#[test]
fn private_zones_and_incomplete_restrictions_stay_blocked() {
    for filter in [
        "Creature | GainsAbilitiesOfZones$ Library",
        "Creature | GainsAbilitiesOfZones$ Hand",
        "Creature | GainsValidAbilities$ Activated.Loyalty | GainsAbilitiesOfZones$ Graveyard",
        "Creature | GainsAbilitiesLimitPerTurn$ 1",
        "Creature.powerGE2",
    ] {
        let bad = COPY.replace(NAME_FILTER, filter);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_607_5a_a_linked_choice_is_not_inherited() {
    let choice = "K:ETBReplacement:Other:Pick\nSVar:Pick:DB$ ChooseColor | Defined$ You | SpellDescription$ As CARDNAME enters, choose a color.\n";
    let donor = format!(
        "Name:Test Palette\nManaCost:0\nTypes:Creature Elf\nPT:1/1\n{choice}A:AB$ Mana | Cost$ T | Produced$ Combo B Chosen | SpellDescription$ Text.\nOracle:As this creature enters, choose a color.\\n{{T}}: Add {{B}} or one mana of the chosen color."
    );
    let recipient = COPY
        .replace("ManaCost:2", "ManaCost:0")
        .replace("S:Mode", &format!("K:Haste\n{choice}S:Mode"));
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&donor, &recipient], &[]),
        422,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Palette");
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .pay()
        .pass_all()
        .pick("green for the recipient", |_, o| {
            matches!(
                o,
                OptionDesc::Color {
                    color: card_model::Color::Green
                }
            )
        });
    let id = s.find(A, Battlefield, NAME).unwrap();
    let offered: Vec<_> = s
        .options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::TapForMana { source, mana, .. } if *source == id => Some(*mana),
            _ => None,
        })
        .collect();
    assert_eq!(offered, [ManaType::Black]);
}
#[test]
fn ordinary_ability_ids_keep_the_legacy_fields_and_hashes() {
    use card_model::AbilityId;
    use engine_core::hash::stable_hash;
    #[derive(serde::Serialize)]
    struct OldId {
        card: CardDefId,
        index: u16,
        granted: bool,
    }
    for granted in [false, true] {
        let old = OldId {
            card: CardDefId(6),
            index: 2,
            granted,
        };
        let json = serde_json::to_string(&old).unwrap();
        let ordinary: AbilityId = serde_json::from_str(&json).unwrap();
        assert_eq!(ordinary.gained_from, None);
        assert_eq!(stable_hash(&ordinary), stable_hash(&old));
        assert_eq!(serde_json::to_string(&ordinary).unwrap(), json);
        let acquired = AbilityId {
            gained_from: Some(10),
            ..ordinary
        };
        assert_ne!(stable_hash(&ordinary), stable_hash(&acquired));
        assert_eq!(
            serde_json::from_str::<AbilityId>(&serde_json::to_string(&acquired).unwrap()).unwrap(),
            acquired
        );
    }
}
#[test]
fn cr_305_6_every_basic_land_type_has_its_ability_in_a_graveyard() {
    let mut sc = scene(&COPY.replace(NAME_FILTER, "Land | GainsAbilitiesOfZones$ Graveyard"));
    let id = sc.card(A, Battlefield, NAME);
    sc.cards(
        B,
        Graveyard,
        &["Plains", "Island", "Swamp", "Mountain", "Forest"],
    );
    let s = Script::new(sc.build());
    let mut mana: Vec<_> = s
        .options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::TapForMana { source, mana, .. } if *source == id => Some(*mana),
            _ => None,
        })
        .collect();
    mana.sort();
    assert_eq!(mana, &ManaType::ALL[..5]);
}
