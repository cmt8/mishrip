//! D-912. CR 111.3, 603.7c, 608.2h and 707.2.
use card_model::{CounterKind, CounterName, Keyword, describe::rules_text_in};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SOURCE: &str = "Name:Test Moss Nest\nManaCost:2\nTypes:Artifact\n\
 T:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Add | TriggerDescription$ Text.\n\
 SVar:Add:DB$ PutCounter | Defined$ Self | CounterType$ OIL | CounterNum$ 1 | SubAbility$ Create\n\
 SVar:Create:DB$ Token | TokenScript$ test_moss_bird | TokenOwner$ You | TokenPower$ X | AtEOT$ Sacrifice\n\
 SVar:X:Count$CardCounters.OIL\nOracle:At the beginning of combat on your turn, put an oil counter on Test Moss Nest, then create an X/2 Bird creature token with flying and haste, where X is the number of oil counters on Test Moss Nest. Sacrifice that token at the beginning of the next end step.";
const TOKEN: &str = "Name:Test Moss Bird\nManaCost:no cost\nTypes:Creature Bird\nColors:blue\nPT:*/2\nK:Flying\nK:Haste\nOracle:Flying, haste";
const SPELL: &str = "Name:Test Moss Charm\nManaCost:X\nTypes:Sorcery\n\
 A:SP$ Charm | Choices$ Make,Burn\n\
 SVar:Make:DB$ Token | TokenScript$ test_moss_bird | TokenPower$ X | AtEOT$ Sacrifice | SpellDescription$ Text.\n\
 SVar:Burn:DB$ DealDamage | ValidTgts$ Creature,Planeswalker | NumDmg$ N | SpellDescription$ Text.\n\
 SVar:X:Count$xPaid\nSVar:N:SVar$X/Twice\nOracle:Choose one.";
const COPY: &str = "Name:Test Moss Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const DRAIN: &str = "Name:Test Moss Drain\nManaCost:0\nTypes:Instant\nA:SP$ RemoveCounter | ValidTgts$ Permanent | CounterType$ OIL | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Moss Twins\nManaCost:1\nTypes:Enchantment\n\
 R:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Creature.YouCtrl+powerGE3 | ReplaceWith$ Change | Description$ Text.\n\
 SVar:Change:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const COUNT: &str = "Name:Test Moss Dream\nManaCost:1\nTypes:Enchantment\n\
 R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ More | Description$ Text.\n\
 SVar:More:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\nSVar:X:ReplaceCount$CounterNum/Twice\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[SOURCE, COPY, DRAIN, DOUBLE, COUNT, SPELL],
            &[("test_moss_bird", TOKEN)],
        ),
        912,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(A, Hand, &["Test Moss Echo", "Test Moss Drain"]);
    sc
}
fn oil() -> CounterKind {
    CounterKind::Named(CounterName::new("oil").unwrap())
}
fn birds(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|id| s.st.object(*id).is_token)
        .collect()
}
fn verify(s: &Script, id: ObjectId, power: i32) {
    let c = chars(&s.st, id);
    assert_eq!((c.power, c.toughness), (Some(power), Some(2)));
    assert!(c.has(Keyword::Flying) && c.has(Keyword::Haste));
}
fn finish(s: &mut Script) {
    for _ in 0..32 {
        if s.st.turn.step == Step::End && s.st.stack.is_empty() {
            return;
        }
        if s.kind() == ChoiceKind::DeclareAttackers {
            s.pick("attack", |_, o| matches!(o, OptionDesc::Attack { .. }));
        } else {
            assert_eq!(s.kind(), ChoiceKind::Priority);
            s.pass_all();
        }
    }
    panic!("never reached end step");
}
#[test]
fn creation_after_the_counter_placement_freezes_both_stats_even_for_a_copy() {
    let mut sc = scene();
    let source = sc.card(A, Battlefield, "Test Moss Nest");
    sc.counters(source, oil(), 3);
    let mut s = Script::new(sc.build());
    let cat = &s.st.catalog;
    let text = rules_text_in(s.st.card_def(source), &|key| {
        cat.find(key).map(|id| cat.get(id))
    })
    .join(" ");
    assert!(
        text.contains("X/2") && text.contains("oil") && text.contains("next end step"),
        "{text}"
    );
    s.pass_all().pass_all();
    let original = birds(&s)[0];
    verify(&s, original, 4);
    s.cast("Test Moss Drain").target_object(source).pass_all();
    assert_eq!(s.st.object(source).counters_of(oil()), 3);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut saved] {
        g.cast("Test Moss Echo").target_object(original).pass_all();
        let copy = birds(g)[1];
        verify(g, original, 4);
        verify(g, copy, 4);
        finish(g);
        assert_eq!(birds(g), [copy]);
        assert_eq!(g.st.player(B).life, 32);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(&s.events[mark..], saved.events);
}
#[test]
fn replacements_see_the_generated_power_and_all_doubled_tokens_are_sacrificed() {
    for count in [false, true] {
        let mut sc = scene();
        let source = sc.card(A, Battlefield, "Test Moss Nest");
        sc.counters(source, oil(), 1);
        sc.card(A, Battlefield, "Test Moss Twins");
        if count {
            sc.card(A, Battlefield, "Test Moss Dream");
        }
        let mut s = Script::new(sc.build());
        s.pass_all().pass_all();
        let n = if count { 2 } else { 1 };
        assert_eq!(birds(&s).len(), n);
        for id in birds(&s) {
            verify(&s, id, if count { 3 } else { 2 });
        }
        finish(&mut s);
        assert!(birds(&s).is_empty());
    }
}
#[test]
fn paid_x_and_its_multiple_are_distinct_in_a_modal_spell() {
    let mut sc = scene();
    let source = sc.card(A, Hand, "Test Moss Charm");
    sc.cards(A, Battlefield, &["Forest", "Forest", "Forest"]);
    let mut s = Script::new(sc.build());
    let cat = &s.st.catalog;
    let text = rules_text_in(s.st.card_def(source), &|key| {
        cat.find(key).map(|id| cat.get(id))
    })
    .join(" ");
    assert!(
        text.contains("X/2") && text.contains("twice X") && !text.contains("X is twice X"),
        "{text}"
    );
    s.cast("Test Moss Charm").mode(0).x(3).pay().pass_all();
    verify(&s, birds(&s)[0], 3);
}
#[test]
fn missing_or_conflicting_size_and_unsupported_templates_are_blocked() {
    for (card, token) in [
        (SOURCE.replace("TokenPower$ X | ", ""), TOKEN.into()),
        (
            SOURCE.replace("TokenPower$ X", "TokenPower$ X | TokenToughness$ 4"),
            TOKEN.into(),
        ),
        (SOURCE.into(), TOKEN.replace("*/2", "*/*")),
        (SOURCE.into(), TOKEN.replace("*/2", "1/2")),
        (SOURCE.into(), TOKEN.replace("*/2", "2/*")),
        (SOURCE.into(), TOKEN.replace("*/2", "*/-1")),
    ] {
        let lib = card_db::forge::Library::build(
            &[("invalid".into(), card.clone())],
            &[("test_moss_bird".into(), token.clone())],
            None,
        );
        assert!(!lib.blocked.is_empty(), "{card} {token}");
    }
}
