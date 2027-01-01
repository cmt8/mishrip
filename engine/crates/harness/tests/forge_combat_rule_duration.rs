//! D-434. See docs/rules-notes/d434-combat-rule-duration.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, declaration::Limit, layers::chars,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Guard";
const GUARD: &str = "Name:Test Guard
ManaCost:1
Types:Creature Elf
PT:3/3
S:Mode$ AttackRestrict | IsPresent$ Card.Self+tapped | MaxAttackers$ 1 | ValidDefender$ You | Description$ Text.
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Limit | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Limit:DB$ Effect | StaticAbilities$ Barrier | Duration$ UntilEndOfCombat
SVar:Barrier:Mode$ BlockRestrict | MaxBlockers$ 1 | ValidDefender$ Opponent | Description$ Text.
Oracle:Text.";
const FOX: &str = "Name:Test Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/1\nOracle:";
const PLAIN: &str = "Test Fox";
const DESTROY: &str = "Name:Test Storm\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const CALL: &str = "Name:Test Owl Captain
ManaCost:1
Types:Creature Elf
PT:3/3
T:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Call | TriggerDescription$ Text.
SVar:Call:DB$ Token | TokenScript$ test_moth | RememberTokens$ True | PumpKeywords$ Haste | PumpDuration$ EndOfTurn | SubAbility$ Duty
SVar:Duty:DB$ Effect | RememberObjects$ Remembered | StaticAbilities$ Required | Duration$ UntilEndOfCombat | SubAbility$ End
SVar:Required:Mode$ MustAttack | ValidCreature$ Card.IsRemembered | Description$ Text.
SVar:End:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
const DOUBLE: &str = "Name:Test Nest
ManaCost:1
Types:Enchantment
R:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Creature.YouCtrl | ReplaceWith$ Change | Description$ Text.
SVar:Change:DB$ ReplaceToken | Type$ Amount
Oracle:Text.";
const MOTH: &str = "Name:Test Moth\nManaCost:no cost\nTypes:Creature Insect\nPT:1/1\nOracle:";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[GUARD, FOX, DESTROY, CALL, DOUBLE], &[("test_moth", MOTH)]),
        434,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc
}
fn attack(attacker: ObjectId, defender: PlayerId) -> OptionDesc {
    OptionDesc::Attack { attacker, defender }
}
#[test]
fn cr_508_1c_live_tapped_status_applies_only_to_attacks_on_that_player() {
    for tapped in [true, false] {
        let mut sc = setup();
        let id = sc.card(B, Battlefield, NAME);
        if tapped {
            sc.tapped(id);
        }
        let foxes = sc.cards(A, Battlefield, &[PLAIN, PLAIN]);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("one creature can attack you")
                && text.contains("tapped")
                && text
                    .contains("each opponent can block with no more than one creature this combat"),
            "{text}"
        );
        s.pass_all().pick("first", |_, o| *o == attack(foxes[0], B));
        assert_eq!(s.options().contains(&attack(foxes[1], B)), !tapped);
        assert!(s.options().contains(&attack(foxes[1], C)));
    }
}
#[test]
fn cr_113_7a_limit_survives_its_source_and_each_defender_gets_a_blocker() {
    let mut sc = setup();
    let guard = sc.card(A, Battlefield, NAME);
    sc.card(A, Hand, "Test Storm");
    let ids = sc.cards(A, Battlefield, &[PLAIN, PLAIN]);
    let bs = sc.cards(B, Battlefield, &[PLAIN, PLAIN]);
    let cs = sc.cards(C, Battlefield, &[PLAIN, PLAIN]);
    let mut s = Script::new(sc.build());
    s.pass_all();
    for (id, p) in [(guard, B), (ids[0], B), (ids[1], C)] {
        s.pick("attack", |_, o| *o == attack(id, p));
    }
    s.cast("Test Storm").target_object(guard).pay().pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    s.pass_all();
    assert_eq!(s.st.lasting.len(), 1);
    assert_eq!(s.st.lasting[0].about, None);
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        g.pass_all();
        for (p, blocker, attacker) in [(B, bs[0], ids[0]), (C, cs[0], ids[1])] {
            assert_eq!(g.who(), p);
            assert_eq!(
                player_view(&g.st, p)
                    .declaration_rules
                    .unwrap()
                    .rules
                    .limits,
                [Limit {
                    planeswalker: None,
                    defender: None,
                    max: 1
                }]
            );
            g.pick("block", |_, o| {
                *o == OptionDesc::Block { attacker, blocker }
            });
        }
        assert_eq!(g.kind(), ChoiceKind::Priority);
        for _ in 0..8 {
            if g.st.turn.step == Step::PostcombatMain {
                break;
            }
            g.pass_all().keep_graveyard_order();
        }
        assert_eq!(g.st.turn.step, Step::PostcombatMain);
        assert!(g.st.lasting.is_empty());
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}
#[test]
fn cr_611_2c_the_doubled_tokens_are_each_required_to_attack() {
    let mut sc = setup();
    sc.turn(A, Step::PrecombatMain);
    let id = sc.card(A, Battlefield, "Test Owl Captain");
    sc.card(A, Battlefield, "Test Nest");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("That token attacks this combat if able"),
        "{text}"
    );
    s.pass_all().pass_all().pass_all();
    let tokens: Vec<_> =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .filter(|&id| s.st.object(id).is_token)
            .collect();
    assert_eq!(tokens.len(), 2);
    let plan = player_view(&s.st, A).declaration_rules.unwrap().rules;
    assert_eq!(plan.best(&[]), Some(2));
    for token in tokens {
        assert!(chars(&s.st, token).has(Keyword::Haste));
        assert!(
            s.st.lasting
                .iter()
                .any(|e| e.about == Some(token) && e.until_end_of_combat)
        );
    }
    assert!(!s.st.lasting.iter().any(|e| e.about == Some(id)));
}
#[test]
fn unsupported_durations_filters_and_missing_recipients_remain_blocked() {
    for s in [
        GUARD.replace("ValidDefender$ Opponent", "ValidDefender$ You"),
        GUARD.replace("UntilEndOfCombat", "ThisPhase"),
        GUARD.replace("tapped", "tapped+Unrecognized"),
        CALL.replace("BeginCombat", "Upkeep"),
        CALL.replace("Card.IsRemembered", "Creature.YouCtrl"),
        CALL.replace("RememberObjects$ Remembered | ", ""),
    ] {
        assert!(!forge_test_blockers(&s).is_empty(), "{s}");
    }
}
#[test]
fn cr_603_7_text_distinguishes_tokens_from_cards() {
    let spell: &str = "Name:Test Flock
ManaCost:0
Types:Sorcery
A:SP$ Token | TokenScript$ test_moth | TokenAmount$ 2 | TokenOwner$ You | PumpKeywords$ Haste | PumpDuration$ EOT | AtEOT$ Sacrifice | SpellDescription$ Text.
Oracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[spell], &[("test_moth", MOTH)]),
        434,
    );
    let id = sc.card(A, Hand, "Test Flock");
    let text = rules_text(sc.build().card_def(id)).join(" ");
    assert!(text.contains("sacrifice those tokens"), "{text}");
}
