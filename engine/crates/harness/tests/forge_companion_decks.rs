//! D-1220. See docs/rules-notes/d1220-companion-decks.md.
use card_db::{Deck, Source, load_deck_file, validate_commander_deck, validate_constructed_deck};
use card_model::{
    CardCatalog, ManaCost,
    deck::CompanionRequirement::{self, *},
    describe::rules_text,
};
use harness::forge_test_catalog;

const GUARD: &str = "Name:Test Reed Guard\nManaCost:1 G\nTypes:Legendary Creature Elf\nPT:1/2\nK:Partner\nOracle:Partner";
const RIDER: &str = "Name:Test Mist Rider\nManaCost:1 U\nTypes:Legendary Creature Bird\nPT:1/2\nK:Partner\nOracle:Partner";
const GUEST: &str = "Name:Test Shore Guest\nVariant:UniversesWithin:FlavorName:Test Alternate Guest\nManaCost:1 U G\nTypes:Legendary Creature Fox\nPT:1/2\nOracle:";
const STAFF: &str = "Name:Test Tall Staff\nManaCost:3\nTypes:Artifact\nA:AB$ GainLife | Cost$ T | LifeAmount$ 1\nOracle:Text.";
const SPELL: &str =
    "Name:Test Sun Ray\nManaCost:3\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1\nOracle:Text.";
const TWO: &str = "Name:Test Rest\nManaCost:1 G\nTypes:Instant\nAlternateMode:Split\nA:SP$ GainLife | LifeAmount$ 1\nOracle:Text.\n\nALTERNATE\n\nName:Test Respite\nManaCost:1 U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2\nOracle:Text.";
const PAIR: &str = r#"DeckFile(name:"Test Pair",commander:Some("Test Reed Guard"),partner:Some("Test Mist Rider"), companion:Some("Test Alternate Guest"),cards:[(49,"Forest"),(49,"Island")])"#;

fn data(rule: CompanionRequirement) -> (CardCatalog, Deck) {
    let predicate = match rule {
        PermanentsAtMostTwo => "Permanent.cmcLE2,Instant,Sorcery",
        ActivatedPermanents => "Permanent.hasAbility Activated,Instant,Sorcery",
        UniqueManaSymbols => "Special:UniqueManaSymbols",
        EvenManaValues => "Card.cmcM20",
        TwentyExtraCards => "Special:DeckSizePlus20",
        ListedCreatureTypes => {
            "Creature.Cat,Creature.Elemental,Creature.Nightmare,Creature.Dinosaur,Creature.Beast,Card.nonCreature"
        }
        NonlandsAtLeastThree => "Card.cmcGE3,Land",
        OddNonlands => "Card.cmcM21,Land",
        DistinctNonlandNames => "Special:UniqueNames",
        SharedNonlandType => "Special:SharesCardType",
    };
    let guest = GUEST.replace(
        "Oracle:",
        &format!("K:Companion:{predicate}:Text.\nOracle:Text."),
    );
    let c = (*forge_test_catalog(&[GUARD, RIDER, &guest, STAFF, SPELL, TWO,
        "Name:Test Brush Beast\nManaCost:1\nTypes:Artifact Creature Cat Beast\nPT:1/1\nOracle:",
        "Name:Test Gray Cub\nManaCost:1\nTypes:Creature Shapeshifter\nPT:1/1\nK:Changeling\nOracle:Changeling",
        "Name:Test Tiny Charm\nManaCost:1\nTypes:Artifact\nOracle:",
        "Name:Test Empty Lamp\nManaCost:0\nTypes:Artifact\nOracle:",
    ], &[])).clone();
    let id = c.find("Test Shore Guest").unwrap();
    let desc = rules_text(c.get(id)).join(" ");
    assert!(
        desc.contains(rule.description()) && desc.contains("{3}"),
        "{desc}"
    );
    let d = load_deck_file(
        Source {
            path: "test.ron",
            text: PAIR,
        },
        &c,
    )
    .unwrap();
    assert_eq!(d.companion, Some(id));
    (c, d)
}
fn constructed(c: &CardCatalog, d: &Deck, n: usize) -> Deck {
    Deck {
        name: "Test".into(),
        commander: None,
        partner: None,
        companion: d.companion,
        cards: vec![c.find("Forest").unwrap(); n],
    }
}

