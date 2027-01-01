//! D-1558. See docs/rules-notes/d1558-behold-exile.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Grove Guardian";
const ELF: &str = "Test Grove Seed";
const LIGHT: &str = "Test Grove Light";
const KILL: &str = "Test Grove Fall";
const SPELL: &str = "Name:Test Grove Guardian\nManaCost:G\nTypes:Creature Elf\nPT:3/3\n\
    S:Mode$ RaiseCost | ValidCard$ Card.Self | Activator$ You | Type$ Spell | Cost$ BeholdExile<1/Elf> | EffectZone$ All | Description$ Text.\n\
    T:Mode$ SpellCast | ValidCard$ Artifact | ValidActivatingPlayer$ You | Execute$ Extra | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
    SVar:Extra:DB$ GainLife | LifeAmount$ 1\n\
    T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Any | ValidCard$ Card.Self | Execute$ Back | TriggerDescription$ Text.\n\
    SVar:Back:DB$ ChangeZone | Defined$ ExiledWith | Origin$ Exile | Destination$ Hand\nOracle:Text.";
const SEED: &str =
    "Name:Test Grove Seed\nManaCost:1\nTypes:Creature Elf\nPT:1/1\nK:Shroud\nOracle:Text.";
const WISP: &str = "Name:Test Grove Light\nManaCost:G\nTypes:Creature Elf\nPT:1/1\nA:AB$ Mana | Cost$ ExileFromHand<1/CARDNAME> | Produced$ G | ActivationZone$ Hand | SpellDescription$ Text.\nOracle:Text.";
const FALL: &str = "Name:Test Grove Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent\nOracle:Text.";
const STOP: &str = "Name:Test Grove Denial\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const FRUIT: &str = "Name:Test Grove Fruit\nManaCost:G\nTypes:Creature Elf\nPT:1/1\nA:AB$ Mana | Cost$ Sac<1/CARDNAME> | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const MIST: &str = "Name:Test Grove Mist\nManaCost:2\nTypes:Creature Shapeshifter\nPT:1/1\nK:Changeling\nOracle:Text.";

const CHARM: &str =
    "Name:Test Grove Charm\nManaCost:G\nTypes:Kindred Enchantment Elf\nOracle:Text.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SPELL, SEED, WISP, FALL, STOP, FRUIT, MIST, CHARM], &[]),
        1558,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    sc
}

#[test]
fn private_hand_selection_replays_and_only_the_selected_card_is_revealed() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Forest");
    let chosen = sc.card(A, Hand, ELF);
    let other = sc.card(A, Hand, "Test Grove Mist");
    let field = sc.card(A, Battlefield, ELF);
    sc.card(A, Hand, KILL);
    sc.card(B, Hand, ELF);
    sc.card(B, Battlefield, ELF);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay();
    assert_eq!(s.kind(), ChoiceKind::ExileHandOrPermanent);
    assert!(player_view(&s.st, B).decision.is_none());
    assert_eq!(s.options().len(), 3);
    for card in [chosen, other, field] {
        assert!(s.options().contains(&OptionDesc::Card { card }));
    }
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("hand", |_, o| *o == OptionDesc::Card { card: chosen });
        assert_eq!(
            g.count(|e| matches!(e,Event::Revealed{player:A,cards} if cards==&[chosen])),
            1
        );
        assert!(g.find(A, Exile, ELF).is_some());
        g.pass_all();
        let id = g.find(A, Battlefield, NAME).unwrap();
        let rules = rules_text(g.st.card_def(id)).join(" ");
        assert!(rules.contains("behold an Elf and exile it"), "{rules}");
        g.cast(KILL).target_object(id).pay().pass_all();
        assert!(g.find(A, Exile, ELF).is_some());
        g.pass_all();
        assert!(g.find(A, Hand, ELF).is_some());
        assert_eq!(g.st.object(other).zone, Hand);
        assert_eq!(g.st.object(field).zone, Battlefield);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn spell_and_opponents_cards_cannot_pay_and_mana_sources_are_reserved() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Forest");
    sc.card(B, Battlefield, ELF);
    sc.card(B, Hand, ELF);
    assert!(!Script::new(sc.build()).can_cast(NAME));
    for (zone, name) in [(Hand, LIGHT), (Battlefield, "Test Grove Fruit")] {
        let mut sc = setup();
        sc.card(A, zone, name);
        assert!(!Script::new(sc.build()).can_cast(NAME));
        let mut sc = setup();
        sc.card(A, zone, name);
        let card = sc.card(A, Hand, ELF);
        let mut s = Script::new(sc.build());
        s.cast(NAME).pay();
        assert_eq!(s.options(), &[OptionDesc::Card { card }]);
        s.respond(Response::Pick(vec![0])).pass_all();
        assert!(s.find(A, Battlefield, NAME).is_some());
    }
}

#[test]
fn stolen_permanent_is_not_targeted_and_returns_to_its_owner() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Forest");
    let id = sc.card(B, Battlefield, ELF);
    sc.st.objects.get_mut(&id).unwrap().controller = A;
    sc.card(A, Hand, KILL);
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .pay()
        .pick("stolen", |_, o| *o == OptionDesc::Card { card: id })
        .pass_all();
    assert!(s.find(B, Exile, ELF).is_some());
    assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    saved.cast(KILL).target(NAME).pay().pass_all().pass_all();
    assert!(saved.find(B, Hand, ELF).is_some());
    assert!(saved.find(A, Hand, ELF).is_none());
}

#[test]
fn countering_the_spell_does_not_undo_the_cost_or_link_it_to_another_permanent() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Forest");
    let other = sc.card(A, Battlefield, NAME);
    let id = sc.card(A, Hand, ELF);
    sc.cards(A, Hand, &["Test Grove Denial", KILL]);
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .pay()
        .pick("hand", |_, o| *o == OptionDesc::Card { card: id });
    s.cast("Test Grove Denial").target(NAME).pay().pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    s.cast(KILL)
        .target_object(other)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.find(A, Exile, ELF).is_some());
}

#[test]
fn only_the_reviewed_link_is_admitted() {
    for bad in [
        SPELL.replace("1/Elf", "2/Elf"),
        SPELL.replace("1/Elf", "1/Artifact"),
        SPELL.replace("Activator$ You", "Activator$ Opponent"),
        SPELL.replace("Destination$ Hand", "Destination$ Graveyard"),
        SPELL.replace("Origin$ Battlefield", "Origin$ Any"),
        SPELL.replace("BeholdExile", "Behold"),
        SPELL.replace("Destination$ Hand", "Destination$ Hand | Optional$ True"),
        SPELL
            .lines()
            .filter(|l| !l.starts_with("S:"))
            .collect::<Vec<_>>()
            .join("\n"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn kindred_permanents_and_tokens_qualify_but_tokens_cannot_return() {
    for token in [false, true] {
        let mut sc = setup();
        sc.card(A, Battlefield, "Forest");
        let name = if token { ELF } else { "Test Grove Charm" };
        let id = sc.card(A, Battlefield, name);
        sc.st.objects.get_mut(&id).unwrap().is_token = token;
        sc.card(A, Hand, KILL);
        let mut s = Script::new(sc.build());
        s.cast(NAME)
            .pay()
            .pick("permanent", |_, o| *o == OptionDesc::Card { card: id })
            .pass_all();
        assert_eq!(s.find(A, Exile, name).is_some(), !token);
        s.cast(KILL).target(NAME).pay().pass_all().pass_all();
        assert_eq!(s.find(A, Hand, name).is_some(), !token);
    }
}
