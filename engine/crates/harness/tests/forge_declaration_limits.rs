//! D-431. See docs/rules-notes/d431-declaration-limits.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    declaration::{Limit, Refusal},
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const BODY: &str = "Name:Test Goat\nManaCost:1\nTypes:Creature Goat\nPT:2/2\nOracle:";
const NAME: &str = "Test Goat";
const LIMIT: &str = "Name:Test Narrow Path
ManaCost:1
Types:Artifact
S:Mode$ AttackRestrict | MaxAttackers$ 1 | Description$ Text.
S:Mode$ BlockRestrict | MaxBlockers$ 1 | Description$ Text.
Oracle:Text.";
const TUNNEL: &str = "Name:Test Tunnel
ManaCost:2
Types:Artifact
S:Mode$ AttackRestrict | MaxAttackers$ 2 | ValidDefender$ You | Description$ Text.
Oracle:Text.";
const BLOCK: &str = "Name:Test Barrier
ManaCost:2
Types:Enchantment
S:Mode$ BlockRestrict | MaxBlockers$ 1 | Description$ Text.
Oracle:Text.";
const PW:&str="Name:Test Protector
ManaCost:1
Types:Legendary Planeswalker Ajani
Loyalty:4
A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 2 | SpellDescription$ Text.
Oracle:Text.";
fn actor(name: &str, ability: &str) -> String {
    BODY.replace(NAME, name)
        .replace("Oracle:", &format!("{ability}\nOracle:Text."))
}
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[
                LIMIT,
                TUNNEL,
                BLOCK,
                BODY,
                PW,
                WARDEN,
                &WARDEN.replace("Test Warden", "Test Keeper"),
                &actor("Test Twin", "K:CARDNAME can't attack alone."),
                &actor("Test Wild", "S:Mode$ MustAttack | ValidCreature$ Card.Self"),
                &actor("Test Guard", "S:Mode$ MustBlock | ValidCreature$ Card.Self"),
                &actor("Test Fiend", "K:Menace"),
            ],
            &[],
        ),
        431,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc
}
fn attack(attacker: ObjectId, defender: PlayerId) -> OptionDesc {
    OptionDesc::Attack { attacker, defender }
}
#[test]
fn cr_508_1d_only_the_required_creature_may_attack() {
    let mut sc = setup();
    let rule = sc.card(C, Battlefield, "Test Narrow Path");
    let ids = sc.cards(A, Battlefield, &[NAME, "Test Wild", NAME]);
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.options(), [attack(ids[1], B), attack(ids[1], C)]);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    let plan = player_view(&s.st, A).declaration_rules.unwrap().rules;
    assert_eq!(plan.best(&[]), Some(1));
    assert!(matches!(
        plan.judge(&[Some(0), Some(1), None]),
        Err(Refusal::TooMany { actual: 2, .. })
    ));
    assert!(matches!(
        plan.judge(&[None, None, Some(0)]),
        Err(Refusal::Requirements { possible: 1, .. })
    ));
    let text = rules_text(s.st.card_def(rule)).join(" ");
    assert!(
        text.contains("one creature can attack") && text.contains("one creature can block"),
        "{text}"
    );
    s.pick("attack B", |_, o| *o == attack(ids[1], B));
    assert_eq!(s.st.combat.as_ref().unwrap().attackers.len(), 1);
    assert_eq!(s.kind(), ChoiceKind::Priority);
}
#[test]
fn cr_506_5_a_single_attack_slot_cannot_pair_the_twins() {
    let mut sc = setup();
    sc.card(B, Battlefield, "Test Narrow Path");
    sc.cards(A, Battlefield, &["Test Twin", "Test Twin"]);
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.combat.as_ref().unwrap().attackers.is_empty());
}
#[test]
fn cr_802_3a_two_copies_do_not_stack_and_other_destinations_remain_legal() {
    let mut sc = setup();
    sc.cards(B, Battlefield, &["Test Tunnel", "Test Tunnel"]);
    let pw = sc.card(B, Battlefield, "Test Protector");
    sc.counters(pw, CounterKind::LOYALTY, 4);
    let goats = sc.cards(A, Battlefield, &[NAME; 4]);
    let mut s = Script::new(sc.build());
    s.pass_all().pick("first", |_, o| *o == attack(goats[0], B));
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        let rules = player_view(&g.st, A).declaration_rules.unwrap().rules;
        assert_eq!(
            rules.limits,
            [Limit {
                planeswalker: None,
                defender: Some(B),
                max: 2
            }]
        );
        g.pick("second", |_, o| *o == attack(goats[1], B));
        assert!(!g.options().contains(&attack(goats[2], B)));
        assert!(g.options().contains(&attack(goats[2], C)));
        g.pick("planeswalker", |_, o| {
            *o == OptionDesc::AttackPlaneswalker {
                attacker: goats[2],
                planeswalker: pw,
            }
        });
        g.pick("different opponent", |_, o| *o == attack(goats[3], C));
        assert_eq!(g.st.combat.as_ref().unwrap().attackers.len(), 4);
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}
#[test]
fn cr_509_1b_menace_needs_more_than_the_entire_allowance() {
    for blocker in [NAME, "Test Guard"] {
        let mut sc = setup();
        sc.card(B, Battlefield, "Test Narrow Path");
        let attacker = sc.card(A, Battlefield, "Test Fiend");
        sc.cards(B, Battlefield, &[blocker; 3]);
        let mut s = Script::new(sc.build());
        s.pass_all()
            .pick("attack B", |_, o| *o == attack(attacker, B))
            .pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(
            s.st.combat.as_ref().unwrap().attackers[0]
                .blockers
                .is_empty()
        );
    }
}
#[test]
fn cr_802_4b_defenders_each_get_their_own_allowance() {
    let mut sc = setup();
    sc.card(B, Battlefield, "Test Barrier");
    let ids = sc.cards(A, Battlefield, &[NAME; 3]);
    let bs = sc.cards(B, Battlefield, &["Test Guard"; 2]);
    let cs = sc.cards(C, Battlefield, &[NAME; 2]);
    let mut s = Script::new(sc.build());
    s.pass_all();
    for (id, p) in ids.iter().zip([B, B, C]) {
        s.pick("attack", |_, o| *o == attack(*id, p));
    }
    s.pass_all();
    assert_eq!(s.who(), B);
    let plan = player_view(&s.st, B).declaration_rules.unwrap().rules;
    assert_eq!(plan.best(&[]), Some(1));
    assert!(matches!(
        plan.judge(&[Some(0), Some(1)]),
        Err(Refusal::TooMany { actual: 2, .. })
    ));
    s.respond(Response::Pick(vec![]));
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    s.pick("guard", |_, o| {
        *o == OptionDesc::Block {
            attacker: ids[0],
            blocker: bs[1],
        }
    });
    assert_eq!(s.who(), C);
    s.pick("block", |_, o| {
        *o == OptionDesc::Block {
            attacker: ids[2],
            blocker: cs[0],
        }
    });
    assert_eq!(s.kind(), ChoiceKind::Priority);
    let attacks = &s.st.combat.as_ref().unwrap().attackers;
    assert_eq!(attacks[0].blockers, [bs[1]]);
    assert!(attacks[1].blockers.is_empty());
    assert_eq!(attacks[2].blockers, [cs[0]]);
}
#[test]
fn unsupported_defenders_and_variable_limits_stay_blocked() {
    for bad in [
        TUNNEL.replace("2 | ValidDefender", "X | ValidDefender"),
        TUNNEL.replace("ValidDefender$ You", "ValidDefender$ Card.Self"),
        TUNNEL.replace(
            "ValidDefender$ You",
            "ValidDefender$ You | ValidCard$ Creature",
        ),
        BLOCK.replace("MaxBlockers$ 1", "MaxBlockers$ 1 | ValidDefender$ You"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
const WARDEN:&str="Name:Test Warden
ManaCost:3
Types:Legendary Planeswalker
Loyalty:3
S:Mode$ AttackRestrict | MaxAttackers$ 1 | ValidDefender$ Card.Self | Description$ Text.
A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 3 | SpellDescription$ Text.
Oracle:Text.";
#[test]
fn cr_508_1c_attackers_against_each_planeswalker_are_counted_separately() {
    let mut sc = setup();
    let first = sc.card(B, Battlefield, "Test Warden");
    let second = sc.card(B, Battlefield, "Test Keeper");
    for pw in [first, second] {
        sc.counters(pw, CounterKind::LOYALTY, 3);
    }
    let herd = sc.cards(A, Battlefield, &["Test Wild"; 4]);
    let mut s = Script::new(sc.build());
    let walk = |i: usize, planeswalker| OptionDesc::AttackPlaneswalker {
        attacker: herd[i],
        planeswalker,
    };
    s.pass_all();
    assert_eq!(
        player_view(&s.st, A)
            .declaration_rules
            .unwrap()
            .rules
            .best(&[]),
        Some(4)
    );
    s.pick("first", |_, o| *o == walk(0, first));
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        assert!(!g.options().contains(&walk(1, first)));
        g.pick("other", |_, o| *o == walk(1, second));
        assert!(!g.options().contains(&walk(2, second)));
        g.pick("player", |_, o| *o == attack(herd[2], B))
            .pick("player", |_, o| *o == attack(herd[3], B));
        assert_eq!(g.st.combat.as_ref().unwrap().attackers.len(), 4);
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    assert!(!forge_test_blockers(&WARDEN.replace("Card.Self", "Card.Other")).is_empty());
}
