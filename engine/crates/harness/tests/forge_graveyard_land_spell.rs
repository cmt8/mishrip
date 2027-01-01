//! D-2716. Independent uses over arrivals from any library.
use card_model::{CardType, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const HOST: &str = "Test Clay Warden";
const WARDEN: &str = "Name:Test Clay Warden\nManaCost:0\nTypes:Creature Human Warrior\nPT:0/5\n\
S:Mode$ Continuous | AffectedDefined$ Self | AddPower$ X | Description$ Text.\n\
SVar:X:Count$ValidGraveyard Creature$GreatestCardPower\n\
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Fill | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Fill:DB$ Mill | Defined$ Player | NumCards$ 1\n\
S:Mode$ Continuous | Affected$ Land.ThisTurnEnteredFrom_Library | Condition$ PlayerTurn | MayPlay$ True | MayPlayLimit$ 1 | MayPlayText$ Land | EffectZone$ Battlefield | AffectedZone$ Graveyard | Description$ Text.\n\
S:Mode$ Continuous | Affected$ Card.nonLand+ThisTurnEnteredFrom_Library | Condition$ PlayerTurn | MayPlay$ True | MayPlayLimit$ 1 | EffectZone$ Battlefield | AffectedZone$ Graveyard | Secondary$ True\nOracle:Text.";
const FILL: &str = "Name:Test Mud Storm\nManaCost:0\nTypes:Instant\nA:SP$ Mill | Defined$ Player | NumCards$ 2 | SpellDescription$ Text.\nOracle:Text.";
const OX: &str = "Name:Test Mud Ox\nManaCost:0\nTypes:Creature Ox\nPT:5/5\nOracle:";
const BAT: &str =
    "Name:Test Mud Bat\nManaCost:0\nTypes:Creature Bat\nPT:1/1\nK:Flash\nOracle:Flash";
const MODAL: &str = "Name:Test Mud Oak\nManaCost:0\nTypes:Creature Plant\nPT:2/2\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Mud Vale\nManaCost:no cost\nTypes:Land\nA:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const ADVENTURE: &str = "Name:Test Mud Drake\nManaCost:0\nTypes:Creature Drake\nPT:3/3\nAlternateMode:Adventure\nOracle:\n\nALTERNATE\n\nName:Test Mud Dash\nManaCost:0\nTypes:Instant Adventure\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const EXTRA: &str = "Name:Test Long Path\nManaCost:0\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ You | AdjustLandPlays$ 1 | Description$ Text.\nOracle:Text.";
const FREE: &str = "Name:Test Mud Bridge\nManaCost:1\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature.YouOwn | MayPlay$ True | AffectedZone$ Graveyard | Description$ Text.\nOracle:Text.";
const RETURN: &str = "Name:Test Mud Home\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const COUNTER: &str = "Name:Test Mud Wall\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const LOOK: &str = "Name:Test Mud Sight\nManaCost:0\nTypes:Instant\nA:SP$ Surveil | Amount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const TRADE: &str = "Name:Test Mud Trade\nManaCost:0\nTypes:Sorcery\nA:SP$ GainLife | Cost$ 0 Sac<1/Creature> | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const FEE: &str = "Name:Test Mud Fee\nManaCost:R\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";

fn scene(active: PlayerId, step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                WARDEN, FILL, OX, BAT, MODAL, ADVENTURE, EXTRA, FREE, RETURN, COUNTER, LOOK, TRADE,
                FEE,
            ],
            &[],
        ),
        2716,
    );
    sc.turn(active, step);
    for p in [A, B] {
        sc.library(p, "Island", 10);
        sc.card(p, Graveyard, "Test Mud Bat");
        sc.card(p, Graveyard, "Forest");
    }
    sc.cards(
        A,
        Hand,
        &["Test Mud Storm", "Test Mud Home", "Test Mud Sight"],
    );
    sc
}
fn mill(s: &mut Script) {
    s.cast("Test Mud Storm").pass_all().keep_graveyard_order();
}
fn plays(s: &Script) -> Vec<(ObjectId, u8, bool)> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::GraveyardPlay {
                card,
                face,
                kind: CardType::Land,
                ..
            } => Some((*card, *face, true)),
            OptionDesc::ZoneCast { card, face, .. } => Some((*card, *face, false)),
            _ => None,
        })
        .collect()
}
fn play(s: &mut Script, card: ObjectId, face: u8, land: bool) {
    s.pick("land or spell", |_, o| match o {
        OptionDesc::GraveyardPlay {
            card: c,
            face: f,
            kind: CardType::Land,
            ..
        } => land && *c == card && *f == face,
        OptionDesc::ZoneCast {
            card: c, face: f, ..
        } => !land && *c == card && *f == face,
        _ => false,
    });
}
#[test]
fn ordinary_land_limits_and_independent_allowances_from_both_graveyards_in_either_order() {
    let mut sc = scene(A, Step::PrecombatMain);
    sc.card(A, Hand, HOST);
    sc.card(A, Battlefield, "Test Long Path");
    sc.cards(A, Library, &["Swamp", "Test Mud Drake"]);
    sc.cards(B, Library, &["Mountain", "Test Mud Ox"]);
    let mut s = Script::new(sc.build());
    mill(&mut s);
    assert!(plays(&s).is_empty());
    s.cast(HOST).pass_all();
    let host = s.find(A, Battlefield, HOST).unwrap();
    let words = rules_text(s.st.card_def(host)).join(" ");
    assert!(
        words.contains("play one land") && words.contains("cast one spell"),
        "{words}"
    );
    assert_eq!(chars(&s.st, host).power, Some(5));
    let land = s.find(B, Graveyard, "Mountain").unwrap();
    let ox = s.find(B, Graveyard, "Test Mud Ox").unwrap();
    assert_eq!(plays(&s).len(), 5);
    let save = save_json(&s.st);
    for land_first in [true, false] {
        let mut g = Script::new(load_json(&save).unwrap());
        for is_land in [land_first, !land_first] {
            play(&mut g, if is_land { land } else { ox }, 0, is_land);
            if !is_land {
                g.pass_all();
            }
            assert!(
                plays(&g)
                    .iter()
                    .all(|(_, _, is_remaining)| *is_remaining != is_land)
            );
        }
        assert_eq!(g.st.used_play_rules.len(), 2);
        assert_eq!(g.st.player(A).lands_played_this_turn, 1);
        for name in ["Test Mud Ox", "Mountain"] {
            let id = g.find(B, Battlefield, name).unwrap();
            assert_eq!(chars(&g.st, id).controller, A);
        }
        assert_eq!(chars(&g.st, host).power, Some(3));
        assert!(plays(&g).is_empty());
        g.cast("Test Mud Home")
            .target_object(host)
            .pass_all()
            .cast(HOST)
            .pass_all();
        assert_eq!(plays(&g).len(), 3);
        let swamp = g.find(A, Graveyard, "Swamp").unwrap();
        play(&mut g, swamp, 0, true);
        assert_eq!(g.st.player(A).lands_played_this_turn, 2);
    }
}
#[test]
fn either_face_of_a_modal_card_spends_only_the_selected_route() {
    let mut sc = scene(A, Step::PrecombatMain);
    sc.card(A, Battlefield, HOST);
    sc.cards(B, Library, &["Test Mud Oak", "Test Mud Ox"]);
    let mut s = Script::new(sc.build());
    mill(&mut s);
    let oak = s.find(B, Graveyard, "Test Mud Oak").unwrap();
    assert!(plays(&s).contains(&(oak, 0, false)) && plays(&s).contains(&(oak, 1, true)));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    play(&mut s, oak, 1, true);
    assert!(s.find(B, Battlefield, "Test Mud Vale").is_some());
    assert_eq!(plays(&s).len(), 1);
    assert!(!plays(&s)[0].2);
    play(&mut saved, oak, 0, false);
    saved.pass_all();
    assert!(saved.find(B, Battlefield, "Test Mud Oak").is_some());
    assert!(plays(&saved).iter().all(|(_, _, land)| *land));
    assert_eq!(plays(&saved).len(), 2);
}
#[test]
fn combat_mill_allows_the_opponents_adventure_but_no_land_or_creature_spell() {
    let mut sc = scene(A, Step::BeginningOfCombat);
    let attacker = sc.card(A, Battlefield, HOST);
    sc.card(B, Library, "Test Mud Drake");
    let mut s = Script::new(sc.build());
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: B,
        }
    });
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
    s.pass_all();
    let card = s.find(B, Graveyard, "Test Mud Drake").unwrap();
    assert_eq!(plays(&s), [(card, 1, false)]);
    play(&mut s, card, 1, false);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 42);
    let exiled = s.find(B, Exile, "Test Mud Drake").unwrap();
    assert_eq!(s.st.object(exiled).adventure, Some(A));
    assert!(plays(&s).is_empty());
}
#[test]
fn another_permission_spends_neither_use_and_a_countered_card_loses_its_history() {
    let mut sc = scene(A, Step::PostcombatMain);
    sc.cards(A, Battlefield, &[HOST, "Test Mud Bridge"]);
    sc.cards(A, Library, &["Test Mud Ox", "Test Mud Drake"]);
    sc.card(B, Hand, "Test Mud Wall");
    let mut s = Script::new(sc.build());
    mill(&mut s);
    let ox = s.find(A, Graveyard, "Test Mud Ox").unwrap();
    assert!(plays(&s).contains(&(ox, 0, false)));
    s.cast("Test Mud Ox");
    let spell = s.st.stack[0].id;
    s.pass()
        .cast("Test Mud Wall")
        .target_object(spell)
        .pass_all();
    assert!(s.st.used_play_rules.is_empty());
    let new = s.find(A, Graveyard, "Test Mud Ox").unwrap();
    assert_ne!(ox, new);
    assert!(!plays(&s).iter().any(|(id, _, _)| *id == new));
    assert!(plays(&s).iter().any(|(_, _, land)| !*land));
}
#[test]
fn paying_the_full_price_can_sacrifice_the_grant_source() {
    let mut sc = scene(A, Step::PostcombatMain);
    let host = sc.card(A, Battlefield, HOST);
    sc.cards(B, Library, &["Test Mud Trade", "Test Mud Fee"]);
    let mut s = Script::new(sc.build());
    mill(&mut s);
    let spell = s.find(B, Graveyard, "Test Mud Trade").unwrap();
    let red = s.find(B, Graveyard, "Test Mud Fee").unwrap();
    assert!(!plays(&s).iter().any(|(id, _, _)| *id == red));
    play(&mut s, spell, 0, false);
    s.pick("sacrifice", |_, o| *o == OptionDesc::Card { card: host })
        .pay()
        .pass_all();
    assert_eq!(s.st.player(A).life, 43);
    assert!(s.find(A, Graveyard, HOST).is_some());
    assert!(s.find(B, Graveyard, "Test Mud Trade").is_some());
}
#[test]
fn surveil_is_an_arrival_but_only_on_the_controllers_turn() {
    for active in [A, B] {
        let mut sc = scene(active, Step::PrecombatMain);
        sc.card(A, Battlefield, HOST);
        sc.card(A, Library, "Test Mud Bat");
        let mut s = Script::new(sc.build());
        if active == B {
            s.pass();
        }
        s.cast("Test Mud Sight")
            .pass_all()
            .respond(Response::Pick(vec![0]));
        if active == B {
            s.pass();
        }
        assert_eq!(plays(&s).len(), usize::from(active == A));
    }
}
#[test]
fn incomplete_permissions_and_inconsistent_amounts_stay_blocked() {
    let extra = WARDEN
        .lines()
        .find(|line| line.contains("MayPlayText$ Land"))
        .unwrap();
    for bad in [
        format!("{WARDEN}\n{extra}"),
        format!(
            "{WARDEN}\n{}",
            extra.replace("MayPlayLimit$ 1", "MayPlayLimit$ 2")
        ),
        WARDEN.replace("MayPlayLimit$ 1", "MayPlayLimit$ 2"),
        WARDEN.replace("MayPlayText$ Land", "MayPlayText$ Creature"),
        WARDEN.replace(
            "Card.nonLand+ThisTurnEnteredFrom_Library",
            "Card.nonLand+ThisTurnEntered",
        ),
        WARDEN.replace("Secondary$ True", "Secondary$ False"),
        WARDEN.replace("Condition$ PlayerTurn", "Condition$ OpponentTurn"),
        WARDEN
            .lines()
            .filter(|l| !l.contains("Secondary$ True"))
            .collect::<Vec<_>>()
            .join("\n"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
