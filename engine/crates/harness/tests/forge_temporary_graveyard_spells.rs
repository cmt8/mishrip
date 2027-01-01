//! D-2443. CR 606.3, 608.2h, 611.2c and 601.3.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Dusk Keeper";
const WALKER:&str="Name:Test Dusk Keeper
ManaCost:2 W
Types:Planeswalker Ajani
Loyalty:4
A:AB$ Mill | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | Defined$ You | NumCards$ 2 | RememberMilled$ True | SubAbility$ Loss | SpellDescription$ Text.
SVar:Loss:DB$ LoseLife | LifeAmount$ 1 | Defined$ Player.Opponent | ConditionDefined$ Remembered | ConditionPresent$ Bird | ConditionCompare$ GE1 | SubAbility$ Life
SVar:Life:DB$ GainLife | LifeAmount$ 1 | Defined$ You | ConditionDefined$ Remembered | ConditionPresent$ Bird | ConditionCompare$ GE1 | SubAbility$ End
SVar:End:DB$ Cleanup | ClearRemembered$ True
A:AB$ Pump | Cost$ SubCounter<1/LOYALTY> | Planeswalker$ True | ValidTgts$ Creature | IsCurse$ True | NumAtt$ -X | NumDef$ -X | SpellDescription$ Text.
SVar:X:Count$Valid Bird.YouCtrl
A:AB$ Effect | Planeswalker$ True | Cost$ SubCounter<4/LOYALTY> | Stackable$ False | Ultimate$ True | StaticAbilities$ Flock | SpellDescription$ Text.
SVar:Flock:Mode$ Continuous | AffectedZone$ Graveyard | Affected$ Bird.YouCtrl | MayPlay$ True
Oracle:Count Birds you control. You may cast Bird spells from your graveyard this turn.";
const GULL: &str = "Test Gray Gull";
const CRY: &str = "Test Dusk Call";
const STONE: &str = "Test Shore Stone";
const BIRD: &str = "Name:Test Gray Gull\nManaCost:W\nTypes:Creature Bird\nPT:2/2\nOracle:";
const CALL: &str = "Name:Test Dusk Call\nManaCost:0\nTypes:Kindred Instant Bird\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const LAND: &str =
    "Name:Test Bird Rock\nManaCost:no cost\nTypes:Land Creature Bird\nPT:1/1\nOracle:";
const SHAPE: &str = "Name:Test Shore Stone\nManaCost:0\nTypes:Creature Shapeshifter\nPT:1/2\nK:Changeling\nOracle:Changeling";
const FISH: &str = "Name:Test Deep Fish\nManaCost:0\nTypes:Creature Fish\nPT:5/5\nOracle:";
const KILL: &str = "Name:Test Dusk Trap\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn setup() -> (Scenario, ObjectId) {
    assert_eq!(forge_test_blockers(WALKER), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WALKER, BIRD, CALL, LAND, SHAPE, FISH, KILL], &[]),
        2443,
    );
    sc.turn(A, Step::PostcombatMain);
    for player in [A, B, C] {
        sc.library(player, "Forest", 10);
    }
    let id = sc.card(A, Battlefield, NAME);
    sc.counters(id, CounterKind::LOYALTY, 4);
    (sc, id)
}
fn activate(s: &mut Script, id: ObjectId, n: u16) {
    s.pick("loyalty",|_,o|matches!(o,OptionDesc::ActivateAbility{source,ability,..} if *source==id && ability.index==n+1));
}
fn casts(s: &Script) -> Vec<ObjectId> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::CastSpell { card } if s.st.object(*card).zone == Graveyard => Some(*card),
            _ => None,
        })
        .collect()
}
fn cast(s: &mut Script, id: ObjectId) {
    s.pick(
        "cast",
        |_, o| matches!(o,OptionDesc::CastSpell{card} if *card==id),
    )
    .pay();
}

