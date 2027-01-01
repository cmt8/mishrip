//! D-1461. CR 106.4, 106.6, 601.2, 605.5, 606.2.
use card_model::{
    ManaType::{Green, Red},
    describe::rules_text,
};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WALKER: &str = r#"Name:Test Ember Walker
ManaCost:2
Types:Legendary Planeswalker
Loyalty:3
A:AB$ Mana | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | Produced$ Combo Any | Amount$ 2 | RestrictValid$ Spell.Dragon | SpellDescription$ Text.
Oracle:Text."#;
const SPELL: &str = r#"Name:Test Red Spring
ManaCost:0
Types:Sorcery
A:SP$ Mana | Produced$ R | Amount$ 3 | RestrictValid$ Spell.Artifact,Spell.Creature | SpellDescription$ Text.
Oracle:Text."#;
const WELL: &str = r#"Name:Test Ember Well
ManaCost:0
Types:Artifact
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Supply | TriggerDescription$ Text.
SVar:Supply:DB$ Mana | Produced$ Any | Amount$ 2 | RestrictValid$ Activated
Oracle:Text."#;
const GLASS: &str = "Name:Test Glass\nManaCost:2\nTypes:Artifact\nA:AB$ GainLife | Cost$ 1 | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const CUB: &str = "Name:Test Cub\nManaCost:1 R\nTypes:Creature Bear\nPT:1/1\nOracle:";
const DRAGON: &str = "Name:Test Whelp\nManaCost:R G\nTypes:Creature Dragon\nPT:2/2\nOracle:";
const RUNE: &str = "Name:Test Rune\nManaCost:R G\nTypes:Kindred Enchantment Dragon\nOracle:";
const DRAW: &str = "Name:Test Ember Light\nManaCost:R\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Ember Wind\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";

fn scene(well: &str, spring: &str) -> Script {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[WALKER, spring, well, GLASS, CUB, DRAGON, RUNE, DRAW, BREAK],
            &[],
        ),
        1461,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    let walker = sc.card(A, Battlefield, "Test Ember Walker");
    sc.counters(walker, card_model::CounterKind::LOYALTY, 3);
    sc.card(A, Battlefield, "Test Glass");
    sc.cards(
        A,
        Hand,
        &[
            "Test Red Spring",
            "Test Ember Well",
            "Test Whelp",
            "Test Rune",
            "Test Glass",
            "Test Cub",
            "Test Ember Light",
            "Test Ember Wind",
        ],
    );
    Script::new(sc.build())
}

fn glass(s: &Script) -> bool {
    s.has(
        |s, o| matches!(o,OptionDesc::ActivateAbility{source,..} if s.name(*source)=="Test Glass"),
    )
}

fn allocate(s: &mut Script) {
    assert_eq!(s.kind(), ChoiceKind::ManaCombination);
    let shares = s
        .options()
        .iter()
        .map(|o| match o {
            OptionDesc::Mana { mana: Red | Green } => 1,
            _ => 0,
        })
        .collect();
    s.respond(Response::Allocate(shares));
}

