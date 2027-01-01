//! D-301. CR 508.4. See docs/rules-notes/d301-attacking-each-opponent.md.
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response};
use harness::{forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const TOKENS: [(&str, &str); 2] = [
    (
        "w_1_1_test_cleric",
        "Name:Test Cleric Token\nManaCost:no cost\nTypes:Creature Cleric\nColors:white\nPT:1/1\nOracle:",
    ),
    (
        "g_2_2_test_beast",
        "Name:Test Beast Token\nManaCost:no cost\nTypes:Creature Beast\nColors:green\nPT:2/2\nOracle:",
    ),
];
const LEADER: &str = "Name:Test Patrol\nManaCost:3\nTypes:Creature Scout\nPT:2/3\n\
    T:Mode$ AttackersDeclared | AttackingPlayer$ You | Execute$ Each | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
    SVar:Each:DB$ RepeatEach | RepeatPlayers$ Opponent | ChangeZoneTable$ True | RepeatSubAbility$ Batch\n\
    SVar:Batch:DB$ Token | TokenScript$ w_1_1_test_cleric | TokenTapped$ True | TokenAttacking$ RememberedPlayer & Valid Planeswalker.ControlledBy Remembered | TokenOwner$ You\nOracle:Text.";
const WALKER: &str = "Name:Test Lookout\nManaCost:4\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Extra Patrol\nManaCost:3\nTypes:Enchantment\nR:Event$ CreateToken | ValidToken$ Card.YouCtrl | ActiveZones$ Battlefield | ReplaceWith$ More | Description$ Text.\nSVar:More:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";

fn setup(leader: &str, extra: Option<&str>) -> (Scenario, ObjectId) {
    let mut cards = vec![leader, WALKER];
    cards.extend(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&cards, &TOKENS),
        301,
    );
    for p in [A, B, C, D] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::BeginningOfCombat);
    let id = sc.card(A, Zone::Battlefield, "Test Patrol");
    if extra.is_some() {
        sc.card(A, Zone::Battlefield, "Test Extra Patrol");
    }
    (sc, id)
}
fn declare(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.pass_all().pick("attack", |_, o| {
        matches!(o, OptionDesc::Attack { defender: D, .. })
    });
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    s
}
#[test]
fn each_doubled_token_may_attack_only_its_opponent_or_their_walker() {
    let (mut sc, id) = setup(LEADER, Some(DOUBLE));
    let mut walkers = Vec::new();
    for p in [B, C, D] {
        let walker = sc.card(p, Zone::Battlefield, "Test Lookout");
        sc.counters(walker, card_model::CounterKind::LOYALTY, 3);
        walkers.push((p, walker));
    }
    let mut s = declare(sc);
    for choose_walker in [false, true] {
        for &(defender, planeswalker) in &walkers {
            let ChoiceKind::ChooseDefender { attacker } = s.kind() else {
                panic!("{:?}", s.decision())
            };
            assert_eq!(s.who(), A);
            assert_eq!(
                s.options(),
                [
                    OptionDesc::Attack { attacker, defender },
                    OptionDesc::AttackPlaneswalker {
                        attacker,
                        planeswalker
                    }
                ]
            );
            let mut loaded = load_json(&save_json(&s.st)).unwrap();
            let before = loaded.state_hash();
            assert!(engine_core::step(&mut loaded, Response::Pick(vec![2])).is_err());
            assert_eq!(loaded.state_hash(), before);
            let answer = Response::Pick(vec![usize::from(choose_walker)]);
            engine_core::step(&mut loaded, answer.clone()).unwrap();
            s.respond(answer);
            assert_eq!(s.st.state_hash(), loaded.state_hash());
        }
    }
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(A).attackers_declared_this_turn.len(), 1);
    let attacks = &s.st.combat.as_ref().unwrap().attackers;
    assert_eq!(attacks.len(), 7);
    for attack in attacks.iter().filter(|a| a.attacker != id) {
        let token = s.st.object(attack.attacker);
        assert!(token.tapped && token.copy.is_none());
        assert_eq!(token.owner, A);
        assert_eq!(s.name(attack.attacker), "Test Cleric Token");
    }
    assert!(s.st.delayed.is_empty());
    let cat = &s.st.catalog;
    let words = card_model::describe::rules_text_in(s.st.card_def(id), &|k| {
        cat.find(k).map(|c| cat.get(c))
    })
    .join(" ");
    assert!(
        words.contains("for each opponent")
            && words.contains("tapped and attacking that player or a planeswalker they control"),
        "{words}"
    );
}
#[test]
fn fixed_addition_is_once_for_the_batch_while_replacements_follow_their_assignment() {
    for replace in [true, false] {
        let how = if replace {
            "ReplaceToken"
        } else {
            "AddToken | Amount$ 1"
        };
        let extra = DOUBLE.replace(
            "Type$ Amount",
            &format!("Type$ {how} | TokenScript$ g_2_2_test_beast"),
        );
        let (sc, _) = setup(LEADER, Some(&extra));
        let mut s = declare(sc);
        if !replace {
            let ChoiceKind::ChooseDefender { attacker } = s.kind() else {
                panic!("{:?}", s.decision())
            };
            assert_eq!(s.name(attacker), "Test Beast Token");
            assert_eq!(
                s.options(),
                [B, C, D].map(|defender| OptionDesc::Attack { attacker, defender })
            );
            s.respond(Response::Pick(vec![0]));
        }
        let attacks = &s.st.combat.as_ref().unwrap().attackers;
        assert_eq!(attacks.len(), if replace { 4 } else { 5 });
        for (i, p) in [B, C, D].into_iter().enumerate() {
            let info = &attacks[1 + i];
            assert_eq!(info.defender, p);
            assert_eq!(
                s.name(info.attacker),
                if replace {
                    "Test Beast Token"
                } else {
                    "Test Cleric Token"
                }
            );
            assert!(s.st.object(info.attacker).tapped);
        }
    }
}
#[test]
fn the_bare_remembered_player_never_offers_a_planeswalker() {
    let direct = LEADER.replace(
        "RememberedPlayer & Valid Planeswalker.ControlledBy Remembered",
        "RememberedPlayer",
    );
    let (mut sc, _) = setup(&direct, Some(DOUBLE));
    let walker = sc.card(B, Zone::Battlefield, "Test Lookout");
    sc.counters(walker, card_model::CounterKind::LOYALTY, 3);
    let s = declare(sc);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    let attacks = &s.st.combat.as_ref().unwrap().attackers;
    assert_eq!(attacks.len(), 7);
    for p in [B, C, D] {
        assert_eq!(attacks[1..].iter().filter(|a| a.defender == p).count(), 2);
    }
}

