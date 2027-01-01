//! D-851. A token can be assigned a player without a planeswalker option.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const LEADER: &str = "Name:Test Cliff Leader\nManaCost:2\nTypes:Creature Dog\nPT:1/2\n\
T:Mode$ AttackersDeclared | Execute$ March | ValidAttackers$ Card.Self,Card.IsCommander+YouOwn | TriggerZones$ Battlefield | AttackingPlayer$ You | TriggerDescription$ Text.\n\
SVar:March:DB$ RepeatEach | RepeatPlayers$ Opponent | ChangeZoneTable$ True | RepeatSubAbility$ Pack\n\
SVar:Pack:DB$ Token | TokenScript$ test_cliff_cat | TokenTapped$ True | TokenAttacking$ Remembered\nOracle:Text.";
const ARTIST: &str = "Name:Test Cliff Artist\nManaCost:3\nTypes:Enchantment\n\
T:Mode$ AttackersDeclaredOneTarget | AttackedTarget$ Opponent | Execute$ DrawCat | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:DrawCat:DB$ Token | TokenScript$ test_cliff_cat | TokenOwner$ TriggeredAttackingPlayer | TokenTapped$ True | TokenAttacking$ TriggeredAttackedTarget\nOracle:Text.";
const RANGER: &str = "Name:Test Cliff Ranger\nManaCost:3\nTypes:Enchantment\n\
T:Mode$ AttackersDeclaredOneTarget | AttackedTarget$ Player | ValidAttackers$ Creature.YouCtrl | Execute$ Raise | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Raise:DB$ Token | TokenScript$ test_cliff_cat | TokenOwner$ You | TokenTapped$ True | TokenAttacking$ TriggeredAttackedTarget\nOracle:Text.";
const CAT: &str =
    "Name:Test Cliff Cat\nManaCost:no cost\nTypes:Creature Cat\nColors:green\nPT:1/1\nOracle:";
