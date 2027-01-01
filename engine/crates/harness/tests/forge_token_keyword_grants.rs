//! D-426. See docs/rules-notes/d426-token-keyword-grants.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const TOKENS: [(&str, &str); 2] = [
    (
        "test_moth",
        "Name:Test Moth\nManaCost:no cost\nTypes:Creature Insect\nPT:1/1\nK:Flying\nOracle:Flying",
    ),
    (
        "test_fox",
        "Name:Test Desert Fox\nManaCost:no cost\nTypes:Creature Fox\nPT:2/2\nOracle:",
    ),
];
const NAME: &str = "Test Moonlight Rush";
const SPELL:&str="Name:Test Moonlight Rush
ManaCost:0
Types:Instant
A:SP$ Token | TokenScript$ test_moth | TokenOwner$ You | PumpKeywords$ Menace & Haste | PumpDuration$ EOT | SpellDescription$ Text.
Oracle:Text.";
const CHANNEL:&str="Name:Test Moonlit Grove
ManaCost:no cost
Types:Legendary Land
A:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.
A:AB$ Token | PrecostDesc$ Channel — | Cost$ 1 G Discard<1/CARDNAME> | ActivationZone$ Hand | TokenAmount$ 2 | TokenScript$ test_moth | PumpKeywords$ Haste | PumpDuration$ EOT | ReduceCost$ X | SpellDescription$ Text.
SVar:X:Count$Valid Creature.Legendary+YouCtrl
Oracle:Text.";
const WATCH:&str="Name:Test Signal Chief
ManaCost:0
Types:Creature Elf
PT:2/1
T:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | IsPresent$ Card.IsCommander+YouOwn+YouCtrl | TriggerZones$ Battlefield | Execute$ Flock | TriggerDescription$ Text.
SVar:Flock:DB$ Token | TokenScript$ test_moth | TokenOwner$ You | PumpKeywords$ Haste | PumpDuration$ EndOfTurn
Oracle:Text.";
const LEADER: &str =
    "Name:Test Noble Rider\nManaCost:0\nTypes:Legendary Creature Elf\nPT:1/1\nOracle:";
