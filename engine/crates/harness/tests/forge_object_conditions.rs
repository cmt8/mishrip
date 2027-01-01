//! D-119 part 2: a condition about one object — "if it's an artifact creature", "if that
//! land was nonbasic", "if it was an Elemental" (Forge `ConditionDefined$` naming the target,
//! this object or the triggering object, with `ConditionPresent$`). Invented cards in Forge's
//! script format, compiled the way real ones are, then played. Rules text:
//! docs/rules-notes/d119-object-conditions.md.

use engine_core::decision::{ChoiceKind, OptionDesc};
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{GameConfig, ObjectId, PlayerId, Primitive, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn card(name: &str, cost: &str, types: &str, body: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:{types}\n{body}\nOracle:Text.")
}

fn creature(name: &str, types: &str) -> String {
    card(name, "1", types, "PT:2/2")
}

fn scenario(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(cards, &[]), 11);
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(P0, Zone::Battlefield, &["Forest"; 6]);
    sc
}

fn settle(s: &mut Script) {
    for _ in 0..20 {
        s.pass_all();
        while matches!(s.decision().prim, Primitive::Order) {
            let n = s.options().len();
            s.respond(Response::Order((0..n).collect()));
        }
        if s.st.stack.is_empty() {
            return;
        }
    }
    panic!("the stack did not empty: {:?}", s.decision());
}

fn hand(s: &Script, p: PlayerId) -> usize {
    s.st.zones.hands[p.index()].len()
}

fn life(s: &Script, p: PlayerId) -> i32 {
    s.st.players[p.0 as usize].life
}

fn text(cards: &[&str], name: &str) -> Vec<String> {
    let cat = forge_test_catalog(cards, &[]);
    card_model::describe::rules_text(cat.get(cat.find(name).unwrap()))
}

// "Destroy target creature if it's blue." The condition is on the instruction with the
// target (CR 608.2c): a blue one is destroyed, a green one is not.
fn hydro() -> String {
    card(
        "Test Tide Blast",
        "G",
        "Instant",
        "A:SP$ Destroy | ValidTgts$ Creature | ConditionDefined$ Targeted | ConditionPresent$ Card.Blue | ConditionCompare$ GE1 | SpellDescription$ Text.",
    )
}

#[test]
fn destroy_target_creature_if_it_is_blue() {
    let blue = card("Test Blue Drake", "U", "Creature Drake", "PT:2/2");
    let green = creature("Test Green Bear", "Creature Bear");
    let blast = hydro();
    let mut sc = scenario(&[&blast, &blue, &green]);
    sc.cards(P0, Zone::Hand, &["Test Tide Blast"; 2]);
    let drake = sc.card(P1, Zone::Battlefield, "Test Blue Drake");
    let bear = sc.card(P1, Zone::Battlefield, "Test Green Bear");
    let mut s = Script::new(sc.build());
    s.cast("Test Tide Blast").target_object(bear).pay();
    settle(&mut s);
    assert!(s.st.still_there(bear), "not blue: nothing happens");
    s.cast("Test Tide Blast").target_object(drake).pay();
    settle(&mut s);
    assert!(!s.st.still_there(drake), "blue: destroyed");
    assert_eq!(
        text(&[&blast], "Test Tide Blast"),
        ["If it's blue, destroy target creature."]
    );
}