#[test]
fn loyalty_is_respondable_and_restricted_to_the_spelled_subtype() {
    let mut s = scene(WELL, SPELL);
    let id = s.find(A, Battlefield, "Test Ember Walker").unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(text.contains("cast Dragon spells"), "{text}");
    s.activate("Test Ember Walker");
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.st.player(A).restricted_mana.is_empty());
    s.cast("Test Ember Wind")
        .target("Test Ember Walker")
        .pass_all()
        .pass_all();
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        allocate(g);
        assert!(g.can_cast("Test Whelp") && g.can_cast("Test Rune"));
        assert!(
            !g.can_cast("Test Glass")
                && !g.can_cast("Test Cub")
                && !g.can_cast("Test Ember Light")
                && !glass(g)
        );
        g.cast("Test Rune").pay().pass_all();
        assert!(g.find(A, Battlefield, "Test Rune").is_some());
        assert!(g.st.player(A).restricted_mana.is_empty());
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}
#[test]
fn spell_allows_either_type_then_ordinary_phase_expiry() {
    let mut s = scene(WELL, SPELL);
    s.cast("Test Red Spring").pass_all();
    assert!(s.can_cast("Test Glass") && s.can_cast("Test Cub"));
    assert!(!s.can_cast("Test Ember Light") && !glass(&s));
    let v = player_view(&s.st, B);
    assert_eq!(v.players[0].restricted_mana[Red.index()], 3);
    assert!(!v.players[0].carried_mana[0].persistent);
    s.cast("Test Cub").pay().pass_all();
    assert_eq!(s.st.player(A).restricted_mana[0].amount, 1);
    s.pass_all();
    assert!(s.st.player(A).restricted_mana.is_empty());
}
#[test]
fn activated_only_is_not_spell_mana() {
    let mut s = scene(WELL, SPELL);
    s.cast("Test Ember Well").pass_all().pass_all();
    s.pick("red", |_, o| *o == OptionDesc::Mana { mana: Red });
    assert!(glass(&s));
    assert!(
        !s.can_cast("Test Ember Light") && !s.can_cast("Test Glass") && !s.can_cast("Test Cub")
    );
    s.activate("Test Glass").pay().pass_all();
    assert_eq!(s.st.player(A).life, 21);
    assert_eq!(s.st.player(A).restricted_mana[0].amount, 1);
}
#[test]
fn different_colors_from_one_instruction_share_the_same_restriction() {
    let well = WELL.replace(
        "Any | Amount$ 2 | RestrictValid$ Activated",
        "R G | RestrictValid$ Spell.Instant,Spell.Sorcery",
    );
    let mut s = scene(&well, SPELL);
    s.cast("Test Ember Well").pass_all().pass_all();
    assert_eq!(s.st.player(A).restricted_mana.len(), 2);
    assert!(s.can_cast("Test Ember Light"));
    assert!(!s.can_cast("Test Whelp") && !s.can_cast("Test Rune") && !glass(&s));
    s.cast("Test Ember Light").pay().pass_all();
    assert_eq!(s.st.player(A).life, 23);
}
#[test]
fn damage_then_restricted_mana_checks_the_spell_condition_independently() {
    let spring=SPELL.replace("SP$ Mana | Produced$ R | Amount$ 3 | RestrictValid$ Spell.Artifact,Spell.Creature", "SP$ DamageAll | NumDmg$ 1 | ValidCards$ Creature.nonDragon | SubAbility$ More | SpellDescription$ Text.\nSVar:More:DB$ Mana | Produced$ Combo Any | Amount$ 2 | RestrictValid$ Spell.Dragon");
    let mut s = scene(WELL, &spring);
    s.cast("Test Red Spring").pass_all();
    allocate(&mut s);
    assert!(s.can_cast("Test Whelp") && !s.can_cast("Test Cub"));
}
#[test]
fn do_not_drop_mixed_or_unrepresentable_restrictions() {
    for scope in [
        "Spell.Creature,Activated",
        "Spell.Creature+Blue",
        "Spell.Creature | CombatMana$ True",
        "Spell.Creature | PersistentMana$ True",
        "Spell.Creature | Defined$ Opponent",
        "Spell.Creature | SubAbility$ Other\nSVar:Other:DB$ Mana | Produced$ G",
    ] {
        let bad = SPELL.replace("Spell.Artifact,Spell.Creature", scope);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn ordinary_restriction_survives_setting_the_amount_from_a_paid_sacrifice() {
    let spell = "Name:Test Reclaimer\nManaCost:0\nTypes:Sorcery\nA:SP$ Mana | Cost$ 0 Sac<1/Creature> | Produced$ Any | Amount$ X | RestrictValid$ Spell.Creature | SpellDescription$ Text.\nSVar:X:Sacrificed$CardManaCost/Plus.1\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[spell, CUB, GLASS, DRAW], &[]),
        1461,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Battlefield, "Test Cub");
    sc.cards(
        A,
        Hand,
        &[
            "Test Reclaimer",
            "Test Cub",
            "Test Glass",
            "Test Ember Light",
        ],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Reclaimer")
        .respond(Response::Pick(vec![0]))
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Cub").is_some());
    s.pick("red", |_, o| *o == OptionDesc::Mana { mana: Red });
    assert_eq!(s.st.player(A).restricted_mana[0].amount, 3);
    assert!(s.can_cast("Test Cub") && !s.can_cast("Test Glass") && !s.can_cast("Test Ember Light"));
    s.cast("Test Cub").pay().pass_all();
    assert_eq!(s.st.player(A).restricted_mana[0].amount, 1);
}

#[test]
fn a_loyalty_ability_gains_life_then_adds_noncreature_only_mana() {
    let guide = "Name:Test Glass Guide
ManaCost:2
Types:Legendary Planeswalker
Loyalty:3
A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 2 | Defined$ You | SubAbility$ Add | SpellDescription$ Text.
SVar:Add:DB$ Mana | Produced$ Combo U R W | Amount$ 1 | RestrictValid$ Spell.nonCreature
Oracle:Text.";
    let cheap = CUB.replace("ManaCost:1 R", "ManaCost:R");
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[guide, GLASS, &cheap, DRAW], &[]),
        2352,
    );
    sc.turn(A, Step::PrecombatMain);
    for player in [A, B] {
        sc.library(player, "Island", 5);
    }
    let walker = sc.card(A, Battlefield, "Test Glass Guide");
    sc.counters(walker, card_model::CounterKind::LOYALTY, 3);
    sc.card(A, Battlefield, "Test Glass");
    sc.cards(A, Hand, &["Test Cub", "Test Ember Light"]);
    let mut s = Script::new(sc.build());
    s.activate("Test Glass Guide");
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.player(A).life, 20);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 22);
    assert_eq!(s.options().len(), 3);
    if s.kind() == ChoiceKind::ManaCombination {
        let shares = s
            .options()
            .iter()
            .map(|o| u32::from(*o == OptionDesc::Mana { mana: Red }))
            .collect();
        s.respond(Response::Allocate(shares));
    } else {
        s.pick("red", |_, o| *o == OptionDesc::Mana { mana: Red });
    }
    assert!(!glass(&s));
    assert!(!s.can_cast("Test Cub"));
    s.cast("Test Ember Light").pay().pass_all();
    assert_eq!(s.st.player(A).life, 25);
}