#[test]
fn cr_903_11a_both_commanders_set_identity_and_the_outside_slot_is_extra() {
    let (c, d) = data(PermanentsAtMostTwo);
    assert!(validate_commander_deck(&c, &d).is_empty());
    let mut short = d.clone();
    short.cards.pop();
    assert!(
        validate_commander_deck(&c, &short)
            .join(" ")
            .contains("903.5a")
    );
    let mut green = d.clone();
    green.partner = None;
    green.cards = vec![c.find("Forest").unwrap(); 99];
    assert!(
        validate_commander_deck(&c, &green)
            .join(" ")
            .contains("903.11a")
    );
    green.commander = d.companion;
    assert!(
        validate_commander_deck(&c, &green)
            .join(" ")
            .contains("shares a name")
    );
    green.companion = None;
    green.cards[0] = c.find("Test Tall Staff").unwrap();
    assert!(validate_commander_deck(&c, &green).is_empty());
    let mut inside = d.clone();
    inside.cards[0] = c.find("Test Shore Guest").unwrap();
    assert!(
        validate_commander_deck(&c, &inside)
            .join(" ")
            .contains("shares a name")
    );
    inside.companion = None;
    assert!(validate_commander_deck(&c, &inside).is_empty());
}

#[test]
fn cr_702_139b_starting_deck_includes_its_commanders() {
    let (mut c, mut d) = data(PermanentsAtMostTwo);
    d.cards[0] = c.find("Test Sun Ray").unwrap();
    assert!(validate_commander_deck(&c, &d).is_empty());
    d.cards[0] = c.find("Test Tall Staff").unwrap();
    assert!(
        validate_commander_deck(&c, &d)
            .join(" ")
            .contains("Test Tall Staff")
    );
    d.cards[0] = c.find("Forest").unwrap();
    c.defs[d.partner.unwrap().0 as usize].mana_cost = Some(ManaCost::parse("{2}{U}").unwrap());
    assert!(
        validate_commander_deck(&c, &d)
            .join(" ")
            .contains("Test Mist Rider")
    );
    d.companion = d.commander;
    assert!(
        validate_commander_deck(&c, &d)
            .join(" ")
            .contains("requires one companion")
    );
}

#[test]
fn cr_100_4a_constructed_combined_copy_limit_and_extra_twenty() {
    let (c, d) = data(TwentyExtraCards);
    assert!(!validate_commander_deck(&c, &d).is_empty());
    let mut list = constructed(&c, &d, 79);
    assert!(!validate_constructed_deck(&c, &list).is_empty());
    list.cards.push(c.find("Forest").unwrap());
    assert!(validate_constructed_deck(&c, &list).is_empty());
    list.cards[..3].fill(d.companion.unwrap());
    assert!(validate_constructed_deck(&c, &list).is_empty());
    list.cards[3] = d.companion.unwrap();
    assert!(
        validate_constructed_deck(&c, &list)
            .join(" ")
            .contains("100.4a")
    );
    list.companion = None;
    assert!(validate_constructed_deck(&c, &list).is_empty());
    list.cards.truncate(59);
    assert!(!validate_constructed_deck(&c, &list).is_empty());
}

#[test]
fn cr_709_4b_symbols_in_both_halves_and_each_x() {
    let (mut c, mut d) = data(UniqueManaSymbols);
    assert!(validate_commander_deck(&c, &d).is_empty());
    d.cards[0] = c.find("Test Rest // Test Respite").unwrap();
    assert!(!validate_commander_deck(&c, &d).is_empty());
    d.cards[0] = c.find("Test Sun Ray").unwrap();
    c.defs[d.cards[0].0 as usize].mana_cost = Some(ManaCost::parse("{X}{X}").unwrap());
    assert!(!validate_commander_deck(&c, &d).is_empty());
    c.defs[d.cards[0].0 as usize].mana_cost = Some(ManaCost::parse("{X}{G}").unwrap());
    assert!(validate_commander_deck(&c, &d).is_empty());
}

#[test]
fn cr_305_6_basic_lands_qualify_for_activated_but_plain_creatures_do_not() {
    let (c, d) = data(ActivatedPermanents);
    let mut list = constructed(&c, &d, 60);
    list.cards[0] = c.find("Test Tall Staff").unwrap();
    list.cards[1] = c.find("Test Sun Ray").unwrap();
    assert!(validate_constructed_deck(&c, &list).is_empty());
    list.cards[2] = d.commander.unwrap();
    assert!(!validate_constructed_deck(&c, &list).is_empty());
}