// "Target creature gets +1/+1 until end of turn. If it's an artifact creature, it gains
// indestructible until end of turn." (Forge `Creature.Artifact`, both types.)
#[test]
fn if_it_is_an_artifact_creature_it_gains_more() {
    let skill = card(
        "Test Smith Skill",
        "G",
        "Instant",
        "A:SP$ Pump | ValidTgts$ Creature | NumAtt$ +1 | NumDef$ +1 | SubAbility$ DBPump | SpellDescription$ Text.\n\
         SVar:DBPump:DB$ Pump | Defined$ Targeted | KW$ Indestructible | ConditionDefined$ Targeted | ConditionPresent$ Creature.Artifact",
    );
    let golem = card("Test Iron Golem", "2", "Artifact Creature Golem", "PT:2/2");
    let bear = creature("Test Green Bear", "Creature Bear");
    let mut sc = scenario(&[&skill, &golem, &bear]);
    sc.cards(P0, Zone::Hand, &["Test Smith Skill"; 2]);
    let g = sc.card(P0, Zone::Battlefield, "Test Iron Golem");
    let b = sc.card(P0, Zone::Battlefield, "Test Green Bear");
    let mut s = Script::new(sc.build());
    s.cast("Test Smith Skill").target_object(g).pay();
    settle(&mut s);
    s.cast("Test Smith Skill").target_object(b).pay();
    settle(&mut s);
    let ind = |id| chars(&s.st, id).has(card_model::Keyword::Indestructible);
    assert!(ind(g), "an artifact creature");
    assert!(!ind(b), "not an artifact");
    assert_eq!(
        chars(&s.st, b).power,
        Some(3),
        "the first instruction either way"
    );
    assert_eq!(
        text(&[&skill], "Test Smith Skill"),
        [
            "Target creature gets +1/+1 until end of turn. Then if it's an artifact creature, that creature has indestructible until end of turn."
        ]
    );
}