#[test]
fn untapped_amount_per_opponent() {
    let (sc, _) = setup(&LEADER.replace("TokenTapped$ True", "TokenAmount$ 2"), None);
    let s = declare(sc);
    let attacks = &s.st.combat.as_ref().unwrap().attackers;
    assert_eq!(attacks.len(), 7);
    for a in &attacks[1..] {
        assert!(!s.st.object(a.attacker).tapped);
    }
    for p in [B, C, D] {
        assert_eq!(attacks[1..].iter().filter(|a| a.defender == p).count(), 2);
    }
}
#[test]
fn unsupported_repetitions_and_defenders_are_blocked_even_with_the_token_available() {
    let tokens = TOKENS.map(|(k, v)| (k.to_string(), v.to_string()));
    for (from, to) in [
        ("RepeatPlayers$ Opponent", "RepeatPlayers$ Player"),
        ("ChangeZoneTable$ True", "ChangeZoneTable$ False"),
        ("TokenOwner$ You", "TokenOwner$ RememberedPlayer"),
        ("TokenTapped$ True", "TokenTapped$ False"),
        ("TokenTapped$ True", "TokenAmount$ X"),
        ("TokenTapped$ True", "Unknown$ 2"),
        ("TokenTapped$ True", "SubAbility$ More"),
        ("TokenTapped$ True", "TokenPower$ 2"),
        (
            "RememberedPlayer & Valid Planeswalker.ControlledBy Remembered",
            "RememberedPlayer & Valid Planeswalker",
        ),
    ] {
        let cards = [("entry".to_string(), LEADER.replace(from, to))];
        let lib = card_db::forge::Library::build(&cards, &tokens, None);
        assert!(!lib.blocked.is_empty(), "{to}");
    }
}