#[test]
fn source_departure_and_a_later_arrival_do_not_end_or_exhaust_the_permission() {
    let (mut sc, walker) = setup();
    let existing = sc.card(A, Graveyard, GULL);
    let victim = sc.card(A, Battlefield, STONE);
    sc.card(A, Battlefield, "Plains");
    sc.card(A, Hand, "Test Dusk Trap");
    sc.cards(A, Graveyard, &["Test Bird Rock", "Test Deep Fish"]);
    sc.card(B, Graveyard, GULL);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(walker)).join(" ");
    assert!(
        text.contains("cast Bird spells from your graveyard"),
        "{text}"
    );
    assert!(casts(&s).is_empty());
    activate(&mut s, walker, 2);
    assert!(!s.st.still_there(walker));
    s.pass_all();
    assert_eq!(casts(&s), [existing]);
    assert!(!s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
    cast(&mut s, existing);
    s.pass_all();
    assert!(
        s.st.object(s.find(A, Battlefield, "Plains").unwrap())
            .tapped
    );
    s.cast("Test Dusk Trap").target_object(victim).pass_all();
    let arrived = s.find(A, Graveyard, STONE).unwrap();
    assert_eq!(casts(&s), [arrived]);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        cast(g, arrived);
        g.pass_all();
        assert!(g.find(A, Battlefield, STONE).is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn casting_from_the_graveyard_respects_timing_mana_owner_and_end_of_turn() {
    let (mut sc, walker) = setup();
    let instant = sc.card(A, Graveyard, CRY);
    let shape = sc.card(A, Graveyard, STONE);
    sc.card(A, Graveyard, GULL);
    sc.card(B, Graveyard, CRY);
    let mut s = Script::new(sc.build());
    activate(&mut s, walker, 2);
    s.pass_all();
    assert_eq!(casts(&s), [instant, shape]);
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::End);
    assert_eq!(casts(&s), [instant]);
    for _ in 0..24 {
        if s.st.turn.active == B && s.who() == A {
            break;
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        s.pass();
    }
    assert_eq!((s.st.turn.active, s.who()), (B, A));
    assert!(casts(&s).is_empty());
}

#[test]
fn the_mill_reward_applies_once_and_checks_all_eligible_card_types() {
    for hits in [0, 1, 2] {
        let (mut sc, walker) = setup();
        if hits > 0 {
            sc.card(A, Library, CRY);
        }
        if hits > 1 {
            sc.card(A, Library, GULL);
        }
        let mut s = Script::new(sc.build());
        activate(&mut s, walker, 0);
        s.pass_all().keep_graveyard_order();
        let amount = i32::from(hits > 0);
        assert_eq!(s.st.player(A).life, 40 + amount);
        assert_eq!(s.st.player(B).life, 40 - amount);
        assert_eq!(s.st.player(C).life, 40 - amount);
        assert_eq!(s.st.object(walker).counters_of(CounterKind::LOYALTY), 5);
    }
}

#[test]
fn count_permanents_only_at_resolution() {
    let (mut sc, walker) = setup();
    let a = sc.card(A, Battlefield, GULL);
    let b = sc.card(A, Battlefield, STONE);
    let target = sc.card(B, Battlefield, "Test Deep Fish");
    sc.cards(A, Hand, &["Test Dusk Trap"; 2]);
    let mut s = Script::new(sc.build());
    activate(&mut s, walker, 1);
    s.target_object(target)
        .cast("Test Dusk Trap")
        .target_object(a)
        .pass_all()
        .pass_all();
    assert_eq!(chars(&s.st, target).power, Some(4));
    s.cast("Test Dusk Trap").target_object(b).pass_all();
    assert_eq!(chars(&s.st, target).power, Some(4));
}

#[test]
fn the_ai_hint_does_not_hide_an_unsupported_permission() {
    for bad in [
        WALKER.replace("Stackable$ False", "Stackable$ Unknown"),
        WALKER.replace("Stackable$ False", "Stackable$ False | Unknown$ True"),
        WALKER.replace("MayPlay$ True", "MayPlay$ False"),
        WALKER.replace("Bird.YouCtrl | MayPlay", "Bird.OppCtrl | MayPlay"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