#[test]
fn cr_202_3_even_mana_value_includes_lands_but_checks_spells() {
    let (c, mut d) = data(EvenManaValues);
    assert!(validate_commander_deck(&c, &d).is_empty());
    d.cards[0] = c.find("Test Sun Ray").unwrap();
    assert!(
        validate_commander_deck(&c, &d)
            .join(" ")
            .contains("Test Sun Ray")
    );
}

#[test]
fn cr_702_139b_creatures_can_qualify_with_multiple_types_or_changeling() {
    let (c, d) = data(ListedCreatureTypes);
    let mut list = constructed(&c, &d, 60);
    list.cards[0] = c.find("Test Brush Beast").unwrap();
    list.cards[1] = c.find("Test Gray Cub").unwrap();
    list.cards[2] = c.find("Test Empty Lamp").unwrap();
    assert!(validate_constructed_deck(&c, &list).is_empty());
    list.cards[3] = d.commander.unwrap();
    assert!(!validate_constructed_deck(&c, &list).is_empty());
    assert!(!validate_commander_deck(&c, &d).is_empty());
}

#[test]
fn cr_202_3_nonland_mana_values_include_split_halves_and_zero() {
    for rule in [NonlandsAtLeastThree, OddNonlands] {
        let (c, d) = data(rule);
        let mut list = constructed(&c, &d, 60);
        list.cards[0] = c.find("Test Tall Staff").unwrap();
        assert!(validate_constructed_deck(&c, &list).is_empty());
        for (name, valid) in [
            ("Test Empty Lamp", false),
            ("Test Tiny Charm", rule == OddNonlands),
            ("Test Rest // Test Respite", rule == NonlandsAtLeastThree),
        ] {
            list.cards[1] = c.find(name).unwrap();
            assert_eq!(
                validate_constructed_deck(&c, &list).is_empty(),
                valid,
                "{rule:?} {name}"
            );
        }
    }
}

#[test]
fn nonlands_require_one_common_type_or_distinct_names() {
    for rule in [SharedNonlandType, DistinctNonlandNames] {
        let (c, d) = data(rule);
        let mut list = constructed(&c, &d, 60);
        list.cards[0] = c.find("Test Brush Beast").unwrap();
        list.cards[1] = c.find("Test Tall Staff").unwrap();
        assert!(validate_constructed_deck(&c, &list).is_empty());
        list.cards[2] = d.commander.unwrap();
        assert_eq!(
            validate_constructed_deck(&c, &list).is_empty(),
            rule == DistinctNonlandNames
        );
        list.cards[2] = list.cards[1];
        assert_eq!(
            validate_constructed_deck(&c, &list).is_empty(),
            rule == SharedNonlandType
        );
    }
}

#[test]
fn a_shared_other_restriction_applies_to_every_type_exactly_once() {
    use engine_core::{GameConfig, PlayerId, layers::chars, testing::Scenario, zones::Zone};
    let bear = "Name:Test Roaming Cub\nManaCost:1\nTypes:Creature Cat Bird\nPT:1/1\nOracle:";
    let line = "Each other creature you control that's a Cat, Bird, or Beast gets +1/+1 and has vigilance.";
    let leader = format!(
        "Name:Test Roaming Wing\nManaCost:2\nTypes:Creature Bird\nPT:2/2\nS:Mode$ Continuous | Affected$ Creature.Cat+Other+YouCtrl,Creature.Bird+YouCtrl,Creature.Beast+Other+YouCtrl | AddPower$ 1 | AddToughness$ 1 | AddKeyword$ Vigilance | Description$ {line}\nOracle:{line}"
    );
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&leader, bear], &[]),
        2222,
    );
    let source = sc.card(PlayerId(0), Zone::Battlefield, "Test Roaming Wing");
    let mine = sc.card(PlayerId(0), Zone::Battlefield, "Test Roaming Cub");
    let theirs = sc.card(PlayerId(1), Zone::Battlefield, "Test Roaming Cub");
    let st = sc.build();
    assert_eq!(chars(&st, source).power, Some(2));
    assert_eq!(chars(&st, mine).power, Some(2));
    assert!(chars(&st, mine).has(card_model::Keyword::Vigilance));
    assert_eq!(chars(&st, theirs).power, Some(1));
}