const BEAR: &str = "Name:Test Cliff Bear\nManaCost:2\nTypes:Creature Bear\nPT:2/2\nOracle:";
const WALKER: &str = "Name:Test Cliff Guide\nManaCost:4\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Cliff Twin\nManaCost:2\nTypes:Enchantment\nR:Event$ CreateToken | ValidToken$ Card.YouCtrl | ActiveZones$ Battlefield | ReplaceWith$ More | Description$ Text.\nSVar:More:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const HIT: &str = "Name:Test Cliff Strike\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Player | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(
            &[LEADER, ARTIST, RANGER, BEAR, WALKER, DOUBLE, HIT],
            &[("test_cliff_cat", CAT)],
        ),
        851,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C, D] {
        sc.library(p, "Forest", 8);
        if p != A {
            let walker = sc.card(p, Battlefield, "Test Cliff Guide");
            sc.counters(walker, CounterKind::LOYALTY, 3);
        }
    }
    sc
}
fn declare(sc: Scenario, units: &[(ObjectId, PlayerId)]) -> Script {
    let mut s = Script::new(sc.build());
    s.pass_all();
    let mut announced = 0;
    while s.kind() == ChoiceKind::DeclareAttackers {
        let chosen = units
            .iter()
            .map(|&(attacker, defender)| OptionDesc::Attack { attacker, defender })
            .find(|o| s.options().contains(o));
        if let Some(a) = chosen {
            s.pick("attack", |_, o| *o == a);
            announced += 1;
        } else {
            s.respond(Response::Pick(vec![]));
        }
    }
    assert_eq!(announced, units.len());
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order(vec![1, 0]));
    }
    s
}
fn tokens(s: &Script) -> Vec<PlayerId> {
    let mut out = vec![];
    for a in &s.st.combat.as_ref().unwrap().attackers {
        let o = s.st.object(a.attacker);
        if o.is_token {
            assert!(a.planeswalker.is_none() && o.tapped);
            assert_eq!(
                (
                    o.owner,
                    engine_core::layers::chars(&s.st, a.attacker).controller
                ),
                (A, A)
            );
            out.push(a.defender);
        }
    }
    out.sort();
    out
}
#[test]
fn source_commander_or_both_are_one_trigger_and_assignments_survive_doubling() {
    for mask in 0..4 {
        let mut sc = scene();
        let source = sc.card(A, Battlefield, "Test Cliff Leader");
        let commander = sc.commander(A, Battlefield, "Test Cliff Bear");
        let ordinary = sc.card(A, Battlefield, "Test Cliff Bear");
        sc.card(A, Battlefield, "Test Cliff Twin");
        let mut units = vec![(ordinary, B)];
        if mask & 1 != 0 {
            units.push((source, B));
        }
        if mask & 2 != 0 {
            units.push((commander, C));
        }
        let mut s = declare(sc, &units);
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            text.contains("this creature and/or your commander")
                && text.contains("attacking that player")
                && !text.contains("planeswalker"),
            "{text}"
        );
        if mask == 0 {
            assert!(s.st.stack.is_empty());
            continue;
        }
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_ne!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(tokens(&s), [B, B, C, C, D, D]);
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn attacker_creates_tokens_only_against_the_opponents_actually_attacked() {
    let mut sc = scene();
    let source = sc.card(D, Battlefield, "Test Cliff Artist");
    sc.card(A, Battlefield, "Test Cliff Twin");
    let units = [B, B, C, D].map(|p| (sc.card(A, Battlefield, "Test Cliff Bear"), p));
    let mut s = declare(sc, &units);
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("attacking player creates") && text.contains("attacking that opponent"),
        "{text}"
    );
    assert_eq!(s.st.stack.len(), 2);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for game in [&mut s, &mut saved] {
        game.pass_all().pass_all();
        assert_eq!(tokens(game), [B, B, C, C]);
        assert!(game.st.stack.is_empty());
    }
    assert_eq!(&s.events[mark..], saved.events.as_slice());
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn your_attack_creates_one_group_for_each_directly_attacked_player() {
    let mut sc = scene();
    let source = sc.card(A, Battlefield, "Test Cliff Ranger");
    sc.card(C, Battlefield, "Test Cliff Ranger");
    sc.card(A, Battlefield, "Test Cliff Twin");
    let units = [B, B, D].map(|p| (sc.card(A, Battlefield, "Test Cliff Bear"), p));
    let mut s = declare(sc, &units);
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("Whenever you attack a player, create")
            && text.contains("attacking that player"),
        "{text}"
    );
    assert_eq!(s.st.stack.len(), 2);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for t in [&mut s, &mut replay] {
        t.pass_all().pass_all();
        assert_eq!(tokens(t), [B, B, D, D]);
        assert!(t.st.stack.is_empty());
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn attacking_a_planeswalker_does_not_create_a_group_for_its_controller() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Cliff Ranger");
    let bear = sc.card(A, Battlefield, "Test Cliff Bear");
    let mut s = Script::new(sc.build());
    let walker = s.find(B, Battlefield, "Test Cliff Guide").unwrap();
    s.pass_all().pick("attack walker", |_, o| {
        *o == OptionDesc::AttackPlaneswalker {
            attacker: bear,
            planeswalker: walker,
        }
    });
    assert!(s.st.stack.is_empty());
    assert!(tokens(&s).is_empty());
}
#[test]
fn no_new_defender_when_the_assigned_player_leaves() {
    let mut sc = scene();
    sc.card(D, Battlefield, "Test Cliff Artist");
    sc.card(A, Hand, "Test Cliff Strike");
    sc.life(B, 2);
    let bear = sc.card(A, Battlefield, "Test Cliff Bear");
    let mut s = declare(sc, &[(bear, B)]);
    s.cast("Test Cliff Strike").target_player(B).pass_all();
    assert!(!s.st.in_game(B));
    s.pass_all();
    let cat = s.find(A, Battlefield, "Test Cliff Cat").unwrap();
    assert!(s.st.object(cat).tapped);
    assert!(tokens(&s).is_empty());
}
#[test]
fn incompatible_creators_assignments_or_commander_filters_stay_blocked() {
    for bad in [
        ARTIST.replace("TriggeredAttackingPlayer", "You"),
        RANGER.replace("Creature.YouCtrl", "Creature.OppCtrl"),
        RANGER.replace("TokenOwner$ You", "TokenOwner$ Opponent"),
        RANGER.replace("AttackedTarget$ Player", "AttackedTarget$ Planeswalker"),
        ARTIST.replace("TriggeredAttackedTarget", "TriggeredTarget"),
        ARTIST.replace("AttackedTarget$ Opponent", "AttackedTarget$ Player"),
        ARTIST.replace("TokenTapped$ True", "TokenTapped$ False"),
        LEADER.replace("Card.IsCommander+YouOwn", "Card.IsCommander+YouCtrl"),
        LEADER.replace("AttackingPlayer$ You", "AttackingPlayer$ Player"),
        LEADER.replace("RepeatPlayers$ Opponent", "RepeatPlayers$ Player"),
        LEADER.replace("TokenTapped$ True", "TokenOwner$ RememberedPlayer"),
    ] {
        let cards = [("title".to_string(), bad.clone())];
        let tokens = [("test_cliff_cat".to_string(), CAT.to_string())];
        let lib = card_db::forge::Library::build(&cards, &tokens, None);
        assert!(!lib.blocked.is_empty(), "{bad}");
    }
}