// CR 608.2h, 608.2c: "Destroy target land. If that land was nonbasic, this deals 2 damage to
// the land's controller." — judged after the land was destroyed, on the land as it last
// existed on the battlefield (`ConditionCompare$ EQ0`: it isn't a basic land).
#[test]
fn if_that_land_was_nonbasic_judged_as_it_last_was() {
    let rain = card(
        "Test Molten Drizzle",
        "G",
        "Sorcery",
        "A:SP$ Destroy | ValidTgts$ Land | SubAbility$ DBDamage | SpellDescription$ Text.\n\
         SVar:DBDamage:DB$ DealDamage | Defined$ TargetedController | NumDmg$ 2 | ConditionDefined$ Targeted | ConditionPresent$ Land.Basic | ConditionCompare$ EQ0",
    );
    let vault = card("Test Odd Vault", "no cost", "Land", "");
    let mut sc = scenario(&[&rain, &vault]);
    sc.cards(P0, Zone::Hand, &["Test Molten Drizzle"; 2]);
    let odd = sc.card(P1, Zone::Battlefield, "Test Odd Vault");
    let basic = sc.card(P1, Zone::Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    let before = life(&s, P1);
    s.cast("Test Molten Drizzle").target_object(basic).pay();
    settle(&mut s);
    assert!(!s.st.still_there(basic));
    assert_eq!(life(&s, P1), before, "a basic land: no damage");
    s.cast("Test Molten Drizzle").target_object(odd).pay();
    settle(&mut s);
    assert!(!s.st.still_there(odd));
    assert_eq!(
        life(&s, P1),
        before - 2,
        "it was nonbasic as it last existed"
    );
    let t = text(&[&rain], "Test Molten Drizzle");
    assert!(t[0].contains("if it isn't a basic land"), "{t:?}");
}

// CR 603.10a, 608.2h: "Whenever another creature you control dies, you gain 1 life. If that
// creature was an Elemental, put a +1/+1 counter on this creature." — the creature as it last
// existed on the battlefield (Forge `TriggeredCardLKICopy`): a creature that was made an
// Elemental there counts though its card isn't one.
#[test]
fn if_the_creature_that_died_was_an_elemental() {
    let keeper = card(
        "Test Ember Keeper",
        "1 R",
        "Creature Elemental",
        "PT:2/2\nT:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature.Other+YouCtrl | TriggerZones$ Battlefield | Execute$ TrigGain | TriggerDescription$ Text.\n\
         SVar:TrigGain:DB$ GainLife | Defined$ You | LifeAmount$ 1 | SubAbility$ DBPut\n\
         SVar:DBPut:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1 | ConditionDefined$ TriggeredCardLKICopy | ConditionPresent$ Creature.Elemental",
    );
    let spark = creature("Test Spark Elemental", "Creature Elemental");
    let bear = creature("Test Green Bear", "Creature Bear");
    let made = card(
        "Test Kindling",
        "G",
        "Instant",
        "A:SP$ Animate | ValidTgts$ Creature | Types$ Elemental | SpellDescription$ Text.",
    );
    let kill = card(
        "Test Quiet Snuff",
        "G",
        "Instant",
        "A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.",
    );
    let mut sc = scenario(&[&keeper, &spark, &bear, &made, &kill]);
    sc.cards(P0, Zone::Hand, &["Test Quiet Snuff"; 3]);
    sc.cards(P0, Zone::Hand, &["Test Kindling"]);
    let k = sc.card(P0, Zone::Battlefield, "Test Ember Keeper");
    let e = sc.card(P0, Zone::Battlefield, "Test Spark Elemental");
    let b1 = sc.card(P0, Zone::Battlefield, "Test Green Bear");
    let b2 = sc.card(P0, Zone::Battlefield, "Test Green Bear");
    let mut s = Script::new(sc.build());
    let counters = |s: &Script| chars(&s.st, k).power.unwrap() - 2;
    s.cast("Test Quiet Snuff").target_object(b1).pay();
    settle(&mut s);
    assert_eq!(counters(&s), 0, "a Bear");
    s.cast("Test Quiet Snuff").target_object(e).pay();
    settle(&mut s);
    assert_eq!(counters(&s), 1, "an Elemental");
    s.cast("Test Kindling").target_object(b2).pay();
    settle(&mut s);
    s.cast("Test Quiet Snuff").target_object(b2).pay();
    settle(&mut s);
    assert_eq!(counters(&s), 2, "an Elemental as it last existed");
    assert_eq!(life(&s, P0), 40 + 3);
}

// CR 608.2h, 113.7a: "this" judged on the source — "{1}: Put a +1/+1 counter on this
// creature. Then if it has three or more +1/+1 counters on it, draw a card."
#[test]
fn if_this_creature_has_three_counters() {
    let grower = card(
        "Test Slow Grower",
        "G",
        "Creature Plant",
        "PT:0/1\nA:AB$ PutCounter | Cost$ 1 | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1 | SubAbility$ DBDraw | SpellDescription$ Text.\n\
         SVar:DBDraw:DB$ Draw | Defined$ You | NumCards$ 1 | ConditionDefined$ Self | ConditionPresent$ Card.counters_GE3_P1P1",
    );
    let mut sc = scenario(&[&grower]);
    let g = sc.card(P0, Zone::Battlefield, "Test Slow Grower");
    let mut s = Script::new(sc.build());
    let start = hand(&s, P0);
    for expect in [0, 0, 1, 2] {
        s.pick(
            "activate",
            |_, o| matches!(o, OptionDesc::ActivateAbility { source, .. } if *source == g),
        )
        .pay();
        settle(&mut s);
        assert_eq!(hand(&s, P0), start + expect);
    }
    let t = text(&[&grower], "Test Slow Grower");
    assert_eq!(
        t,
        [
            "{1}: Put a +1/+1 counter on this creature. Then if this creature has three or more +1/+1 counters on it, draw a card."
        ]
    );
}

// CR 607.2d (D-076): "of the chosen type" is the source's choice, bound before matching —
// "{1}: Target creature gets +1/+1 until end of turn. If it's the chosen type, draw a card."
#[test]
fn if_it_is_the_chosen_type() {
    let standard = "Name:Test Clan Standard\nManaCost:1\nTypes:Artifact\n\
         K:ETBReplacement:Other:ChooseCT\n\
         SVar:ChooseCT:DB$ ChooseType | Defined$ You | Type$ Creature | SpellDescription$ Text.\n\
         A:AB$ Pump | Cost$ 1 | ValidTgts$ Creature | NumAtt$ +1 | NumDef$ +1 | SubAbility$ DBDraw | SpellDescription$ Text.\n\
         SVar:DBDraw:DB$ Draw | Defined$ You | NumCards$ 1 | ConditionDefined$ Targeted | ConditionPresent$ Creature.ChosenType\n\
         Oracle:As this artifact enters, choose a creature type.\\n{1}: Target creature gets +1/+1 until end of turn. If it's the chosen type, draw a card."
        .to_string();
    let elf = creature("Test Wood Elf", "Creature Elf");
    let goblin = creature("Test Cave Goblin", "Creature Goblin");
    let mut sc = scenario(&[&standard, &elf, &goblin]);
    sc.cards(P0, Zone::Hand, &["Test Clan Standard"]);
    let e = sc.card(P0, Zone::Battlefield, "Test Wood Elf");
    let g = sc.card(P0, Zone::Battlefield, "Test Cave Goblin");
    let mut s = Script::new(sc.build());
    s.cast("Test Clan Standard").pay();
    s.pass_all();
    assert!(
        matches!(s.kind(), ChoiceKind::Choose { .. }),
        "{:?}",
        s.kind()
    );
    s.pick(
        "Elf",
        |_, o| matches!(o, OptionDesc::CreatureType { name } if name.name() == "Elf"),
    );
    settle(&mut s);
    let st = s.find(P0, Zone::Battlefield, "Test Clan Standard").unwrap();
    let activate = |s: &mut Script, target: ObjectId| {
        s.pick(
            "activate",
            |_, o| matches!(o, OptionDesc::ActivateAbility { source, .. } if *source == st),
        )
        .target_object(target)
        .pay();
        settle(s);
    };
    let start = hand(&s, P0);
    activate(&mut s, g);
    assert_eq!(hand(&s, P0), start, "a Goblin");
    activate(&mut s, e);
    assert_eq!(hand(&s, P0), start + 1, "an Elf, the chosen type");
}

// What stays blocked: a number other than "is"/"isn't", "any card", a filter only a live
// object answers, the plain `TriggeredCard` of a dies trigger (the card in the graveyard),
// a chain with two targets, and a target an earlier link moved.
#[test]
fn other_shapes_stay_blocked() {
    let blocked = |body: &str| forge_test_blockers(&card("Test Odd Spell", "R", "Instant", body));
    let has = |b: Vec<String>, what: &str| {
        assert!(b.iter().any(|x| x == what), "{what}: {b:?}");
    };
    has(
        blocked(
            "A:SP$ Destroy | ValidTgts$ Creature | ConditionDefined$ Targeted | ConditionPresent$ Card.Blue | ConditionCompare$ GE2 | SpellDescription$ Text.",
        ),
        "condition:about one object, compared with a number",
    );
    has(
        blocked(
            "A:SP$ Destroy | ValidTgts$ Creature | ConditionDefined$ Targeted | ConditionPresent$ Card | SpellDescription$ Text.",
        ),
        "condition:about one object, any card",
    );
    has(
        blocked(
            "A:SP$ Destroy | ValidTgts$ Creature | ConditionDefined$ Targeted | ConditionPresent$ Creature.tapped | SpellDescription$ Text.",
        ),
        "condition:about one object, a filter only a live object answers",
    );
    has(
        blocked(
            "A:SP$ Pump | ValidTgts$ Creature | NumAtt$ +1 | SubAbility$ DBPump | SpellDescription$ Text.\n\
             SVar:DBPump:DB$ Pump | ValidTgts$ Creature | NumAtt$ +1 | SubAbility$ DBDraw\n\
             SVar:DBDraw:DB$ Draw | Defined$ You | ConditionDefined$ Targeted | ConditionPresent$ Creature.Blue",
        ),
        "condition:about one object, not the chain's one target",
    );
    has(
        blocked(
            "A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Exile | SubAbility$ DBDraw | SpellDescription$ Text.\n\
             SVar:DBDraw:DB$ Draw | Defined$ You | ConditionDefined$ Targeted | ConditionPresent$ Creature.Blue",
        ),
        "condition:about a target a link moved",
    );
    let dies = card(
        "Test Odd Keeper",
        "R",
        "Creature Elemental",
        "PT:2/2\nT:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature.Other+YouCtrl | TriggerZones$ Battlefield | Execute$ TrigDraw | TriggerDescription$ Text.\n\
         SVar:TrigDraw:DB$ Draw | Defined$ You | ConditionDefined$ TriggeredCard | ConditionPresent$ Creature.Elemental",
    );
    has(
        forge_test_blockers(&dies),
        "condition:about the card a permanent became",
    );
}