const COPY: &str = "Name:Test Trace\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const PLAIN: &str = "Name:Test Dawn\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ test_moth | SpellDescription$ Text.\nOracle:Text.";
fn scene(spell: &str, extras: &[&str]) -> Scenario {
    let mut cards = vec![spell, LEADER, PLAIN, COPY];
    cards.extend_from_slice(extras);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &TOKENS),
        426,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc
}
fn tokens(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token)
        .collect()
}
fn advance(s: &mut Script, stop: impl Fn(&Script) -> bool) {
    for _ in 0..50 {
        if stop(s) {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => {
                s.pass();
            }
            ChoiceKind::DeclareAttackers => {
                s.respond(Response::Pick(Vec::new()));
            }
            _ => panic!("unexpected {:?}", s.kind()),
        }
    }
    panic!("could not reach step");
}
#[test]
fn cr_611_2c_only_those_tokens_and_cr_707_2_a_copy_keeps_only_printed_abilities() {
    for timed in [true, false] {
        let mut sc = scene(
            &SPELL.replace(
                " | PumpDuration$ EOT",
                if timed { " | PumpDuration$ EOT" } else { "" },
            ),
            &[],
        );
        let spell = sc.card(A, Hand, NAME);
        sc.cards(A, Hand, &["Test Dawn", "Test Trace"]);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(spell)).join(" ");
        assert!(text.contains("That token gains menace and haste"), "{text}");
        assert_eq!(text.contains("until end of turn"), timed);
        s.cast("Test Dawn").pay().pass_all();
        s.cast(NAME).pay().pass_all();
        let id = tokens(&s)[1];
        s.cast("Test Trace").target_object(id).pay().pass_all();
        assert_eq!(tokens(&s).len(), 3);
        for token in tokens(&s) {
            let c = chars(&s.st, token);
            assert!(c.has(Keyword::Flying));
            assert_eq!(c.has(Keyword::Haste), token == id);
            assert_eq!(c.has(Keyword::Menace), token == id);
        }
        advance(&mut s, |s| {
            s.st.turn.active == B && s.st.turn.step == Step::Upkeep
        });
        assert_eq!(chars(&s.st, id).has(Keyword::Haste), !timed);
    }
}
#[test]
fn cr_614_6_include_doubled_substituted_and_additional_tokens() {
    for (outcome, n) in [
        ("Amount", 2),
        ("AddToken | Amount$ 1 | TokenScript$ test_fox", 2),
        ("ReplaceToken | TokenScript$ test_fox", 1),
    ] {
        let change = format!(
            "Name:Test Dunes\nManaCost:0\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Creature.YouCtrl | ReplaceWith$ Change | Description$ Text.\nSVar:Change:DB$ ReplaceToken | Type$ {outcome}\nOracle:Text."
        );
        let mut sc = scene(SPELL, &[&change]);
        sc.card(A, Battlefield, "Test Dunes");
        sc.card(A, Hand, NAME);
        let mut s = Script::new(sc.build());
        s.cast(NAME).pay().pass_all();
        assert_eq!(tokens(&s).len(), n);
        for token in tokens(&s) {
            let c = chars(&s.st, token);
            assert!(c.has(Keyword::Haste) && c.has(Keyword::Menace));
        }
    }
}
#[test]
fn cr_702_10_combat_trigger_depends_on_commander_and_the_new_token_may_attack() {
    for leader in [A, B] {
        let mut sc = scene(WATCH, &[]);
        sc.card(A, Battlefield, "Test Signal Chief");
        sc.commander(leader, Battlefield, "Test Noble Rider");
        let mut s = Script::new(sc.build());
        advance(&mut s, |s| s.kind() == ChoiceKind::DeclareAttackers);
        assert_eq!(tokens(&s).len(), usize::from(leader == A));
        if leader == A {
            let id = tokens(&s)[0];
            advance(&mut s, |s| {
                s.kind() == ChoiceKind::DeclareAttackers
                    && s.has(|_, o| matches!(o,OptionDesc::Attack{attacker,..} if *attacker==id))
            });
            s.pick(
                "attack with new token",
                |_, o| matches!(o,OptionDesc::Attack{attacker,..} if *attacker==id),
            );
            assert!(engine_core::layers::combat_role(&s.st, id).0);
        }
    }
}
#[test]
fn hand_activation_can_grant_haste_after_the_source_was_discarded() {
    let mut sc = scene(CHANNEL, &[]);
    sc.cards(A, Battlefield, &["Forest", "Test Noble Rider"]);
    sc.card(A, Hand, "Test Moonlit Grove");
    let mut s = Script::new(sc.build());
    s.activate("Test Moonlit Grove").pay();
    assert!(s.find(A, Graveyard, "Test Moonlit Grove").is_some());
    s.pass_all();
    assert_eq!(tokens(&s).len(), 2);
    for id in tokens(&s) {
        assert!(chars(&s.st, id).has(Keyword::Haste));
    }
}
#[test]
fn cr_603_7_delayed_sacrifice_is_independent_of_the_grant() {
    let mut sc = scene(
        &SPELL.replace("PumpDuration$ EOT", "PumpDuration$ EOT | AtEOT$ Sacrifice"),
        &[],
    );
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all();
    let id = tokens(&s)[0];
    advance(&mut s, |s| s.st.turn.step == Step::End);
    assert!(chars(&s.st, id).has(Keyword::Haste));
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(tokens(&s).is_empty());
}
#[test]
fn saving_with_an_entry_replacement_pending_keeps_the_grant() {
    let drums = "Name:Test Rhythm\nManaCost:0\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature.YouCtrl | AddKeyword$ Riot | Description$ Text.\nOracle:Text.";
    let mut sc = scene(SPELL, &[drums]);
    sc.card(A, Battlefield, "Test Rhythm");
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all();
    assert!(matches!(s.kind(), ChoiceKind::AsEnters { .. }));
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.pick("counter", |_, o| *o == OptionDesc::Accept);
        let c = chars(&g.st, tokens(g)[0]);
        assert!(c.has(Keyword::Haste) && c.has(Keyword::Menace));
        assert_eq!(c.power, Some(2));
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn keyword_duration_recipient_and_unknown_keys_are_checked() {
    for bad in [
        SPELL.replace("EOT", "Other"),
        SPELL.replace("Menace", "Unrecognized"),
        SPELL.replace("TokenOwner$ You", "TokenOwner$ Opponent"),
        SPELL.replace("PumpKeywords$ Menace & Haste | ", ""),
        SPELL.replace("PumpDuration$", "PumpDurationOther$"),
    ] {
        let tokens = TOKENS.map(|(key, script)| (key.to_string(), script.to_string()));
        let lib = card_db::forge::Library::build(&[("bad".into(), bad.clone())], &tokens, None);
        assert!(!lib.blocked.is_empty(), "{bad}");
    }
}
